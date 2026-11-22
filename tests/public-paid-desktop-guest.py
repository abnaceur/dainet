#!/usr/bin/python3
"""Installed GTK spend/recovery or earned-balance inspection on real test peers.

The runner supplies disposable identities, finite fixture credits and scoped
Polkit authorization. This is controlled local evidence, never public acceptance.
"""
import json
import os
from pathlib import Path
import sys
import time
sys.path.insert(0,'/usr/lib/dainet/desktop')
from app import App,Window,Gtk,GLib
from client import Client
assert os.geteuid()!=0
mode,root=sys.argv[1:3]
pipeline_prompt,pipeline_expected=sys.argv[3:5] if len(sys.argv)==5 else ('hello','world world')
class ObservedClient(Client):
    def call(self, operation, arguments=None):
        try:return super().call(operation, arguments)
        except Exception as error:
            print(json.dumps({'failed_operation':operation,'error':str(error)[:1024]}),flush=True)
            raise
client=ObservedClient();app=App(client);app.register(None);window=Window(app,client)
def wait(predicate,seconds=600):
    deadline=time.monotonic()+seconds
    while time.monotonic()<deadline:
        while Gtk.events_pending():Gtk.main_iteration_do(False)
        if predicate():return
        if 'Public quote unavailable.' in window.inference_status.get_text():
            raise AssertionError(window.inference_status.get_text())
        time.sleep(.02)
    raise AssertionError(window.inference_status.get_text()+' / '+window.status.get_text())
def answer(value):
    for dialog in Gtk.Window.list_toplevels():
        if isinstance(dialog,Gtk.MessageDialog) and dialog.get_property('text')==('Fund this model validation?' if mode=='validation' else 'Fund this public request?'):
            detail=dialog.get_property('secondary-text')
            assert 'Maximum debit: 40 public credits' in detail and root in detail
            assert ('negative verdict can be paid' if mode=='validation' else 'prompt is disclosed') in detail and 'already-started work can be charged' in detail
            if mode=='validation':assert dialog.get_default_widget().get_label() in ('_Cancel','Cancel') and 'Proposal:' in detail and 'Proposer:' in detail
            dialog.response(value);return False
    return True
def account():
    value=client.call('credits')['public_account'];assert value['status']=='finalized',value
    return value
try:
    window.refresh();wait(lambda:window.state is not None and not window.busy)
    before=account()
    window.stack.set_visible_child_name('credits')
    assert window.credit_values['public'].get_text()==str(before['available'])+' finalized credits'
    if mode in ('pipeline','hybrid'):
        window.stack.set_visible_child_name('inference')
        known={row['id'] for row in client.call('public-pipeline-list')['pipelines']}
        preview=client.call('public-pipeline-preview',{'root':root,'prompt':pipeline_prompt,'max_tokens':2,'maximum_debit':40,'stage_debit':10,'hybrid':mode=='hybrid'})
        def pipeline_answer(value):
            for dialog in Gtk.Window.list_toplevels():
                if isinstance(dialog,Gtk.MessageDialog) and dialog.get_property('text')=='Approve this finite pipeline?':
                    detail=dialog.get_property('secondary-text')
                    assert root in detail and 'Maximum total debit: 40 credits' in detail and 'Refunds never replenish approval' in detail
                    assert dialog.get_default_widget().get_label() in ('_Cancel','Cancel')
                    dialog.response(value);return False
            return True
        GLib.timeout_add(25,pipeline_answer,Gtk.ResponseType.CANCEL)
        window.pipeline_controls.confirm(preview)
        assert account()['available']==before['available']
        assert known=={row['id'] for row in client.call('public-pipeline-list')['pipelines']}
        def close_detail():
            for dialog in Gtk.Window.list_toplevels():
                if isinstance(dialog,Gtk.Dialog) and dialog.get_title()=='Pipeline progress':dialog.response(Gtk.ResponseType.CLOSE);return False
            return True
        GLib.timeout_add(25,pipeline_answer,Gtk.ResponseType.OK);GLib.timeout_add(25,close_detail)
        window.pipeline_controls.confirm(preview);wait(lambda:not window.busy)
        result={}
        def complete():
            global result
            result=client.call('public-pipeline-status',{'id':preview['id']})
            assert result['status'] not in ('STOPPED','EXPIRED'),result
            return result['status']=='COMPLETED'
        wait(complete,1200)
        assert result['finality'] and result['text'].strip()==pipeline_expected,result
        assert account()['available']==before['available']-result['charged']
        GLib.timeout_add(25,close_detail);window.pipeline_controls.detail(result)
        buffer=window.answer.get_buffer();assert buffer.get_text(buffer.get_start_iter(),buffer.get_end_iter(),True)==result['text']
        print(json.dumps({'scope':'installed GTK finite pipeline cancel/approve/result/history','success':True,'parent':preview['id'],'request':result,'cancel_before_approval_preserved_credits':True}),flush=True)
    elif mode=='earned':
        assert before['available']>0,before
        print(json.dumps({'scope':'installed GTK finalized earned-balance display','available':before['available'],'success':True}),flush=True)
    else:
        assert mode in ('spend','validation')
        known={row['intent'] for row in client.call('public-requests')['requests']}
        window.stack.set_visible_child_name('inference');window.model_choice.set_active_id(root)
        window.mode_choice.set_active_id('community');window.budget.set_value(40);window.tokens.set_value(32)
        window.prompt.get_buffer().set_text('What is the capital of France?')
        def generate():
            if mode=='validation':
                window.stack.set_visible_child_name('models');window.stored_model_choice.set_active_id(root);window.validation_budget.set_value(40);window.validation_button.clicked()
            else:window.generate_button.clicked()
        GLib.timeout_add(25,answer,Gtk.ResponseType.CANCEL)
        generate();wait(lambda:not window.busy and 'cancelled before approval' in (window.status.get_text() if mode=='validation' else window.inference_status.get_text()))
        cancelled=account();assert cancelled['available']==before['available'] and cancelled['sequence']==before['sequence']
        assert known=={row['intent'] for row in client.call('public-requests')['requests']}
        GLib.timeout_add(25,answer,Gtk.ResponseType.OK)
        generate();wait(lambda:not window.busy and not window.generating and 'Saved outcome.' in window.inference_status.get_text())
        new={row['intent'] for row in client.call('public-requests')['requests']}-known
        assert len(new)==1,new
        intent=new.pop();result=client.call('public-request-status',{'intent':intent})
        assert result['accepted'] and result['finality'] and result['status']=='COMPLETED' and ('model suite verdict: passed' if mode=='validation' else 'Paris') in result['text'],result
        assert 0<result['charged']<=40 and result['charged']+result['refunded']==40,result
        buffer=window.answer.get_buffer();assert buffer.get_text(buffer.get_start_iter(),buffer.get_end_iter(),True)==result['text']
        after=account();assert after['available']==before['available']-result['charged']
        window.refresh_public_requests();wait(lambda:not window.busy)
        assert window.public_history.set_active_id(intent)
        window.view_public_request();wait(lambda:not window.generating and 'Saved outcome.' in window.inference_status.get_text())
        window.refresh();wait(lambda:not window.busy)
        assert window.credit_values['public'].get_text()==str(after['available'])+' finalized credits'
        print(json.dumps({'scope':'installed GTK quote review/cancel/fund/result/history and finalized debit','success':True,'request':result,'intent':intent,'cancel_before_approval_preserved_credits':True}),flush=True)
finally:
    window.destroy();client.close()
