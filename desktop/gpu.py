"""Explicit whole-device allocation; fresh native inspection is checked by CLI."""
from gi.repository import Gtk

def allocate(window):
    if window.busy or not window.state:return
    def choose(hardware):
        dialog=Gtk.Dialog(title='Allocate a GPU',transient_for=window,modal=True)
        dialog.add_buttons('Cancel',Gtk.ResponseType.CANCEL,'Review',Gtk.ResponseType.OK);dialog.set_default_response(Gtk.ResponseType.CANCEL)
        note=Gtk.Label(label='Select one NVIDIA GPU or disable GPU work. The whole device VRAM allowance is required. Other host applications can still use the GPU; available capacity is checked for each job.',xalign=0);note.set_line_wrap(True);dialog.get_content_area().pack_start(note,False,False,8)
        devices=hardware['nvidia_devices'];choice=Gtk.ComboBoxText();choice.append('none','Disable DAInet GPU work')
        for index,device in enumerate(devices):choice.append(str(index),f"{device['name']} — {device['total_vram_bytes']/2**30:g} GiB — {device['uuid']}")
        choice.set_active_id('none');dialog.get_content_area().pack_start(choice,False,False,8);dialog.show_all();response=dialog.run();selected=choice.get_active_id();dialog.destroy()
        if response!=Gtk.ResponseType.OK:return
        target=None if selected=='none' else {key:devices[int(selected)][key] for key in ('index','uuid','total_vram_bytes')}
        edit={'version':1,'expected_revision':window.state['saved_revision'],'selected':target}
        def confirm(plan):
            selected=plan['selected'];detail='Disable GPU allocation.' if selected is None else f"GPU index: {selected['index']}\nIdentity: {selected['uuid']}\nWhole-device VRAM allowance: {selected['total_vram_bytes']/2**30:g} GiB\nTemperature ceiling: {plan['temperature_limit_c']} °C"
            message=Gtk.MessageDialog(transient_for=window,modal=True,message_type=Gtk.MessageType.WARNING,buttons=Gtk.ButtonsType.OK_CANCEL,text='Apply this GPU allocation?')
            message.format_secondary_text(detail+'\n\nActive services restart and running jobs may be interrupted. DAInet runs one job on the selected GPU at a time, checks its identity and temperature, and preserves CPU/system RAM limits. Fractional hard VRAM limits are unsupported. Install the CUDA runtime in Setup, then activate the CUDA starter-model variant in Models. This does not enable sharing or grant credits.')
            message.set_default_response(Gtk.ResponseType.CANCEL);accepted=message.run()==Gtk.ResponseType.OK;message.destroy()
            if not accepted:return
            edit['accept_restart']=True
            window.task(lambda:window.client.call('gpu-apply',{'edit':edit}),lambda _:window.refresh('GPU allocation saved. Check service restart, then review CUDA setup.'))
        window.task(lambda:window.client.call('gpu-preview',{'edit':edit}),confirm)
    window.task(lambda:window.client.call('hardware'),choose)
