#!/usr/bin/python3
"""Actual source GTK transfer review/cancel/approval/result against live daemons."""
import argparse,json,os,select,subprocess,sys,time
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
p=argparse.ArgumentParser(description=__doc__);p.add_argument('config');p.add_argument('root');p.add_argument('--account-totals',action='store_true');p.add_argument('--custody',action='store_true');p.add_argument('--catalog',action='store_true');p.add_argument('--lease-seconds',type=int,default=30);p.add_argument('--response-seconds',type=int,default=15);p.add_argument('--xvfb',required=True);p.add_argument('--cli',default=str(ROOT/'target/debug/dainet'));args=p.parse_args()
assert os.geteuid()!=0
server=subprocess.Popen([args.xvfb,'-screen','0','1280x900x24','-nolisten','tcp','-displayfd','1'],stdout=subprocess.PIPE,stderr=subprocess.DEVNULL)
assert select.select([server.stdout],[],[],10)[0];os.environ['DISPLAY']=':'+server.stdout.readline().decode().strip()
sys.path.insert(0,str(ROOT/'desktop'))
from app import App,Window,Gtk,GLib
from client import Client
from preferences import Preferences
from public_settlement_audit import inspect as inspect_settlement
from gi.repository import Gio
client=Client(args.config,args.cli);app=App(client);app.set_flags(Gio.ApplicationFlags.NON_UNIQUE);app.register(None)
window=Window(app,client,Preferences(args.config,Path(args.config).parent/'desktop-preferences.json'))
review=[]
def wait(predicate,seconds=600):
    until=time.monotonic()+seconds
    while time.monotonic()<until:
        while Gtk.events_pending():Gtk.main_iteration_do(False)
        if predicate():return
        time.sleep(.02)
    raise AssertionError(window.status.get_text()+' / '+window.inference_status.get_text())
def answer(response):
    for dialog in Gtk.Window.list_toplevels():
        if isinstance(dialog,Gtk.MessageDialog) and dialog.get_property('text')==('Fund this sampled storage lease?' if args.custody else 'Fund this content transfer?'):
            text=dialog.get_property('secondary-text')
            expectations=['Maximum debit: 40 public credits','Content bytes: 70,001',args.root,'already-started work can be charged']
            expectations+=['byte-seconds','Three timed full-chunk samples','continuous possession',f'Lease: {args.lease_seconds} seconds'] if args.custody else ['recipient-signed','Retries do not increase paid byte units']
            for expected in expectations:
                assert expected in text,(expected,text)
            assert dialog.get_default_widget().get_label() in ('_Cancel','Cancel')
            review.append(text);dialog.response(response);return False
    return True
try:
    wait(lambda:window.state is not None and not window.busy,30)
    before=client.call('credits')['public_account'];known=client.call('public-requests')['requests'];assert before['status']=='finalized'
    catalog_selected=[]
    if args.catalog:
        models=client.call('public-model-catalog')['models'];assert len(models)==2
        transfer=next(m for m in models if m['service']=='transfer')
        def catalog_answer(response):
            for dialog in Gtk.Window.list_toplevels():
                if isinstance(dialog,Gtk.Dialog) and dialog.get_title()=='Choose a governed model':
                    assert dialog.get_default_widget().get_label() in ('_Cancel','Cancel')
                    combo=next(c for c in dialog.get_content_area().get_children() if isinstance(c,Gtk.ComboBoxText))
                    assert combo.set_active_id(transfer['assignment'])
                    dialog.response(response);return False
            return True
        GLib.timeout_add(25,catalog_answer,Gtk.ResponseType.CANCEL)
        window.choose_public_catalog(catalog_selected.append)
        wait(lambda:not window.busy and not any(isinstance(d,Gtk.Dialog) and d.get_title()=='Choose a governed model' for d in Gtk.Window.list_toplevels()),60)
        assert not catalog_selected and client.call('public-requests')['requests']==known
        GLib.timeout_add(25,catalog_answer,Gtk.ResponseType.OK)
        window.choose_public_catalog(catalog_selected.append)
        wait(lambda:len(catalog_selected)==1,60)
        assert catalog_selected[0]['assignment']==transfer['assignment']
        assert client.call('public-requests')['requests']==known
    window.stack.set_visible_child_name('models');assert window.stored_model_choice.set_active_id(args.root)
    if args.custody:
        window.custody_budget.set_value(40);window.custody_seconds.set_value(args.lease_seconds);window.custody_response.set_value(args.response_seconds)
    else:window.transfer_budget.set_value(40)
    button=window.custody_button if args.custody else window.transfer_button
    GLib.timeout_add(25,answer,Gtk.ResponseType.CANCEL);button.clicked()
    wait(lambda:not window.busy and ('Storage lease cancelled before approval' if args.custody else 'Transfer cancelled before approval') in window.status.get_text(),60)
    after=client.call('credits')['public_account'];assert after['available']==before['available'] and after['sequence']==before['sequence']
    assert client.call('public-requests')['requests']==known
    GLib.timeout_add(25,answer,Gtk.ResponseType.OK);button.clicked()
    wait(lambda:not window.busy and not window.generating and 'Saved outcome.' in window.inference_status.get_text())
    requests=client.call('public-requests')['requests'];assert len(requests)==len(known)+1
    intent=next(row['intent'] for row in requests if row['intent'] not in {v['intent'] for v in known})
    result=client.call('public-request-status',{'intent':intent});assert result['accepted'] and result['finality'],result
    fees=inspect_settlement(args.config,Path(args.cli).resolve().parent,intent,70001*(args.lease_seconds if args.custody else 1),70001//32768)
    assert result['charged']==fees['charged'] and result['refunded']==fees['refunded'] and result['charged']+result['refunded']==10,(result,fees)
    buffer=window.answer.get_buffer();assert buffer.get_text(buffer.get_start_iter(),buffer.get_end_iter(),True)==result['text']
    assert '70001' in result['text'] and len(review)==2
    window.refresh_public_requests();wait(lambda:not window.busy,30);assert window.public_history.set_active_id(intent)
    window.view_public_request();wait(lambda:not window.generating and 'Saved outcome.' in window.inference_status.get_text(),30)
    if args.account_totals:
        window.refresh();wait(lambda:not window.busy,30)
        credit=client.call('credits');window.render_credits(credit)
        totals=credit['public_account']['account_totals']
        assert totals['spent']==str(result['charged']) and totals['refunded']==str(result['refunded']) and totals['reserved']=='0'
        for key in ('allocated','received','spent','refunded','reserved'):
            assert window.credit_values['public_'+key].get_text()==totals[key]+' finalized credits'
    print(json.dumps({'scope':'source GTK with real loopback funded '+('custody' if args.custody else 'transfer')+'; synthetic registry admission','passed':True,'intent':intent,'outcome':result,'fee_audit':fees,'cancel_preserved_balance_and_requests':True,'catalog_selected':catalog_selected}),flush=True)
finally:
    window.destroy();client.close();server.terminate();server.wait(timeout=5)
