"""Owner confirmation for expired public trust; no journal or key access."""
import re
from gi.repository import Gtk

def review(window):
    if window.busy or not window.state:return
    dialog=Gtk.MessageDialog(transient_for=window,modal=True,message_type=Gtk.MessageType.WARNING,buttons=Gtk.ButtonsType.OK_CANCEL,text='Recover expired network trust')
    dialog.format_secondary_text('Obtain a recent checkpoint height and hash through independently authenticated network participants. Agreement between connected peers alone does not establish trust. Existing conflicts cannot be cleared here.')
    height=Gtk.Entry();height.set_max_length(19);height.set_placeholder_text('Checkpoint height')
    digest=Gtk.Entry();digest.set_max_length(64);digest.set_placeholder_text('Independently verified checkpoint hash')
    for entry in (height,digest):dialog.get_content_area().pack_start(entry,False,False,6);entry.show()
    dialog.set_default_response(Gtk.ResponseType.CANCEL)
    response=dialog.run();h=height.get_text().strip();key=digest.get_text().strip();dialog.destroy()
    if response!=Gtk.ResponseType.OK:return
    if not h.isascii() or not h.isdecimal() or not 1<=int(h)<=2**63-1 or not re.fullmatch('[0-9a-f]{64}',key):window.status.set_text('Enter a positive height and a lowercase 64-character checkpoint hash.');return
    edit={'version':1,'expected_revision':window.state['saved_revision'],'target_height':int(h),'target_hash':key}
    def confirm(plan):
        broker=plan['broker'];required=plan.get('node_recovery_required',True)
        old=f"Node: {plan['origin_height']} / {plan['origin_hash']} ({'expired' if required else 'current'})"
        if broker['state']!='not_configured':old+=f"\nBroker: {broker['height']} / {broker['hash']} ({broker['state']})"
        dialog=Gtk.MessageDialog(transient_for=window,modal=True,message_type=Gtk.MessageType.WARNING,buttons=Gtk.ButtonsType.OK_CANCEL,text='Trust this independently verified checkpoint?')
        dialog.format_secondary_text(f"{old}\n\nApproved checkpoint: {plan['target_height']}\n{plan['target_hash']}\nHeader time: {plan['target_time']}\nTrust window: {plan['trust_period_seconds']} seconds\n\nConfirm only after checking this exact height and hash independently. Each expired verifier must prove the complete ancestry to its saved history before it resumes. Recovery continues in the background and can be discarded while pending. Credits and execution history are preserved.")
        dialog.set_default_response(Gtk.ResponseType.CANCEL);accepted=dialog.run()==Gtk.ResponseType.OK;dialog.destroy()
        if not accepted:window.status.set_text('Recovery approval cancelled.');return
        edit.update(origin_height=plan['origin_height'],origin_hash=plan['origin_hash'],accept_checkpoint=True)
        if broker['state']=='expired':edit.update(broker_origin_height=broker['height'],broker_origin_hash=broker['hash'])
        window.task(lambda:window.client.call('recovery-apply',{'edit':edit}),lambda _:status(window))
    window.task(lambda:window.client.call('recovery-preview',{'edit':edit}),confirm)

def status(window):
    if window.busy:return
    def display(value):
        lines=[];ids={'node_id':'','broker_id':'','accept':True}
        for name in ('node','broker'):
            state=value[name];progress=state.get('progress') or {};approval=state.get('approval') or {}
            line=f"{name.title()}: {state['state']}"
            if state.get('height'):line+=f" at {state['height']}"
            if progress:
                line+=f"; checking ancestry at {progress['cursor_height']}, {progress['verified_headers']} headers verified toward {progress['target_height']}"
            elif approval:line+=f"; approved checkpoint {approval['target_height']}, waiting for headers"
            if name=='node':ids['node_id']=progress.get('id','')
            else:ids['broker_id']=approval.get('id','')
            error=(value['node'].get('last_courier_errors') or {}).get(name)
            if error and (progress or approval):line+='; last attempt: '+str(error)
            lines.append(line)
        dialog=Gtk.MessageDialog(transient_for=window,modal=True,message_type=Gtk.MessageType.INFO,buttons=Gtk.ButtonsType.CLOSE,text='Trust recovery status')
        dialog.format_secondary_text('\n\n'.join(lines)+'\n\nUse Check recovery status to refresh. A pending recovery does not authorize execution. If progress stalls, check peers and historical header availability; an expired target needs a newly verified checkpoint.')
        if ids['node_id'] or ids['broker_id']:dialog.add_button('Discard pending recovery…',1)
        response=dialog.run();dialog.destroy()
        if response!=1:return
        confirm=Gtk.MessageDialog(transient_for=window,modal=True,message_type=Gtk.MessageType.WARNING,buttons=Gtk.ButtonsType.OK_CANCEL,text='Discard this pending recovery?')
        confirm.format_secondary_text('This removes only the displayed pending approval and progress. Existing trust, conflicts, credits and execution history remain. Expired trust remains halted. A completed recovery cannot be undone here.')
        confirm.set_default_response(Gtk.ResponseType.CANCEL);accepted=confirm.run()==Gtk.ResponseType.OK;confirm.destroy()
        if accepted:window.task(lambda:window.client.call('recovery-discard',ids),lambda _:status(window))
    window.task(lambda:window.client.call('recovery-status'),display)
