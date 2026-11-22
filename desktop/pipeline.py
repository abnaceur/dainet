"""Finite public pipeline approval and persistent history, through management only."""
from gi.repository import Gtk


class PipelineControls(Gtk.Box):
    def __init__(self, window):
        super().__init__(spacing=8)
        self.window = window
        for label, callback in [('Review paid pipeline…', self.prepare), ('Pipeline history / stop…', self.history)]:
            button = Gtk.Button(label=label)
            button.connect('clicked', callback)
            self.pack_start(button, False, False, 0)

    def prepare(self, *_):
        w = self.window
        if w.busy or w.generating:
            return
        root = w.model_choice.get_active_id()
        buffer = w.prompt.get_buffer()
        prompt = buffer.get_text(buffer.get_start_iter(), buffer.get_end_iter(), True)
        if not root or not prompt.strip():
            w.set_inference_status('Choose a stored admitted pipeline model and enter a prompt first.')
            return
        dialog = Gtk.Dialog(title='Pipeline spending limits', transient_for=w, modal=True)
        dialog.add_buttons('Cancel', Gtk.ResponseType.CANCEL, 'Review', Gtk.ResponseType.OK)
        dialog.set_default_response(Gtk.ResponseType.CANCEL)
        box = dialog.get_content_area()
        hint = Gtk.Label(label='Fixed two-stage CPU model only; SmolLM is not supported. Each paid stage is independently reviewed. Completed stages can cost credits even if the pipeline fails.', xalign=0)
        hint.set_line_wrap(True)
        box.pack_start(hint, False, False, 8)
        fields = {}
        for key, label, limit, initial in [('max_tokens', 'Output tokens', 4, 2), ('stage_debit', 'Maximum credits per paid stage', 1000000000, 10), ('maximum_debit', 'Maximum total credits', 1000000000, 40)]:
            row = Gtk.Box(spacing=8)
            row.pack_start(Gtk.Label(label=label), False, False, 0)
            entry = Gtk.SpinButton.new_with_range(1, limit, 1)
            entry.set_numeric(True)
            entry.set_value(initial)
            entry.get_accessible().set_name(label)
            row.pack_start(entry, False, False, 0)
            box.pack_start(row, False, False, 4)
            fields[key] = entry
        hybrid = Gtk.CheckButton(label='Hybrid: run stage one locally without payment')
        box.pack_start(hybrid, False, False, 4)
        dialog.show_all()
        response = dialog.run()
        values = {'root': root, 'prompt': prompt, 'hybrid': hybrid.get_active()}
        for key, entry in fields.items():
            entry.update()
            values[key] = entry.get_value_as_int()
        dialog.destroy()
        if response != Gtk.ResponseType.OK:
            return
        w.task(lambda: w.client.call('public-pipeline-preview', values), self.confirm)

    def confirm(self, plan):
        w = self.window
        dialog = Gtk.MessageDialog(transient_for=w, modal=True, message_type=Gtk.MessageType.QUESTION, buttons=Gtk.ButtonsType.OK_CANCEL, text='Approve this finite pipeline?')
        dialog.set_default_response(Gtk.ResponseType.CANCEL)
        providers = '\n'.join(plan['providers'])
        dialog.format_secondary_text(f"Model: {plan['root']}\nPrompt: {plan['prompt']}\nOutput tokens: {plan['max_tokens']}\nMaximum total debit: {plan['maximum_debit']} credits\nStage ceilings: {plan['stage_ceilings']}\nHybrid: {plan['hybrid']}\nProviders:\n{providers}\n\n{plan['pricing']}\n\n{plan['verification']}\n\n{plan['privacy']}\n\nApproval expires within one hour. Stop prevents later stages and requests cancellation of pending funding. Already-started work may settle.")
        response = dialog.run()
        dialog.destroy()
        if response != Gtk.ResponseType.OK:
            w.set_inference_status('Pipeline cancelled before approval. No credits reserved.')
            return
        approval = {key: plan[key] for key in ['id', 'parent_hex', 'maximum_debit']}
        approval['accept'] = True
        w.task(lambda: w.client.call('public-pipeline-approve', approval), self.detail)

    def history(self, *_):
        w = self.window
        if w.busy or w.generating:
            return
        def choose(value):
            records = value['pipelines']
            if not records:
                w.set_inference_status('No approved public pipelines.')
                return
            dialog = Gtk.Dialog(title='Public pipelines', transient_for=w, modal=True)
            dialog.add_buttons('Cancel', Gtk.ResponseType.CANCEL, 'View', Gtk.ResponseType.OK)
            dialog.set_default_response(Gtk.ResponseType.CANCEL)
            choice = Gtk.ComboBoxText()
            for item in records:
                choice.append(item['id'], f"{item['status']} · {item['id'][:16]} · {item['charged']} credits charged")
            choice.set_active(0)
            dialog.get_content_area().pack_start(choice, False, False, 12)
            dialog.show_all()
            response = dialog.run()
            selected = choice.get_active_id()
            dialog.destroy()
            if response == Gtk.ResponseType.OK:
                w.task(lambda: w.client.call('public-pipeline-status', {'id': selected}), self.detail)
        w.task(lambda: w.client.call('public-pipeline-list'), choose)

    def detail(self, value):
        w = self.window
        w.answer.get_buffer().set_text(value['text'])
        w.set_inference_status(f"Pipeline {value['status']}: {value['charged']} credits charged, {value['refunded']} refunded; {value['allocated_ceiling']} of {value['maximum_debit']} approved credits allocated. Inspect history to refresh progress.")
        dialog = Gtk.Dialog(title='Pipeline progress', transient_for=w, modal=True)
        dialog.add_button('Close', Gtk.ResponseType.CLOSE)
        if value['status'] == 'RUNNING':
            dialog.add_button('Stop remaining stages…', Gtk.ResponseType.REJECT)
        dialog.set_default_response(Gtk.ResponseType.CLOSE)
        details = [f"{value['status']} · {value['id']}", f"Maximum debit: {value['maximum_debit']} · allocated ceiling: {value['allocated_ceiling']}", f"Charged: {value['charged']} · refunded: {value['refunded']}"]
        for stage in value['stages']:
            outcome = stage['outcome'] or {}
            details.append(f"Token {stage['token_index'] + 1}, stage {stage['stage']}: {'completed' if stage['completed'] else 'pending'}; charged {outcome.get('charged', 0)}, refunded {outcome.get('refunded', 0)}")
        details.append(value['text'])
        label = Gtk.Label(label='\n'.join(details), xalign=0)
        label.set_selectable(True)
        label.set_line_wrap(True)
        dialog.get_content_area().pack_start(label, False, False, 12)
        dialog.show_all()
        response = dialog.run()
        dialog.destroy()
        if response == Gtk.ResponseType.REJECT:
            confirm = Gtk.MessageDialog(transient_for=w, modal=True, message_type=Gtk.MessageType.QUESTION, buttons=Gtk.ButtonsType.OK_CANCEL, text='Stop remaining pipeline stages?')
            confirm.set_default_response(Gtk.ResponseType.CANCEL)
            confirm.format_secondary_text('No later stage will be allocated. Pending funding will request cancellation. Completed or already-started work may still be charged; finalized refunds remain governed by the network.')
            answer = confirm.run()
            confirm.destroy()
            if answer == Gtk.ResponseType.OK:
                w.task(lambda: w.client.call('public-pipeline-stop', {'id': value['id'], 'accept': True}), self.detail)
