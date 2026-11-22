#!/usr/bin/python3
"""Native Linux node manager candidate. No public deployment is implied by this UI."""
import argparse
import copy
import datetime
import json
import os
import stat
import re
import ipaddress
import urllib.parse
from pathlib import Path
import threading
import gi
gi.require_version('Gtk','3.0')
from gi.repository import Gtk, GLib, Gio
from client import Client
from preferences import Preferences
from operations import OperationsPage
from tray import Tray
from pipeline import PipelineControls

def read_local_request(path, limit):
    descriptor=os.open(path,os.O_RDONLY|os.O_NOFOLLOW|os.O_NONBLOCK)
    with os.fdopen(descriptor,'rb') as source:
        metadata=os.fstat(source.fileno())
        if not stat.S_ISREG(metadata.st_mode) or not 1<=metadata.st_size<=limit:
            raise ValueError('Select a nonempty regular request file within the size limit.')
        data=source.read(limit+1)
        if not data or len(data)>limit:raise ValueError('Request file exceeds its size limit.')
        return data

class Window(Gtk.ApplicationWindow):
    def __init__(self, application, client, preferences=None, preferred_model=None):
        super().__init__(application=application,title='DAInet — Node manager')
        self.client=client;self.state=None;self.busy=False;self.closed=False;self.fields={};self.field_labels={};self.inference_client=None;self.generating=False
        self.public_intent=None
        self.remote_model_roots=set();self.remote_model_profile=None
        self.preferred_model=preferred_model
        self.preferences=preferences or Preferences(client.config)
        self.setup_state=None;self.setup_timer=None
        self.resources_fresh=False;self.resource_baseline={};self.hardware_state=None
        self.catalog_process=None;self.catalog_downloading=False
        self.set_default_size(1040,720)
        header=Gtk.HeaderBar(title='DAInet',subtitle='Your models, resources and activity')
        header.set_show_close_button(True);self.set_titlebar(header)
        self.connect_button=Gtk.Button(label='Connect to node');self.connect_button.connect('clicked',lambda _:self.refresh());header.pack_end(self.connect_button)
        self.pause_button=Gtk.Button(label='Pause');self.pause_button.set_sensitive(False);self.pause_button.connect('clicked',lambda _:self.change_pause(not self.state['paused']) if self.state else None);header.pack_end(self.pause_button)
        self.sharing_button=Gtk.Button(label='Enable contribution…');self.sharing_button.set_sensitive(False);self.sharing_button.connect('clicked',self.change_sharing);header.pack_end(self.sharing_button)
        outer=Gtk.Box(orientation=Gtk.Orientation.VERTICAL,spacing=8);outer.set_border_width(16);self.add(outer)
        self.notice=Gtk.Label(label='Private node manager candidate. No production public network is configured.',xalign=0);self.notice.set_line_wrap(True);outer.pack_start(self.notice,False,False,0)
        row=Gtk.Box(spacing=20);outer.pack_start(row,True,True,0)
        self.stack=Gtk.Stack();self.stack.set_transition_type(Gtk.StackTransitionType.CROSSFADE)
        sidebar=Gtk.StackSidebar();sidebar.set_stack(self.stack);row.pack_start(sidebar,False,False,0);row.pack_start(self.stack,True,True,0)
        self.summary=Gtk.Label(label='Connect to your installed node to inspect its status. System-node access uses the Linux administrator authorization dialog.',xalign=0,yalign=0);self.summary.set_line_wrap(True)
        self.stack.add_titled(self.summary,'overview','Overview')
        self.stack.add_titled(self.setup_page(),'setup','Setup')
        self.text_views={}
        self.stack.add_titled(self.models_page(),'models','Models')
        self.operation_pages={}
        for key,title,kind in [('activity','Activity','jobs'),('peers','Peers','peers')]:
            page=OperationsPage(self,kind);self.operation_pages[key]=page;self.stack.add_titled(page,key,title)
        self.stack.add_titled(self.credits_page(),'credits','Credits')
        self.stack.add_titled(self.resource_page(),'resources','Resources')
        self.stack.add_titled(self.inference_page(),'inference','Use AI')
        self.stack.add_titled(self.settings_page(),'settings','Settings')
        self.status=Gtk.Label(label='Disconnected',xalign=0);outer.pack_end(self.status,False,False,0)
        self.tray=Tray(self)
        self.connect('destroy',self.close)
        self.connect('delete-event',self.request_close)
        if self.preferences.warning:self.status.set_text(self.preferences.warning)
        self.show_all()
        self.inference_progress.hide()
        GLib.idle_add(self.connect_on_launch)
    def connect_on_launch(self):
        if not self.closed and not self.busy:self.refresh()
        return False
    def credits_page(self):
        box=Gtk.Box(orientation=Gtk.Orientation.VERTICAL,spacing=10)
        self.credit_status=Gtk.Label(label='Connect to inspect your node’s credit history.',xalign=0);self.credit_status.set_line_wrap(True);box.pack_start(self.credit_status,False,False,0)
        grid=Gtk.Grid(column_spacing=20,row_spacing=8);box.pack_start(grid,False,False,0)
        self.credit_values={}
        for row,(key,title) in enumerate([
            ('public','Public spendable credits'),('sponsored','Sponsored introductory allowance'),
            ('public_allocated','Public initial allocation'),('public_received','Public earned credits, lifetime'),
            ('public_spent','Public spending, lifetime'),('public_refunded','Public refunds, lifetime'),('public_reserved','Public credits currently reserved'),
            ('available','Available private credits'),('reserved','Reserved for private jobs'),
            ('service_received','Received for private services'),('private_grants_received','Private-policy grants received'),
            ('spent','Spent on private services'),('disputed_jobs','Disputed jobs (network history)'),
        ]):
            grid.attach(Gtk.Label(label=title,xalign=0),0,row,1,1)
            value=Gtk.Label(label='Not loaded',xalign=0);value.set_selectable(True);grid.attach(value,1,row,1,1);self.credit_values[key]=value
        info=Gtk.Label(label='Public earning requires useful, funded work that passes independent verification. Allocating resources, staying online or reporting power use does not create credits. Funding discloses the prompt to the provider and funded review committee.',xalign=0);info.set_line_wrap(True);box.pack_start(info,False,False,0)
        self.funding_button=Gtk.Button(label='Review public funding request…');self.funding_button.set_sensitive(False);self.funding_button.connect('clicked',self.review_public_funding);box.pack_start(self.funding_button,False,False,0)
        self.funding_status=Gtk.Label(label='A fresh verified public profile and finalized balance are required before funding.',xalign=0);self.funding_status.set_line_wrap(True);box.pack_start(self.funding_status,False,False,0)
        resources=Gtk.Button(label='Manage allocated resources');resources.connect('clicked',lambda _:self.stack.set_visible_child_name('resources'));box.pack_start(resources,False,False,0)
        self.credit_receipts=Gtk.TextView(editable=False,cursor_visible=False);self.credit_receipts.set_wrap_mode(Gtk.WrapMode.WORD_CHAR)
        scroll=Gtk.ScrolledWindow();scroll.set_min_content_height(140);scroll.add(self.credit_receipts);box.pack_start(scroll,True,True,0)
        page=Gtk.ScrolledWindow();page.set_policy(Gtk.PolicyType.NEVER,Gtk.PolicyType.AUTOMATIC);page.add(box)
        return page
    def render_credits(self,value):
        # No numeric public balance is inferred from the private journal.
        if value['version']!=1 or value['sponsored_allowance'] is not None:
            raise ValueError('Unsupported credit report; public settlement cannot be inferred')
        public=value['public_account']
        if value['release_stage']=='private-poc':
            if public is not None:raise ValueError('Private node supplied a public account')
            self.credit_values['public'].set_text('Unavailable — no verified public network')
            self.funding_button.set_sensitive(False)
            self.funding_status.set_text('A fresh verified public profile and finalized balance are required before funding.')
        elif isinstance(public,dict) and public.get('status')=='finalized' and type(public.get('available')) is int:
            self.credit_values['public'].set_text(str(public['available'])+' finalized credits')
            self.funding_button.set_sensitive(not self.busy)
            self.funding_status.set_text('Funding requests are revalidated against fresh finality immediately before signing. Displayed balances never authorize spending by themselves.')
        else:
            status=public.get('status','unavailable') if isinstance(public,dict) else 'unavailable'
            self.credit_values['public'].set_text('Unavailable — '+status)
            self.funding_button.set_sensitive(False)
            self.funding_status.set_text('Public finality is '+status+'. Funding remains disabled until a fresh verified snapshot is available.')
        totals=public.get('account_totals') if isinstance(public,dict) and public.get('status')=='finalized' else None
        if totals is not None:
            if totals.get('version')!=1:raise ValueError('Unsupported public totals')
            for key in ('allocated','received','spent','refunded','reserved'):
                raw=totals.get(key)
                if type(raw) is not str or not re.fullmatch(r'0|[1-9][0-9]{0,38}',raw):raise ValueError('Invalid public account total')
            if int(totals['allocated'])+int(totals['received'])!=public['available']+int(totals['reserved'])+int(totals['spent']):raise ValueError('Inconsistent public account totals')
        for key in ('allocated','received','spent','refunded','reserved'):
            self.credit_values['public_'+key].set_text(totals[key]+' finalized credits' if totals else 'Unavailable — requires verified lifetime totals')
        self.credit_values['sponsored'].set_text('Not configured')
        report=value['report']
        if report is None:
            for key,label in self.credit_values.items():
                if key not in ('public','sponsored') and not key.startswith('public_'):label.set_text('Not configured')
            if isinstance(public,dict) and public.get('status')=='finalized':
                self.credit_status.set_text('Verified public account. Reserved credits are held for pending work. Refunds return unused holds and are not earnings.')
                self.credit_receipts.get_buffer().set_text('Lifetime totals come from the verified public account. Recent requests and their charges are available in Use AI.' if totals else 'This network profile does not supply verified lifetime totals. Recent requests and their charges are available in Use AI.')
            else:
                self.credit_status.set_text('No private accounting policy configured. Adding resources will not create a starting balance.')
                self.credit_receipts.get_buffer().set_text('No accounting journal is available for this node.')
            return
        balance=report['balance']
        if balance['provisional'] is not True:raise ValueError('Unsupported balance finality')
        for key in ('available','reserved','disputed_jobs'):self.credit_values[key].set_text(str(balance[key]))
        for key in ('service_received','private_grants_received','spent'):self.credit_values[key].set_text(str(report[key]))
        at=datetime.datetime.fromtimestamp(value['observed_at'],datetime.timezone.utc).strftime('%Y-%m-%d %H:%M:%S UTC')
        states={'PROVISIONAL':'Private provisional accounting','DISPUTED':'Spending blocked: conflicting credit evidence','MISSING_HISTORY_OR_OVERSPEND':'Spending blocked: missing history or overspending'}
        self.credit_status.set_text(states.get(balance['status'],'Unknown private accounting state')+'\nUpdated '+at+'. Received totals include spent credits; they are not the available balance.')
        lines=[f"Showing {len(report['recent'])} of {report['evidence_count']} account records. Totals above cover the full journal.\nPolicy: {balance['network_policy']}\n"]
        for row in report['recent']:
            e=row['evidence'];mine=balance['account']
            if e['sender']==mine and e['recipient']==mine:direction='Self-service (equal debit and credit)'
            elif e['recipient']==mine:direction='Private grant received' if not e['sender'] else 'Received'
            else:direction='Spent'
            state={'included':'Included in private projection','disputed':'Disputed — excluded from totals','superseded':'Superseded custody statement — excluded from totals'}[row['projection']]
            lines.append(f"{direction}: {e['units']} private credits · {e['kind']}\n{state}\nRecord: {e['id']}\nWork: {e['business']}\n")
        self.credit_receipts.get_buffer().set_text('\n'.join(lines))
    def review_public_funding(self,*_):
        if self.busy or not self.funding_button.get_sensitive():return
        chooser=Gtk.FileChooserDialog(title='Select unsigned public funding request',transient_for=self,action=Gtk.FileChooserAction.OPEN)
        chooser.add_buttons('Cancel',Gtk.ResponseType.CANCEL,'Review',Gtk.ResponseType.OK)
        response=chooser.run();path=chooser.get_filename();chooser.destroy()
        if response!=Gtk.ResponseType.OK or not path:return
        try:
            data=read_local_request(path,16384)
        except (OSError,ValueError) as error:
            self.status.set_text(str(error));return
        encoded=data.hex()
        def reviewed(preview):
            roles={1:'provider execution',2:'independent review',3:'independent adjudication'}
            lines='\n'.join(f"• {roles.get(row['role'],'unknown role')}: maximum {row['maximum_charge']} credits ({row['maximum_units']} units)" for row in preview['lines'])
            dialog=Gtk.MessageDialog(transient_for=self,modal=True,message_type=Gtk.MessageType.WARNING,buttons=Gtk.ButtonsType.OK_CANCEL,text='Fund this public job?')
            dialog.format_secondary_text(f"Maximum debit: {preview['maximum_debit']} credits\nExact reserved amount: {preview['reserved']} credits\nFinalized available balance: {preview['available']} credits\nProvider: {preview['provider']}\nIntent: {preview['intent']}\n\n{lines}\n\nVerification: {preview['verification']}\nPrivacy: {preview['privacy']}\n\nSubmission is final only after proof-finalized consensus. Cancel sends nothing.")
            dialog.set_default_response(Gtk.ResponseType.CANCEL)
            accepted=dialog.run()==Gtk.ResponseType.OK;dialog.destroy()
            if not accepted:
                self.status.set_text('Funding cancelled before signing. No public credits were reserved.');return
            arguments={'funding_hex':encoded,'intent':preview['intent'],'maximum_debit':preview['maximum_debit'],'accept':True}
            self.task(lambda:self.client.call('public-funding-submit',arguments),lambda result:self.refresh('Funding submitted for '+result['intent']+'. Submission is not inclusion or finality.'))
        self.task(lambda:self.client.call('public-funding-preview',{'funding_hex':encoded}),reviewed)
    def setup_page(self):
        box=Gtk.Box(orientation=Gtk.Orientation.VERTICAL,spacing=12)
        label=Gtk.Label(label='Prepare this computer for local AI execution',xalign=0);box.pack_start(label,False,False,0)
        description=Gtk.Label(label='Install the selected pinned CPU or NVIDIA CUDA runtime in its isolated environment. Review the plan before administrator authorization starts setup. Download and activate the local starter model from Models after enabling local CPU execution in Resources. Network joining is a separate step.',xalign=0);description.set_line_wrap(True);box.pack_start(description,False,False,0)
        self.setup_profile=Gtk.ComboBoxText();self.setup_profile.append('cpu','CPU');self.setup_profile.append('cuda','NVIDIA CUDA — whole device');self.setup_profile.set_active_id('cpu');self.setup_profile.connect('changed',self.runtime_profile_changed);box.pack_start(self.setup_profile,False,False,0)
        self.setup_check_button=Gtk.Button(label='Check runtime setup');self.setup_check_button.connect('clicked',lambda _:self.check_setup());box.pack_start(self.setup_check_button,False,False,0)
        self.setup_install_button=Gtk.Button(label='Review and install CPU runtime');self.setup_install_button.set_sensitive(False);self.setup_install_button.connect('clicked',self.install_runtime);box.pack_start(self.setup_install_button,False,False,0)
        notices=Gtk.Button(label='Read dependency licenses');notices.connect('clicked',self.runtime_notices);box.pack_start(notices,False,False,0)
        self.setup_details=Gtk.TextView(editable=False,cursor_visible=False);self.setup_details.set_wrap_mode(Gtk.WrapMode.WORD_CHAR)
        self.setup_details.get_buffer().set_text('Check the installed system node to see its runtime state and disk requirements. The runtime remains subject to the resource limits in Resources.')
        scroll=Gtk.ScrolledWindow();scroll.add(self.setup_details);box.pack_start(scroll,True,True,0)
        if self.client.config is not None:
            self.setup_check_button.set_sensitive(False)
            self.setup_details.get_buffer().set_text('System runtime setup is available when managing the installed node. This window manages a separate development node.')
        return box
    def runtime_profile_changed(self,*_):
        self.setup_state=None
        if hasattr(self,'setup_install_button'):
            self.setup_install_button.set_sensitive(False);self.setup_install_button.set_label('Review and install '+('CUDA' if self.setup_profile.get_active_id()=='cuda' else 'CPU')+' runtime')
            self.setup_details.get_buffer().set_text('Check the selected runtime to review its exact downloads and current installation state.')
    def runtime_notices(self,_):
        profile=self.setup_profile.get_active_id().upper()
        path=Path('/usr/share/doc/dainet/'+profile+'_RUNTIME_NOTICES.txt') if self.client.config is None else Path(__file__).resolve().parent.parent/('runtime/python/'+profile+'_NOTICES.txt')
        try:
            with path.open('rb') as source:data=source.read(2*1024*1024+1)
            if len(data)>2*1024*1024:raise ValueError('Notices exceed display limit')
            text=data.decode('utf-8')
        except (OSError,ValueError):self.status.set_text('Dependency notices could not be loaded.');return
        dialog=Gtk.Dialog(title=profile+' runtime dependency notices',transient_for=self,modal=True);dialog.add_button('Close',Gtk.ResponseType.CLOSE);dialog.set_default_size(800,600)
        view=Gtk.TextView(editable=False,cursor_visible=False);view.set_wrap_mode(Gtk.WrapMode.WORD_CHAR);view.get_buffer().set_text(text)
        scroll=Gtk.ScrolledWindow();scroll.add(view);dialog.get_content_area().pack_start(scroll,True,True,0);dialog.show_all();dialog.run();dialog.destroy()
    def check_setup(self):
        def failed():
            if self.setup_timer is not None:GLib.source_remove(self.setup_timer);self.setup_timer=None
            self.setup_state=None;self.setup_install_button.set_sensitive(False)
            self.setup_details.get_buffer().set_text('Runtime status could not be refreshed. Setup may still be running. Use Check runtime setup to reconnect; the app will not repeatedly request authorization.')
        profile=self.setup_profile.get_active_id()
        self.task(lambda:self.client.call('runtime-plan',{'profile':profile}),lambda value:self.render_setup(value) if self.setup_profile.get_active_id()==profile else None,failed)
    def render_setup(self,value):
        self.setup_state=value
        phases={'preparing':'Preparing installation','distribution_dependencies':'Installing Linux dependencies','creating_environment':'Creating isolated Python environment','downloading_dependencies':'Downloading verified runtime artifacts','installing_dependencies':'Downloading and installing pinned dependencies','verifying_runtime':'Checking actual runtime imports','activating_runtime':'Activating runtime service','completed':'Setup completed'}
        phase=phases.get((value.get('progress') or {}).get('phase'),'No setup progress recorded')
        label='CUDA' if value['profile']=='cuda-reference-v1' else 'CPU'
        if value['setup_active']:state='Setup is running. It continues if you close this app.'
        elif value['setup_result'] not in ('success','unknown',''):state='Setup failed or was interrupted. Review the service result and retry.'
        elif value['installed'] and value['broker_active']:state=f'Pinned {label} runtime is installed and the broker is active.'
        elif value['installed']:state=f'Pinned {label} runtime is installed; the broker is stopped.'
        else:state=f'The selected {label} runtime is not installed.'
        text=f"{state}\n\n{phase}\nService result: {value['setup_result']}\nRequired free disk: {value['required_free_bytes']/2**30:.0f} GiB\nAvailable disk: {value['free_bytes']/2**30:.1f} GiB\n{value['download_size_note']}\n\n"+(value.get('unavailable_reason','')+'\n\n' if value.get('unavailable_reason') else '')+'Pinned dependencies:\n'+'\n'.join(value['dependencies'])+'\n\nInstalling the runtime does not enable sharing or admit a model. CPU and CUDA use separate environments and starter-model variants. CUDA setup requires an existing compatible NVIDIA driver and does not replace the paid CPU runtime.'
        progress=value.get('progress') or {}
        if progress.get('total_bytes') and progress.get('completed_bytes') is not None:text+=f"\n\nDownloaded / verified: {progress['completed_bytes']:,} / {progress['total_bytes']:,} bytes\n{progress.get('file') or ''}"
        self.setup_details.get_buffer().set_text(text)
        self.setup_install_button.set_sensitive(value['can_install'] and not value['setup_active'])
        if value['setup_active'] and self.setup_timer is None:self.setup_timer=GLib.timeout_add_seconds(2,self.poll_setup)
    def poll_setup(self):
        if self.closed or not self.setup_state or not self.setup_state['setup_active']:
            self.setup_timer=None;return False
        if not self.busy:self.check_setup()
        return True
    def install_runtime(self,_):
        if self.busy or not self.setup_state or self.setup_state['setup_active']:return
        plan=self.setup_state
        dialog=Gtk.MessageDialog(transient_for=self,modal=True,message_type=Gtk.MessageType.QUESTION,buttons=Gtk.ButtonsType.OK_CANCEL,text='Install and activate the selected runtime?')
        dialog.format_secondary_text(f"Profile: {plan['profile']}\nPinned downloads: {plan['download_bytes']:,} bytes before cached files\nRequired free disk: {plan['required_free_bytes']/2**30:.0f} GiB\n\nSetup may download Linux dependencies and restart the runtime broker, interrupting active jobs. CPU and CUDA environments coexist. Installation continues if this window closes; retry resumes verified downloads. GPU drivers, sharing and system Python packages are unchanged.")
        response=dialog.run();dialog.destroy()
        if response!=Gtk.ResponseType.OK:return
        args={'profile':self.setup_profile.get_active_id(),'expected_lock_sha256':plan['lock_sha256'],'expected_catalog_sha256':plan['catalog_sha256'],'accept_install':True}
        if args['profile']=='cuda':args['expected_revision']=plan['expected_revision']
        self.task(lambda:self.client.call('runtime-install',args),lambda _:self.check_setup())
    def models_page(self):
        box=Gtk.Box(orientation=Gtk.Orientation.VERTICAL,spacing=12)
        label=Gtk.Label(label='Inspect signed model metadata, verify local chunks and choose what to keep. Pinning protects downloaded chunks from cache cleanup; it does not admit a model for execution.',xalign=0);label.set_line_wrap(True);box.pack_start(label,False,False,0)
        trained=Gtk.Label(label='Local starter model: SmolLM2 135M Instruct · Apache-2.0\n259 MiB verified download · 2 GiB CPU RAM allowance · 512-token context · short answers\nInstall the CPU runtime in Setup and enable local execution in Resources first.',xalign=0);trained.set_line_wrap(True);box.pack_start(trained,False,False,0)
        catalog_controls=Gtk.Box(spacing=10)
        self.catalog_download_button=Gtk.Button(label='Download / verify starter model');self.catalog_download_button.connect('clicked',self.download_catalog);catalog_controls.pack_start(self.catalog_download_button,False,False,0)
        self.catalog_install_button=Gtk.Button(label='Use starter model locally');self.catalog_install_button.connect('clicked',self.install_catalog);catalog_controls.pack_start(self.catalog_install_button,False,False,0)
        gpu_model=Gtk.Button(label='Use CUDA starter model…');gpu_model.connect('clicked',lambda _:self.install_catalog(profile='cuda'));catalog_controls.pack_start(gpu_model,False,False,0)
        cancel_download=Gtk.Button(label='Cancel download');cancel_download.connect('clicked',lambda _:self.catalog_process.terminate() if self.catalog_process and self.catalog_process.poll() is None else None);catalog_controls.pack_start(cancel_download,False,False,0)
        if self.client.config is not None:
            self.catalog_download_button.set_sensitive(False);self.catalog_install_button.set_sensitive(False);gpu_model.set_sensitive(False)
        box.pack_start(catalog_controls,False,False,0)
        self.catalog_progress=Gtk.Label(label='Pinned publisher revision: 12fd25f77366fa6b3b4b768ec3050bf629380bac. This local model does not confer public network admission.',xalign=0);self.catalog_progress.set_line_wrap(True);box.pack_start(self.catalog_progress,False,False,0)
        self.public_downloading=False
        self.cancel_public_download=Gtk.Button(label='Cancel peer model download');self.cancel_public_download.connect('clicked',self.stop_public_download);box.pack_start(self.cancel_public_download,False,False,0)
        self.public_model_button=Gtk.Button(label='Review governed model download');self.public_model_button.connect('clicked',self.preview_public_model);box.pack_start(self.public_model_button,False,False,0)
        self.stored_model_choice=Gtk.ComboBoxText();box.pack_start(self.stored_model_choice,False,False,0)
        controls=Gtk.Box(spacing=10)
        for action,title in [('inspect','Inspect model'),('health','Verify local chunks'),('pin','Keep on this node'),('unpin','Allow cache cleanup')]:
            button=Gtk.Button(label=title);button.connect('clicked',lambda _,action=action:self.model_operation(action));controls.pack_start(button,False,False,0)
        box.pack_start(controls,False,False,0)
        transfer=Gtk.Box(spacing=8);transfer.pack_start(Gtk.Label(label='Paid download budget (credits):'),False,False,0)
        self.transfer_budget=Gtk.SpinButton.new_with_range(1,1000000000,1);self.transfer_budget.set_value(40);self.transfer_budget.get_accessible().set_name('Paid transfer maximum debit');transfer.pack_start(self.transfer_budget,False,False,0)
        self.transfer_button=Gtk.Button(label='Review paid download batch');self.transfer_button.connect('clicked',self.quote_public_transfer);transfer.pack_start(self.transfer_button,False,False,0);box.pack_start(transfer,False,False,0)
        hint=Gtk.Label(label='Request signed prices for up to 16 missing chunks of the selected governed model. Review exact bytes, provider, verification and maximum charge before funding.',xalign=0);hint.set_line_wrap(True);box.pack_start(hint,False,False,0)
        custody=Gtk.Box(spacing=8);custody.pack_start(Gtk.Label(label='Storage lease budget:'),False,False,0)
        self.custody_budget=Gtk.SpinButton.new_with_range(1,1000000000,1);self.custody_budget.set_value(40);self.custody_budget.get_accessible().set_name('Storage lease maximum debit');custody.pack_start(self.custody_budget,False,False,0)
        custody.pack_start(Gtk.Label(label='Lease seconds:'),False,False,0)
        self.custody_seconds=Gtk.SpinButton.new_with_range(30,300,1);self.custody_seconds.set_value(60);self.custody_seconds.get_accessible().set_name('Storage lease duration seconds');custody.pack_start(self.custody_seconds,False,False,0)
        custody.pack_start(Gtk.Label(label='Sample response seconds:'),False,False,0)
        self.custody_response=Gtk.SpinButton.new_with_range(15,60,1);self.custody_response.set_value(30);self.custody_response.get_accessible().set_name('Storage sample response deadline seconds');custody.pack_start(self.custody_response,False,False,0)
        self.custody_button=Gtk.Button(label='Review storage lease');self.custody_button.connect('clicked',self.quote_public_custody);custody.pack_start(self.custody_button,False,False,0);box.pack_start(custody,False,False,0)
        custody_hint=Gtk.Label(label='Lease up to 16 chunks already held by a provider. Three timed full-chunk samples support an assigned quorum decision; they do not prove continuous possession or separate operators. Lease duration must be at least twice the sample response bound.',xalign=0);custody_hint.set_line_wrap(True);box.pack_start(custody_hint,False,False,0)
        validation=Gtk.Box(spacing=8);validation.pack_start(Gtk.Label(label='Validation budget (credits):'),False,False,0)
        self.validation_budget=Gtk.SpinButton.new_with_range(1,1000000000,1);self.validation_budget.set_value(40);self.validation_budget.get_accessible().set_name('Paid validation maximum debit');validation.pack_start(self.validation_budget,False,False,0)
        self.validation_button=Gtk.Button(label='Review paid model validation');self.validation_button.connect('clicked',self.quote_public_validation);validation.pack_start(self.validation_button,False,False,0);box.pack_start(validation,False,False,0)
        validation_hint=Gtk.Label(label='Fund one fixed CPU validation suite for a signed model proposal. Independent reviewers execute the same suite. A completed negative verdict can be paid; payment does not admit the model.',xalign=0);validation_hint.set_line_wrap(True);box.pack_start(validation_hint,False,False,0)
        replicas=Gtk.Box(spacing=8)
        self.replica_button=Gtk.Button(label='Plan bounded storage renewals');self.replica_button.connect('clicked',self.plan_public_replicas);replicas.pack_start(self.replica_button,False,False,0)
        self.replica_history_button=Gtk.Button(label='Inspect or stop storage plans');self.replica_history_button.connect('clicked',self.inspect_public_replicas);replicas.pack_start(self.replica_history_button,False,False,0)
        box.pack_start(replicas,False,False,0)
        cache=Gtk.Box(spacing=8)
        self.storage_sharing_button=Gtk.Button(label='Review storage sharing');self.storage_sharing_button.connect('clicked',self.change_storage_sharing);cache.pack_start(self.storage_sharing_button,False,False,0)
        self.cache_repair_button=Gtk.Button(label='Maintain selected local copy');self.cache_repair_button.connect('clicked',self.change_cache_root);cache.pack_start(self.cache_repair_button,False,False,0)
        self.cache_remove_button=Gtk.Button(label='Stop maintaining selected copy');self.cache_remove_button.connect('clicked',lambda *_:self.change_cache_root(remove=True));cache.pack_start(self.cache_remove_button,False,False,0)
        self.cache_stop_button=Gtk.Button(label='Stop automatic cache repair');self.cache_stop_button.connect('clicked',lambda *_:self.change_cache_root(disable=True));cache.pack_start(self.cache_stop_button,False,False,0)
        box.pack_start(cache,False,False,0)
        cache_limits=Gtk.Box(spacing=8);cache_limits.pack_start(Gtk.Label(label='Repair response budget (bytes):'),False,False,0)
        self.cache_cycle_bytes=Gtk.SpinButton.new_with_range(65540,16777216,1);self.cache_cycle_bytes.set_value(1048576);self.cache_cycle_bytes.get_accessible().set_name('Cache repair response budget bytes');cache_limits.pack_start(self.cache_cycle_bytes,False,False,0)
        cache_limits.pack_start(Gtk.Label(label='Check interval (seconds):'),False,False,0)
        self.cache_interval=Gtk.SpinButton.new_with_range(5,300,1);self.cache_interval.set_value(15);self.cache_interval.get_accessible().set_name('Cache repair interval seconds');cache_limits.pack_start(self.cache_interval,False,False,0);box.pack_start(cache_limits,False,False,0)
        self.cache_status=Gtk.Label(label='Automatic cache repair is off by default. It uses your allocation and does not spend or create credits.',xalign=0);self.cache_status.set_line_wrap(True);box.pack_start(self.cache_status,False,False,0)
        self.model_details=Gtk.TextView(editable=False,cursor_visible=False);self.model_details.set_wrap_mode(Gtk.WrapMode.WORD_CHAR)
        self.model_details.get_buffer().set_text('Connect to inspect stored models or review the current governed model and its available peers.')
        scroll=Gtk.ScrolledWindow();scroll.add(self.model_details);box.pack_start(scroll,True,True,0)
        page=Gtk.ScrolledWindow();page.set_policy(Gtk.PolicyType.NEVER,Gtk.PolicyType.AUTOMATIC);page.add(box)
        return page
    def review_storage_edit(self,operation,edit,title,description):
        def confirm(plan):
            if not plan['restart_required']:self.status.set_text('Storage settings already match.');return
            dialog=Gtk.MessageDialog(transient_for=self,modal=True,message_type=Gtk.MessageType.WARNING,buttons=Gtk.ButtonsType.OK_CANCEL,text=title)
            dialog.format_secondary_text(description+'\n\nSaving requires a node restart. Active work may be interrupted.')
            dialog.set_default_response(Gtk.ResponseType.CANCEL)
            accepted=dialog.run()==Gtk.ResponseType.OK;dialog.destroy()
            if not accepted:self.status.set_text('Storage change cancelled before saving.');return
            edit['accept_restart']=True
            self.task(lambda:self.client.call(operation+'-apply',{'edit':edit}),lambda _:self.refresh('Storage settings saved. Check node restart before relying on the new policy.'))
        self.task(lambda:self.client.call(operation+'-preview',{'edit':edit}),confirm)
    def change_storage_sharing(self,*_):
        if not self.state or self.busy:return
        enabled=not self.state.get('saved_storage_serving',False)
        edit={'version':1,'expected_revision':self.state['saved_revision'],'enabled':enabled}
        description=('Allow connected peers to read model metadata and content from all stored models, within your network bandwidth limits. This enables content serving only; paid transfer and storage leases require separate prices and finalized funding.' if enabled else 'Stop serving stored model content to peers and disable automatic cache repair. Existing content remains on disk.')
        self.review_storage_edit('storage-sharing',edit,'Enable storage sharing?' if enabled else 'Disable storage sharing?',description)
    def change_cache_root(self,*_,disable=False,remove=False):
        if not self.state or self.busy:return
        if self.state.get('public_account') is None:self.status.set_text('Automatic public cache repair requires a governed public profile.');return
        saved=self.state.get('saved_cache_repair') or {}
        roots=list(saved.get('roots',[]))
        if not disable:
            root=self.stored_model_choice.get_active_id()
            if not root:self.status.set_text('Select a stored admitted model first.');return
            if remove:roots=[r for r in roots if r!=root]
            elif root not in roots:roots.append(root)
        enabled=not disable and bool(roots) and (not remove or saved.get('enabled',False))
        edit={'version':1,'expected_revision':self.state['saved_revision'],'enabled':enabled,'roots':roots,
              'max_cycle_bytes':self.cache_cycle_bytes.get_value_as_int(),
              'interval_seconds':self.cache_interval.get_value_as_int()}
        description=('Maintain one verified local copy of each selected model using available peers. Current governed admission, revocations, your allocation and pause settings still apply. Partial downloads can resume after donor loss. Peer advertisements do not prove independent replicas.\n\n' if enabled else 'Stop automatic repair; retain existing files and partial downloads. Short cache protection expires within two minutes.\n\n')
        description+='Selected models:\n'+('\n'.join(roots) or 'None')+f"\n\nResponse budget per cycle: {edit['max_cycle_bytes']:,} bytes (failed attempts also consume this budget).\nCheck interval: {edit['interval_seconds']} seconds.\nNo automatic credit spending or earnings. Paid storage leases remain separately reviewed."
        if remove:description+='\nRemoving a selection keeps existing files and partial downloads.'
        self.review_storage_edit('public-cache',edit,'Review automatic cache repair?',description)
    def storage_controls(self):
        value=self.state or {};public=value.get('public_account') is not None;cache=value.get('saved_cache_repair') or {}
        self.storage_sharing_button.set_sensitive(not self.busy and value.get('network') is not None)
        self.cache_repair_button.set_sensitive(not self.busy and public)
        self.cache_remove_button.set_sensitive(not self.busy and public and bool(cache.get('roots')))
        self.cache_stop_button.set_sensitive(not self.busy and public and cache.get('enabled',False))
        self.cache_cycle_bytes.set_sensitive(not self.busy and public);self.cache_interval.set_sensitive(not self.busy and public)
    def stop_public_download(self,*_):
        if self.public_downloading:
            self.status.set_text('Cancelling peer download. Verified and partial files will be retained.')
            threading.Thread(target=self.client.close,daemon=True).start()
    def choose_public_catalog(self,selected,service=None):
        if self.busy or self.generating:return
        def choose(value):
            models=value.get('models',[])
            if service is not None:models=[item for item in models if item.get('service')==service]
            if not models:self.status.set_text('No current governed assignment for this service. Refresh after finality recovers.');return
            if len(models)==1:selected(models[0]);return
            dialog=Gtk.Dialog(title='Choose a governed model',transient_for=self,modal=True)
            dialog.add_buttons('Cancel',Gtk.ResponseType.CANCEL,'Review selected model',Gtk.ResponseType.OK)
            dialog.set_default_response(Gtk.ResponseType.CANCEL)
            choices=Gtk.ComboBoxText();choices.get_accessible().set_name('Governed model and service')
            for item in models:choices.append(item['assignment'],item.get('service','model')+' — '+item['root']+' — '+str(len(item['providers']))+' peer sources')
            choices.set_active(0);dialog.get_content_area().pack_start(choices,False,False,12);dialog.show_all()
            answer=dialog.run();assignment=choices.get_active_id();dialog.destroy()
            if answer==Gtk.ResponseType.OK:selected(next(item for item in models if item['assignment']==assignment))
        self.task(lambda:self.client.call('public-model-catalog'),choose)
    def choose_public_inference(self,*_):
        if not self.state or self.state['release_stage']=='private-poc':
            self.status.set_text('Connect to a configured public candidate to discover community models.');return
        def selected(item):
            self.remote_model_profile=item['profile_fingerprint'];self.remote_model_roots.add(item['root'])
            self.render(self.state);self.model_choice.set_active_id(item['root']);self.mode_choice.set_active_id('community')
            self.inference_status.set_text('Community model selected. Enter a prompt and spending limit to review a quote before funding.')
        self.choose_public_catalog(selected,'inference')
    def preview_public_model(self,*_):
        if self.busy:return
        def review(value):
            self.model_details.get_buffer().set_text(f"{value['name']}\nLicense declaration: {value['license']}\nDownload: {value['total_size']/2**20:.2f} MiB\nRuntime: {value['runtime']}\n{value['tested_compatibility']}\n\nContent identity: {value['root']}\nFinalized assignment: {value['assignment']}")
            if not value['providers']:
                self.status.set_text('No connected peer currently advertises this governed model. Refresh after peers reconnect.');return
            dialog=Gtk.MessageDialog(transient_for=self,modal=True,message_type=Gtk.MessageType.QUESTION,buttons=Gtk.ButtonsType.OK_CANCEL,text='Download the governed model from peers?')
            dialog.set_default_response(Gtk.ResponseType.CANCEL)
            dialog.format_secondary_text(f"Download and verify {value['total_size']:,} bytes from {len(value['providers'])} reviewed peer sources. License declaration: {value['license']}. This download costs no credits.\n\nThe node will verify model admission separately. Downloading does not enable sharing or authorize paid work. A transfer can take up to ten minutes; use Cancel peer model download to stop it. Verified and partial files are retained, so retry can resume.\n\nPeer sources:\n"+'\n'.join(value['providers']))
            answer=dialog.run();dialog.destroy()
            if answer!=Gtk.ResponseType.OK:return
            approval={key:value[key] for key in ('root','assignment','profile_fingerprint','providers')}
            approval.update(maximum_bytes=value['total_size'],accept=True)
            self.public_downloading=True
            def done(result):
                self.public_downloading=False;self.refresh('Model chunks verified. Network admission: '+result['admission']+'.')
            def failed():self.public_downloading=False
            self.task(lambda:self.client.call('public-model-download',approval),done,failed)
        self.choose_public_catalog(lambda item:self.task(lambda:self.client.call('public-model-select',{'assignment':item['assignment']}),review))
    def download_catalog(self,*_):
        if self.busy or self.catalog_downloading or self.client.config is not None:return
        dialog=Gtk.MessageDialog(transient_for=self,modal=True,message_type=Gtk.MessageType.QUESTION,buttons=Gtk.ButtonsType.OK_CANCEL,text='Download the local starter model?')
        dialog.format_secondary_text('Download 271,176,505 bytes of pinned weights, tokenizer and publisher metadata from Hugging Face. The publisher declares Apache-2.0. Copies are kept in your user cache; interrupted downloads resume when retried.\n\nThe model is small and can give inaccurate answers. Local activation requires separate administrator authorization. Use Cancel download to stop it; verified and partial files are retained.')
        response=dialog.run();dialog.destroy()
        if response!=Gtk.ResponseType.OK:return
        import subprocess
        from catalog import download_directory
        self.catalog_downloading=True
        def progress(value):
            if not self.closed:
                if 'completed_bytes' in value:self.catalog_progress.set_text(f"{value['phase'].capitalize()}: {value['completed_bytes']/2**20:.1f} / {value['total_bytes']/2**20:.1f} MiB — {value['file']}")
            return False
        def work():
            directory=download_directory();directory.parent.mkdir(parents=True,exist_ok=True,mode=0o700)
            process=subprocess.Popen(['/usr/bin/python3','-I','/usr/lib/dainet/runtime/fetch_model.py',str(directory)],stdout=subprocess.PIPE,stderr=subprocess.DEVNULL,text=True)
            self.catalog_process=process;completed=False;failure=None
            try:
                while True:
                    line=process.stdout.readline(4097)
                    if not line:break
                    if len(line)>4096:raise RuntimeError('Invalid catalog progress')
                    value=json.loads(line);GLib.idle_add(progress,value)
                    if value.get('phase')=='complete':completed=True
                    if value.get('phase')=='failed':failure=value.get('error')
                if process.wait(timeout=5) or not completed:raise RuntimeError(failure or 'Download interrupted; retry to resume')
            finally:
                if process.poll() is None:process.terminate();process.wait(timeout=5)
                process.stdout.close();self.catalog_process=None;self.catalog_downloading=False
            return True
        def failed():
            self.catalog_downloading=False
            self.catalog_progress.set_text('Download did not complete. Partial files are retained; retry to resume and verify them.')
        self.task(work,lambda _:self.catalog_progress.set_text('All publisher files verified. Choose “Use starter model locally” to review activation.'),failed)
    def install_catalog(self,*_,profile="cpu"):
        if self.busy or self.client.config is not None:return
        if not self.state or not self.state.get('local_onboarding_available'):
            self.status.set_text('Connect to a local-only node first. A community registry requires independent model admission.');return
        dialog=Gtk.MessageDialog(transient_for=self,modal=True,message_type=Gtk.MessageType.QUESTION,buttons=Gtk.ButtonsType.OK_CANCEL,text='Enable the '+('CUDA' if profile=='cuda' else 'CPU')+' starter model for local inference?')
        dialog.format_secondary_text(('The CUDA variant requires its separately installed runtime and explicit whole-device GPU allocation. ' if profile=='cuda' else '')+'Import the verified downloaded files into this node, allow local inference and restart active DAInet services. Running jobs may be interrupted. The model requires local CPU execution enabled with at least 2 GiB RAM; your resource limits stay in effect.\n\nSharing must be disabled. This action grants no network admission or credits. A loopback-only API is configured if none exists.')
        response=dialog.run();dialog.destroy()
        if response!=Gtk.ResponseType.OK:return
        revision=self.state['saved_revision']
        def done(value):
            self.catalog_progress.set_text('Model imported and locally authorized. '+('Service activation is pending; inspect node status.' if value['restart_pending'] else 'Open Use AI to run it.'))
            self.refresh()
        self.task(lambda:self.client.call('catalog-install',{'expected_revision':revision,'accept_install':True,'profile':profile}),done)
    def quote_public_transfer(self,*_,root=None):
        if self.busy or self.generating:return
        root=root or self.stored_model_choice.get_active_id()
        if not root:
            self.choose_public_catalog(lambda item:self.quote_public_transfer(root=item['root']),'transfer');return
        budget=int(self.transfer_budget.get_value())
        def quote():
            selected=root
            return self.client.call('public-transfer-quote',{'root':selected,'budget':budget})
        def confirm(plan):
            if plan.get('work_class')!='transfer' or plan.get('units')!='verified_bytes':raise ValueError('Invalid transfer quote')
            root=plan['root']
            lines='\n'.join(f"Role {line['role']}: up to {line['maximum_charge']} credits" for line in plan['lines'])
            chunks='\n'.join(f"{row['hash']} — {row['bytes']:,} bytes" for row in plan['chunks'])
            dialog=Gtk.MessageDialog(transient_for=self,modal=True,message_type=Gtk.MessageType.QUESTION,buttons=Gtk.ButtonsType.OK_CANCEL,text='Fund this content transfer?')
            dialog.set_default_response(Gtk.ResponseType.CANCEL)
            dialog.format_secondary_text(f"Maximum debit: {plan['maximum_debit']} public credits\nReserved at these prices: {plan['reserved']}\nContent bytes: {plan['content_bytes']:,}\nProvider: {plan['provider']}\nRecipient: {plan['recipient']}\nModel: {root}\n\n{lines}\n\n{chunks}\n\n{plan['verification']}\n{plan['privacy']}\n\nRetries do not increase paid byte units. Cancellation requests an ordered stop; already-started work can be charged. An interrupted transfer may require a new separately approved request after settlement. Downloaded content remains subject to cache cleanup unless pinned.")
            response=dialog.run();dialog.destroy()
            if response!=Gtk.ResponseType.OK:self.status.set_text('Transfer cancelled before approval. No credits reserved.');return
            approval={'plan_hex':plan['plan_hex'],'intent':plan['intent'],'maximum_debit':plan['maximum_debit'],'accept':True}
            def follow(value):
                self.stack.set_visible_child_name('inference');self.follow_public_request(value['intent'])
            self.task(lambda:self.client.call('public-transfer-submit',approval),follow)
        self.task(quote,confirm)
    def quote_public_validation(self,*_,root=None):
        if self.busy or self.generating:return
        root=root or self.stored_model_choice.get_active_id()
        if not root:
            self.choose_public_catalog(lambda item:self.quote_public_validation(root=item['root']),'validation');return
        self.validation_budget.update()
        values={'root':root,'budget':self.validation_budget.get_value_as_int()}
        def confirm(plan):
            if plan.get('work_class')!='validation' or plan.get('units')!='completed_suite_executions':raise ValueError('Invalid validation quote')
            lines='\n'.join(f"Role {line['role']}: up to {line['maximum_charge']} credits" for line in plan['lines'])
            dialog=Gtk.MessageDialog(transient_for=self,modal=True,message_type=Gtk.MessageType.QUESTION,buttons=Gtk.ButtonsType.OK_CANCEL,text='Fund this model validation?')
            dialog.set_default_response(Gtk.ResponseType.CANCEL)
            dialog.format_secondary_text(f"Maximum debit: {plan['maximum_debit']} public credits\nReserved at these prices: {plan['reserved']}\nProvider: {plan['provider']}\nModel: {plan['root']}\nProposal: {plan['proposal']}\nProposer: {plan['proposer']}\n\n{lines}\n\nOne fixed CPU suite execution. A matching completed negative verdict can be paid. Payment grants no model admission or registry voting rights.\n\n{plan['verification']}\n{plan['privacy']}\n\nCancellation requests an ordered stop; already-started work can be charged.")
            response=dialog.run();dialog.destroy()
            if response!=Gtk.ResponseType.OK:self.status.set_text('Validation cancelled before approval. No credits reserved.');return
            approval={'plan_hex':plan['plan_hex'],'intent':plan['intent'],'maximum_debit':plan['maximum_debit'],'accept':True}
            def follow(value):
                self.stack.set_visible_child_name('inference');self.follow_public_request(value['intent'])
            self.task(lambda:self.client.call('public-validation-submit',approval),follow)
        self.task(lambda:self.client.call('public-validation-quote',values),confirm)
    def change_validation_consent(self,*_):
        if self.busy or not self.state:return
        enabled=not self.state.get('saved_validation_consent',False)
        edit={'version':1,'expected_revision':self.state['saved_revision'],'enabled':enabled}
        def confirm(plan):
            if not plan['restart_required']:self.status.set_text('Validation permission already matches.');return
            dialog=Gtk.MessageDialog(transient_for=self,modal=True,message_type=Gtk.MessageType.WARNING,buttons=Gtk.ButtonsType.OK_CANCEL,text='Allow proposed-model validation?' if enabled else 'Stop new proposed-model validation?')
            dialog.set_default_response(Gtk.ResponseType.CANCEL)
            dialog.format_secondary_text(('Allow the fixed CPU validation suite to execute eligible signed model proposals before model admission. This grants no registry voting rights. Contribution, resource allocation and validation prices remain separate settings.' if enabled else 'Stop admitting new proposed-model validation work. Completed work can still settle under its original funding.')+'\n\nSaving requires a node restart. Running work may be interrupted.')
            response=dialog.run();dialog.destroy()
            if response!=Gtk.ResponseType.OK:return
            edit['accept_restart']=True
            self.task(lambda:self.client.call('public-validation-consent-apply',{'edit':edit}),lambda _:self.refresh())
        self.task(lambda:self.client.call('public-validation-consent-preview',{'edit':edit}),confirm)
    def quote_public_custody(self,*_,root=None):
        if self.busy or self.generating:return
        root=root or self.stored_model_choice.get_active_id()
        if not root:
            self.choose_public_catalog(lambda item:self.quote_public_custody(root=item['root']),'custody');return
        for field in (self.custody_budget,self.custody_seconds,self.custody_response):field.update()
        values={'budget':self.custody_budget.get_value_as_int(),'lease_seconds':self.custody_seconds.get_value_as_int(),'response_seconds':self.custody_response.get_value_as_int()}
        if values['lease_seconds']<2*values['response_seconds']:self.status.set_text('Lease duration must be at least twice the sample response deadline.');return
        def quote():
            selected=root
            return self.client.call('public-custody-quote',dict(values,root=selected))
        def confirm(plan):
            if plan.get('work_class')!='custody' or plan.get('units')!='byte_seconds':raise ValueError('Invalid storage lease quote')
            lines='\n'.join(f"Role {line['role']}: up to {line['maximum_charge']} credits" for line in plan['lines'])
            chunks='\n'.join(f"{row['hash']} — {row['bytes']:,} bytes" for row in plan['chunks'])
            dialog=Gtk.MessageDialog(transient_for=self,modal=True,message_type=Gtk.MessageType.QUESTION,buttons=Gtk.ButtonsType.OK_CANCEL,text='Fund this sampled storage lease?')
            dialog.set_default_response(Gtk.ResponseType.CANCEL)
            dialog.format_secondary_text(f"Maximum debit: {plan['maximum_debit']} public credits\nReserved at these prices: {plan['reserved']}\nContent bytes: {plan['content_bytes']:,}\nLease: {plan['lease_seconds']} seconds\nSample response: {plan['response_seconds']} seconds\nUnits: {plan['byte_seconds']:,} byte-seconds\nProvider: {plan['provider']}\nModel: {plan['root']}\n\n{lines}\n\n{chunks}\n\n{plan['verification']}\n{plan['privacy']}\n\nSampling and retries do not increase the agreed units. Cancellation requests an ordered stop; already-started work can be charged. Interruption cannot resume the observation and may require a new separately approved request after settlement. Storage protection ends when the bounded lease closes.")
            response=dialog.run();dialog.destroy()
            if response!=Gtk.ResponseType.OK:self.status.set_text('Storage lease cancelled before approval. No credits reserved.');return
            approval={'plan_hex':plan['plan_hex'],'intent':plan['intent'],'maximum_debit':plan['maximum_debit'],'accept':True}
            def follow(value):
                self.stack.set_visible_child_name('inference');self.follow_public_request(value['intent'])
            self.task(lambda:self.client.call('public-custody-submit',approval),follow)
        self.task(quote,confirm)
    def plan_public_replicas(self,*_,root=None):
        if self.busy or self.generating:return
        root=root or self.stored_model_choice.get_active_id()
        if not root:
            self.choose_public_catalog(lambda item:self.plan_public_replicas(root=item['root']),'custody');return
        dialog=Gtk.Dialog(title='Bounded storage renewals',transient_for=self,modal=True)
        dialog.add_buttons('Cancel',Gtk.ResponseType.CANCEL,'Review',Gtk.ResponseType.OK);dialog.set_default_response(Gtk.ResponseType.CANCEL)
        grid=Gtk.Grid(column_spacing=12,row_spacing=8,margin=12);dialog.get_content_area().pack_start(grid,True,True,0)
        fields={}
        for row,(key,label,maximum,default) in enumerate([('slots','Distinct provider slots',4,1),('maximum_attempts','Maximum lease attempts',32,2),('maximum_debit','Total credit ceiling',1000000000,80),('attempt_debit','Credit ceiling per attempt',1000000000,40),('duration_seconds','Approval lifetime in seconds',604800,3600),('lease_seconds','Lease duration in seconds',300,self.custody_seconds.get_value_as_int()),('response_seconds','Sample response in seconds',60,self.custody_response.get_value_as_int())]):
            field=Gtk.SpinButton.new_with_range(1,maximum,1);field.set_value(default);field.get_accessible().set_name(label);fields[key]=field
            grid.attach(Gtk.Label(label=label,xalign=0),0,row,1,1);grid.attach(field,1,row,1,1)
        hint=Gtk.Label(label='Only consenting peers that hold the selected chunks can quote. Each attempt consumes its full ceiling even if refunded. Settled rounds may leave gaps in storage coverage.',xalign=0);hint.set_line_wrap(True);grid.attach(hint,0,len(fields),2,1)
        dialog.show_all();response=dialog.run()
        for field in fields.values():field.update()
        values={key:field.get_value_as_int() for key,field in fields.items()};dialog.destroy()
        if response!=Gtk.ResponseType.OK:return
        values['root']=root
        def confirm(preview):
            policy=preview['policy']
            peers='\n'.join('ed25519:'+key for key in policy['providers']);chunks='\n'.join(policy['chunks'])
            review=Gtk.MessageDialog(transient_for=self,modal=True,message_type=Gtk.MessageType.QUESTION,buttons=Gtk.ButtonsType.OK_CANCEL,text='Authorize these bounded storage renewals?');review.set_default_response(Gtk.ResponseType.CANCEL)
            review.format_secondary_text(f"Total ceiling: {policy['maximum_debit']} credits; per attempt: {policy['attempt_debit']}\nMaximum attempts: {policy['maximum_attempts']}; provider slots: {policy['slots']}\nLease: {policy['lease_seconds']} seconds; sample response: {policy['response_seconds']} seconds\nApproval expires at Unix time {policy['expires']}\nModel: {policy['root']}\nAssignment: {policy['assignment']}\nNetwork: {policy['network']}\nProfile pin: {policy['fingerprint']}\n\nAllowed providers:\n{peers}\n\nExact chunks:\n{chunks}\n\n{preview['scope']}\n{preview['consent']}")
            answer=review.run();review.destroy()
            if answer!=Gtk.ResponseType.OK:self.status.set_text('Storage plan cancelled. No renewal authority saved.');return
            self.task(lambda:self.client.call('public-replica-approve',{'id':preview['id'],'policy':policy,'accept':True}),lambda value:self.status.set_text('Storage plan approved: '+value['id']+'. Inspect or stop it from Models.'))
        self.task(lambda:self.client.call('public-replica-preview',values),confirm)
    def inspect_public_replicas(self,*_):
        if self.busy:return
        def choose(value):
            rows=value['policies']
            if not rows:self.status.set_text('No approved storage renewal plans.');return
            dialog=Gtk.Dialog(title='Storage renewal plans',transient_for=self,modal=True);dialog.add_buttons('Close',Gtk.ResponseType.CANCEL,'Inspect',Gtk.ResponseType.OK);dialog.set_default_response(Gtk.ResponseType.CANCEL)
            choice=Gtk.ComboBoxText()
            for row in rows:choice.append(row['id'],f"{row['id'][:12]} — {row['status']} — ceiling used {row['allocated_ceiling']}/{row['maximum_debit']} — terminal attempts {row['terminal']}/{row['attempts']}")
            choice.set_active(0);dialog.get_content_area().pack_start(choice,True,True,12);dialog.show_all();answer=dialog.run();selected=choice.get_active_id();dialog.destroy()
            if answer==Gtk.ResponseType.OK:self.task(lambda:self.client.call('public-replica-status',{'id':selected}),detail)
        def detail(value):
            attempts='\n'.join(f"Slot {a['slot']}: {a['intent'][:12]} — {a['status'] or 'pending'}; charged {a['charged'] if a['charged'] is not None else 'unknown'}; refunded {a['refunded'] if a['refunded'] is not None else 'unknown'}" for a in value['attempts'])
            dialog=Gtk.MessageDialog(transient_for=self,modal=True,message_type=Gtk.MessageType.INFO,buttons=Gtk.ButtonsType.NONE,text='Storage renewal plan')
            dialog.add_button('Close',Gtk.ResponseType.CANCEL)
            if not value['stopped']:dialog.add_button('Stop and request cancellation',Gtk.ResponseType.OK)
            dialog.set_default_response(Gtk.ResponseType.CANCEL);dialog.format_secondary_text(f"{value['id']}\n{value['status']}\nCeiling consumed: {value['allocated_ceiling']} / {value['policy']['maximum_debit']} credits\n{attempts}\n\n{value['scope']}\nStopping prevents new attempts. Already-started work may still be charged.")
            answer=dialog.run();dialog.destroy()
            if answer==Gtk.ResponseType.OK:self.task(lambda:self.client.call('public-replica-stop',{'id':value['id'],'accept':True}),lambda _:self.status.set_text('Storage plan stopped; pending cancellation follows settlement rules.'))
        self.task(lambda:self.client.call('public-replica-list'),choose)
    def model_operation(self,action):
        root=self.stored_model_choice.get_active_id()
        if not root:self.status.set_text('No stored model selected.');return
        if self.busy:return
        if action=='unpin':
            dialog=Gtk.MessageDialog(transient_for=self,modal=True,message_type=Gtk.MessageType.QUESTION,buttons=Gtk.ButtonsType.OK_CANCEL,text='Allow this model’s chunks to be cleaned up?')
            dialog.format_secondary_text('This removes the local pin. Active leases and job reservations still protect their chunks. This action does not immediately delete files.\n\n'+root)
            response=dialog.run();dialog.destroy()
            if response!=Gtk.ResponseType.OK:return
        def display(value):
            if self.stored_model_choice.get_active_id()!=root:return
            if action=='inspect':
                text=f"{value['name']} · {value['model_version']}\n\nLicense declaration: {value['license']}\nArchitecture: {value['architecture']}\nWeights: {value['weight_format']}\nTotal artifacts: {value['total_size']/2**20:.2f} MiB\nDeclared minimum RAM: {value['minimum_ram']/2**20:.0f} MiB\nDeclared minimum VRAM: {value['minimum_vram']/2**20:.0f} MiB\nRuntime: {value['runtime']} {value['runtime_version']}\nExecution strategies: {', '.join(value['strategies'])}\nTested compatibility declaration: {value['tested_compatibility']}\n\nContent identity: {root}\n\nManifest declarations do not establish network admission or hardware compatibility."
            elif action=='health':text=f"Verified local chunks: {value['verified_chunks']} / {value['total_chunks']}\n\n{root}\n\nThis check verifies local artifact integrity. It does not prove network redundancy or model admission."
            else:text=f"{root}\n\n"+('Local pin enabled. Verified chunks are protected from cache cleanup.' if action=='pin' else 'Local pin removed. Cache cleanup may reclaim chunks after other protections expire.')
            self.model_details.get_buffer().set_text(text)
        self.task(lambda:self.client.call('model-'+action,{'root':root}),display)
    def settings_page(self):
        box=Gtk.Box(orientation=Gtk.Orientation.VERTICAL,spacing=12)
        self.join_button=Gtk.Button(label='Join a peer network candidate…');self.join_button.set_sensitive(False);self.join_button.connect('clicked',self.join_network);box.pack_start(self.join_button,False,False,0)
        self.recovery_button=Gtk.Button(label='Recover expired network trust…');self.recovery_button.set_sensitive(False);self.recovery_button.connect('clicked',self.recover_trust);box.pack_start(self.recovery_button,False,False,0)
        self.recovery_status_button=Gtk.Button(label='Check recovery status');self.recovery_status_button.set_sensitive(False);self.recovery_status_button.connect('clicked',self.check_recovery);box.pack_start(self.recovery_status_button,False,False,0)
        self.update_button=Gtk.Button(label='Review downloaded update…');self.update_button.connect('clicked',self.review_update);self.update_button.set_sensitive(self.client.config is None);box.pack_start(self.update_button,False,False,0)
        update_status=Gtk.Button(label='Check update status');update_status.connect('clicked',self.check_update);update_status.set_sensitive(self.client.config is None);box.pack_start(update_status,False,False,0)
        self.update_details=Gtk.Label(label='Updates require a release key independently installed by your administrator. Select the package beside its .sha256 and .sha256.asc files.',xalign=0);self.update_details.set_line_wrap(True);self.update_details.set_selectable(True);box.pack_start(self.update_details,False,False,0)
        label=Gtk.Label(label='When you close the app',xalign=0);box.pack_start(label,False,False,0)
        self.close_choice=Gtk.ComboBoxText()
        for key,title in [('ask','Ask every time'),('background','Keep the node running in the background'),('pause','Pause the node before closing')]:self.close_choice.append(key,title)
        self.close_choice.set_active_id(self.preferences.close_action);box.pack_start(self.close_choice,False,False,0)
        self.save_preferences=Gtk.Button(label='Save app preference');self.save_preferences.connect('clicked',self.save_close_preference);box.pack_start(self.save_preferences,False,False,0)
        details=Gtk.Label(label='First join uses a peer-supplied profile and a fingerprint compared independently with network participants. It keeps contribution disabled and grants no credits or voting rights. Existing network trust cannot be replaced here. Production acceptance remains pending.\n\nThis close preference applies to this node and your Linux user. Pausing lasts until the node is resumed or its service restarts. Closing the window cancels inference requests started here. A confirmed software update continues as a system service. Tray pause/resume opens the manager before any administrator authorization.',xalign=0,yalign=0);details.set_line_wrap(True);box.pack_start(details,False,False,0)
        self.tray_status=Gtk.Label(label='Checking desktop tray support…',xalign=0);self.tray_status.set_line_wrap(True);box.pack_start(self.tray_status,False,False,0)
        return box
    def check_update(self,*_):
        if self.busy or self.client.config is not None:return
        def display(value):
            self.update_details.set_text('Update: '+value['phase'].replace('_',' ')+'.\nService: '+('running' if value['active'] else value['service_result'])+'\n'+('Trusted release key configured.' if value['release_key_configured'] else 'No trusted release key configured.')+'\n'+('Version: '+value['target_version'] if value.get('target_version') else ''))
        self.task(lambda:self.client.call('update-status'),display)
    def review_update(self,*_):
        if self.busy or self.client.config is not None:return
        chooser=Gtk.FileChooserDialog(title='Select signed DAInet update',transient_for=self,action=Gtk.FileChooserAction.OPEN)
        chooser.add_buttons('Cancel',Gtk.ResponseType.CANCEL,'Review',Gtk.ResponseType.OK)
        response=chooser.run();path=chooser.get_filename();chooser.destroy()
        if response!=Gtk.ResponseType.OK or not path:return
        def prepare():
            from updates import import_download
            return self.client.call('update-plan',import_download(path))
        def confirm(plan):
            dialog=Gtk.MessageDialog(transient_for=self,modal=True,message_type=Gtk.MessageType.WARNING,buttons=Gtk.ButtonsType.OK_CANCEL,text='Install this verified update?')
            dialog.format_secondary_text(f"Installed: {plan['installed_version']}\nUpdate: {plan['target_version']}\nRelease signer: {plan['signing_fingerprint']}\nPackage SHA-256: {plan['sha256']}\n\nInstallation may download Linux dependencies and restart active services, interrupting jobs. Your existing node configuration is preserved. Installation continues if this window closes. Reopen the app after completion. Cancel installs nothing.")
            dialog.set_default_response(Gtk.ResponseType.CANCEL)
            accepted=dialog.run()==Gtk.ResponseType.OK;dialog.destroy()
            if not accepted:self.status.set_text('Update cancelled before installation.');return
            arguments={key:plan[key] for key in ('package','sha256','plan_sha256')};arguments['accept_install']=True
            self.task(lambda:self.client.call('update-install',arguments),lambda _:self.check_update())
        self.task(prepare,confirm)
    def allocate_gpu(self,*_):
        from gpu import allocate
        allocate(self)
    def recover_trust(self,*_):
        from recovery import review
        review(self)
    def check_recovery(self,*_):
        from recovery import status
        status(self)
    def join_network(self,*_):
        if self.busy or not self.state or not self.state.get('network_join_available'):return
        chooser=Gtk.FileChooserDialog(title='Select peer network bundle',transient_for=self,action=Gtk.FileChooserAction.OPEN)
        chooser.add_buttons('Cancel',Gtk.ResponseType.CANCEL,'Review',Gtk.ResponseType.OK)
        response=chooser.run();path=chooser.get_filename();chooser.destroy()
        if response!=Gtk.ResponseType.OK or not path:return
        try:
            bundle=json.loads(read_local_request(path,24000))
            if type(bundle) is not dict or set(bundle)!={'profile','registry'}:raise ValueError('Network bundle must contain only profile and registry.')
        except (OSError,ValueError) as error:self.status.set_text(str(error));return
        dialog=Gtk.MessageDialog(transient_for=self,modal=True,message_type=Gtk.MessageType.WARNING,buttons=Gtk.ButtonsType.OK_CANCEL,text='Verify the network fingerprint')
        dialog.format_secondary_text('Enter the 64-character profile fingerprint you compared through independent network participants. A fingerprint supplied only with this file cannot establish trust.')
        pin=Gtk.Entry();pin.set_max_length(64);pin.set_placeholder_text('Independently checked profile fingerprint');dialog.get_content_area().pack_start(pin,False,False,8);pin.show();dialog.set_default_response(Gtk.ResponseType.CANCEL)
        response=dialog.run();fingerprint=pin.get_text().strip();dialog.destroy()
        if response!=Gtk.ResponseType.OK:return
        if not re.fullmatch('[0-9a-f]{64}',fingerprint):self.status.set_text('Enter a lowercase 64-character fingerprint.');return
        edit={'version':1,'expected_revision':self.state['saved_revision'],'profile':bundle['profile'],'registry':bundle['registry'],'expected_fingerprint':fingerprint}
        self.review_network_join(edit)
    def review_network_join(self,edit):
        def confirmed(plan):
            dialog=Gtk.MessageDialog(transient_for=self,modal=True,message_type=Gtk.MessageType.WARNING,buttons=Gtk.ButtonsType.OK_CANCEL,text='Join this peer network candidate?')
            dialog.format_secondary_text(f"Network: {plan['network_id']} ({plan['mode']})\nFingerprint: {plan['profile_fingerprint']}\nCheckpoint: {plan['checkpoint_height']}\nFinality peers: {len(plan['finality_peers'])}\n\nThis configures TCP and QUIC listeners on available ports selected by the operating system. Peers see your network address. Compute and storage contribution remain disabled. Public balances require fresh quorum-verified proofs; private credits are not imported. Active services restart and running jobs may be interrupted.")
            dialog.set_default_response(Gtk.ResponseType.CANCEL);response=dialog.run();dialog.destroy()
            if response!=Gtk.ResponseType.OK:self.status.set_text('Network join cancelled. Configuration was not changed.');return
            edit['accept_restart']=True
            self.task(lambda:self.client.call('network-join-apply',{'edit':edit}),lambda _:self.refresh('Network candidate saved. Check restart and verified finality before funding.'))
        self.task(lambda:self.client.call('network-join-preview',{'edit':edit}),confirmed)
    def save_close_preference(self,_):
        try:self.preferences.save(self.close_choice.get_active_id())
        except (OSError,ValueError):self.status.set_text('Could not save the app preference. The previous setting is still in effect.');return
        self.status.set_text('App preference saved. Node configuration was not changed.')
    def request_close(self,*_,force_exit=False):
        if self.busy:self.status.set_text('Wait for the current node operation to finish before closing.');return True
        action=self.preferences.close_action;remember=False
        if action=='ask' or self.generating:
            dialog=Gtk.MessageDialog(transient_for=self,modal=True,message_type=Gtk.MessageType.QUESTION,buttons=Gtk.ButtonsType.NONE,text='What should the node do when you close DAInet?')
            destination='The manager will remain in the tray.' if self.tray.available and not force_exit else 'Reopen the manager from the application menu.'
            dialog.format_secondary_text('Keep running preserves the current contribution state. Pause stops node work until it is resumed or its service restarts. Any request started in this window will be cancelled. '+destination)
            dialog.add_button('Cancel',Gtk.ResponseType.CANCEL);dialog.add_button('Keep running and close',1);dialog.add_button('Pause and close',2);dialog.set_default_response(Gtk.ResponseType.CANCEL)
            checkbox=Gtk.CheckButton(label='Remember this choice for this node');dialog.get_content_area().pack_start(checkbox,False,False,8);checkbox.show()
            response=dialog.run();remember=checkbox.get_active();dialog.destroy()
            if response not in (1,2):return True
            action='background' if response==1 else 'pause'
        def work():
            if self.public_intent:self.client.call('public-cancel',{'intent':self.public_intent,'accept':True})
            if action=='pause':
                self.client.call('pause')
                if not self.client.call('snapshot')['paused']:raise RuntimeError('The node did not confirm pause. The app will stay open.')
            if self.inference_client:self.inference_client.close()
            if remember:self.preferences.save(action)
        def finish(_):
            if self.catalog_process and self.catalog_process.poll() is None:self.catalog_process.terminate()
            if action=='background' and not force_exit and self.tray.available:self.hide()
            else:self.destroy()
        self.task(work,finish)
        return True
    def change_pause(self,desired):
        if self.closed or self.busy:return
        def work():
            value=self.client.call('snapshot')
            if value['paused']!=desired:self.client.call('pause' if desired else 'resume')
            value=self.client.call('snapshot')
            if value['paused']!=desired:raise RuntimeError('The node did not confirm the requested state. Refresh before retrying.')
            value['credit_report']=self.client.call('credits')
            return value
        self.task(work,self.render,self.tray.stale)
    def resource_page(self):
        scroll=Gtk.ScrolledWindow();scroll.set_policy(Gtk.PolicyType.NEVER,Gtk.PolicyType.AUTOMATIC)
        box=Gtk.Box(orientation=Gtk.Orientation.VERTICAL,spacing=12);box.set_margin_end(12);scroll.add(box)
        label=Gtk.Label(label='Set locally enforced limits. Preview changes before saving. A restart can interrupt running jobs. CPU percentage is per selected core. These controls do not enable community sharing.',xalign=0);label.set_line_wrap(True);box.pack_start(label,False,False,0)
        self.hardware_button=Gtk.Button.new_with_mnemonic('_Inspect hardware');self.hardware_button.connect('clicked',self.inspect_hardware);box.pack_start(self.hardware_button,False,False,0)
        self.hardware_status=Gtk.Label(label='Hardware has not been inspected. Available memory and power state are observations, not reserved capacity.',xalign=0);self.hardware_status.set_line_wrap(True);self.hardware_status.set_selectable(True);box.pack_start(self.hardware_status,False,False,0)
        grid=Gtk.Grid(column_spacing=18,row_spacing=10);box.pack_start(grid,False,False,0)
        specs=[('cores','CPU cores',1,256,1,1),('cpu_percent','CPU per core (%)',1,100,1,1),('ram_bytes','Worker RAM (GiB)',.0625,256,.25,2**30),('reserve_ram_bytes','Keep free RAM (GiB)',0,256,.25,2**30),('storage_quota','Model storage quota (GiB)',.0625,4096,1,2**30),('minimum_disk_bytes','Keep free disk (MiB)',0,1048576,16,2**20),('ingress_bytes_per_second','Download limit (MiB/s)',.0625,1024,.25,2**20),('egress_bytes_per_second','Upload limit (MiB/s)',.0625,1024,.25,2**20),('max_seconds','Maximum job duration (seconds)',1,600,1,1),('max_output_bytes','Maximum job output (KiB)',1/1024,64,1,1024)]
        for row,(key,title,minimum,maximum,step,scale) in enumerate(specs):
            self.field_labels[key]=title
            label=Gtk.Label(label=title,xalign=0);grid.attach(label,0,row,1,1)
            field=Gtk.SpinButton.new_with_range(minimum,maximum,step);field.set_digits(3 if scale>1 else 0);field.set_numeric(True)
            field.get_accessible().set_name(title);label.set_mnemonic_widget(field)
            if key=='max_output_bytes':field.set_tooltip_text('Includes internal status messages as well as generated text. Very small limits can terminate a request before text is produced.')
            if key=='minimum_disk_bytes':field.set_tooltip_text('Free disk required before runtime scratch allocation and replication work. This does not reserve disk from other applications.')
            grid.attach(field,1,row,1,1);self.fields[key]=(field,scale)
        self.schedule=Gtk.Entry();self.schedule.set_max_length(255);self.schedule.set_placeholder_text('00:00-24:00')
        self.schedule.get_accessible().set_name('Allowed hours in UTC')
        self.schedule.get_accessible().set_description('One to sixteen daily time intervals, such as 08:00-12:00, 13:00-18:00. End time is exclusive. Split intervals that cross midnight.')
        label=Gtk.Label.new_with_mnemonic('_Allowed hours (UTC)');label.set_xalign(0);label.set_mnemonic_widget(self.schedule)
        box.pack_start(label,False,False,0);box.pack_start(self.schedule,False,False,0)
        hint=Gtk.Label(label='Daily UTC intervals, separated by commas: 08:00-12:00, 13:00-18:00. Use 00:00-24:00 for all day. Split overnight hours into two intervals. The schedule controls admission of work; accepted jobs keep their duration limit.',xalign=0);hint.set_line_wrap(True);box.pack_start(hint,False,False,0)
        self.flags={}
        for key,title in [('enabled','Allow local runtime execution'),('idle_only','Contribute only while idle'),('pause_on_battery','Pause on battery')]:
            field=Gtk.CheckButton(label=title);field.get_accessible().set_name(title);box.pack_start(field,False,False,0);self.flags[key]=field
        self.gpu_status=Gtk.Label(label='Inspect hardware and explicitly allocate a whole NVIDIA GPU before CUDA setup. A detected device alone does not authorize work.',xalign=0);self.gpu_status.set_line_wrap(True);self.gpu_status.set_selectable(True);box.pack_start(self.gpu_status,False,False,0)
        self.gpu_allocate_button=Gtk.Button(label='Review GPU allocation…');self.gpu_allocate_button.connect('clicked',self.allocate_gpu);box.pack_start(self.gpu_allocate_button,False,False,0)
        self.apply_button=Gtk.Button.new_with_mnemonic('_Preview resource changes');self.apply_button.set_sensitive(False);self.apply_button.connect('clicked',self.preview);box.pack_start(self.apply_button,False,False,0)
        self.public_price_enabled=Gtk.CheckButton(label='Offer inference and verification at these prices')
        box.pack_start(self.public_price_enabled,False,False,0)
        self.public_prices={}
        prices=Gtk.Grid(column_spacing=18,row_spacing=8);box.pack_start(prices,False,False,0)
        for row,(key,label) in enumerate([('inference_numerator','Inference credits'),('inference_denominator','Per output tokens'),('verification_numerator','Review or adjudication credits'),('verification_denominator','Per verifications')]):
            entry=Gtk.SpinButton.new_with_range(1,1000000000,1);entry.set_numeric(True);entry.set_value(1);entry.get_accessible().set_name(label)
            prices.attach(Gtk.Label(label=label,xalign=0),0,row,1,1);prices.attach(entry,1,row,1,1);self.public_prices[key]=entry
        hint=Gtk.Label(label='Public prices are ratios. Quotes include the maximum provider, review and adjudication charges. Setting prices requires a restart; contribution and resource permissions are separate. Previously issued block-bound offers retain their prices.',xalign=0);hint.set_line_wrap(True);box.pack_start(hint,False,False,0)
        prices_button=Gtk.Button(label='Review public prices…');prices_button.connect('clicked',self.review_public_prices);box.pack_start(prices_button,False,False,0)
        self.transfer_price_enabled=Gtk.CheckButton(label='Offer verified model transfers')
        box.pack_start(self.transfer_price_enabled,False,False,0)
        self.transfer_prices={}
        transfers=Gtk.Grid(column_spacing=18,row_spacing=8);box.pack_start(transfers,False,False,0)
        for row,(key,label) in enumerate([('byte_numerator','Transfer credits'),('byte_denominator','Per verified bytes'),('verification_numerator','Transfer review or adjudication credits'),('verification_denominator','Per transfer verifications')]):
            entry=Gtk.SpinButton.new_with_range(1,1000000000,1);entry.set_numeric(True);entry.set_value(1048576 if key=='byte_denominator' else 1);entry.get_accessible().set_name(label)
            transfers.attach(Gtk.Label(label=label,xalign=0),0,row,1,1);transfers.attach(entry,1,row,1,1);self.transfer_prices[key]=entry
        transfer_hint=Gtk.Label(label='Transfer prices apply to unique verified content bytes. Retries and network overhead do not increase the charge. One MiB is 1,048,576 bytes. Funding and assigned verification are required before payment.',xalign=0);transfer_hint.set_line_wrap(True);box.pack_start(transfer_hint,False,False,0)
        self.transfer_prices_button=Gtk.Button(label='Review transfer prices…');self.transfer_prices_button.connect('clicked',lambda button:self.review_public_prices(button,transfer=True));box.pack_start(self.transfer_prices_button,False,False,0)
        self.custody_price_enabled=Gtk.CheckButton(label='Offer sampled model storage leases')
        box.pack_start(self.custody_price_enabled,False,False,0)
        self.custody_prices={}
        custody_grid=Gtk.Grid(column_spacing=18,row_spacing=8);box.pack_start(custody_grid,False,False,0)
        for row,(key,label) in enumerate([('byte_second_numerator','Storage credits'),('byte_second_denominator','Per byte-seconds'),('verification_numerator','Storage review or adjudication credits'),('verification_denominator','Per storage verifications')]):
            entry=Gtk.SpinButton.new_with_range(1,1000000000,1);entry.set_numeric(True);entry.set_value(62914560 if key=='byte_second_denominator' else 1);entry.get_accessible().set_name(label)
            custody_grid.attach(Gtk.Label(label=label,xalign=0),0,row,1,1);custody_grid.attach(entry,1,row,1,1);self.custody_prices[key]=entry
        custody_hint=Gtk.Label(label='Storage prices apply to bytes multiplied by lease seconds. One MiB for one minute is 62,914,560 byte-seconds. Assigned witnesses check three complete chunk samples over the lease. This sampling does not prove continuous possession or separate operators. A funded decision quorum is required for payment.',xalign=0);custody_hint.set_line_wrap(True);box.pack_start(custody_hint,False,False,0)
        self.custody_prices_button=Gtk.Button(label='Review storage lease prices…');self.custody_prices_button.connect('clicked',lambda button:self.review_public_prices(button,custody=True));box.pack_start(self.custody_prices_button,False,False,0)
        self.validation_consent_button=Gtk.Button(label='Review proposed-model validation permission…');self.validation_consent_button.connect('clicked',self.change_validation_consent);box.pack_start(self.validation_consent_button,False,False,0)
        self.validation_price_enabled=Gtk.CheckButton(label='Offer paid model validation');box.pack_start(self.validation_price_enabled,False,False,0)
        self.validation_prices={}
        validation_grid=Gtk.Grid(column_spacing=18,row_spacing=8);box.pack_start(validation_grid,False,False,0)
        for row,(key,label) in enumerate([('run_numerator','Validation credits'),('run_denominator','Per completed suites'),('verification_numerator','Validation review or adjudication credits'),('verification_denominator','Per validation verifications')]):
            entry=Gtk.SpinButton.new_with_range(1,1000000000,1);entry.set_numeric(True);entry.set_value(1);entry.get_accessible().set_name(label)
            validation_grid.attach(Gtk.Label(label=label,xalign=0),0,row,1,1);validation_grid.attach(entry,1,row,1,1);self.validation_prices[key]=entry
        validation_hint=Gtk.Label(label='A completed suite with a negative verdict can be paid when independent executions agree. Payment does not admit a model. Validation execution requires separate owner permission, contribution and resource allocation.',xalign=0);validation_hint.set_line_wrap(True);box.pack_start(validation_hint,False,False,0)
        self.validation_prices_button=Gtk.Button(label='Review validation prices…');self.validation_prices_button.connect('clicked',lambda button:self.review_public_prices(button,validation=True));box.pack_start(self.validation_prices_button,False,False,0)
        self.pipeline_price_enabled=Gtk.CheckButton(label='Offer paid model pipeline');box.pack_start(self.pipeline_price_enabled,False,False,0)
        self.pipeline_prices={}
        pipeline_grid=Gtk.Grid(column_spacing=18,row_spacing=8);box.pack_start(pipeline_grid,False,False,0)
        for row,(key,label) in enumerate([('stage_numerator','Pipeline credits'),('stage_denominator','Per completed stages'),('verification_numerator','Pipeline review or adjudication credits'),('verification_denominator','Per pipeline verifications')]):
            entry=Gtk.SpinButton.new_with_range(1,1000000000,1);entry.set_numeric(True);entry.set_value(1);entry.get_accessible().set_name(label)
            pipeline_grid.attach(Gtk.Label(label=label,xalign=0),0,row,1,1);pipeline_grid.attach(entry,1,row,1,1);self.pipeline_prices[key]=entry
        pipeline_hint=Gtk.Label(label='Separate opt-in for the fixed two-stage CPU adapter. Each paid stage requires independent recomputation and finalized acceptance. This does not enable SmolLM splitting. Resource allocation and contribution remain separate settings.',xalign=0);pipeline_hint.set_line_wrap(True);box.pack_start(pipeline_hint,False,False,0)
        self.pipeline_prices_button=Gtk.Button(label='Review pipeline prices…');self.pipeline_prices_button.connect('clicked',lambda button:self.review_public_prices(button,pipeline=True));box.pack_start(self.pipeline_prices_button,False,False,0)
        return scroll
    def review_public_prices(self,_,transfer=False,custody=False,validation=False,pipeline=False):
        if self.busy or not self.state:return
        pricing=None
        enabled=self.pipeline_price_enabled if pipeline else self.validation_price_enabled if validation else self.custody_price_enabled if custody else self.transfer_price_enabled if transfer else self.public_price_enabled
        fields=self.pipeline_prices if pipeline else self.validation_prices if validation else self.custody_prices if custody else self.transfer_prices if transfer else self.public_prices
        operation='public-pipeline-pricing' if pipeline else 'public-validation-pricing' if validation else 'public-custody-pricing' if custody else 'public-transfer-pricing' if transfer else 'public-pricing'
        if enabled.get_active():
            pricing={}
            for key,field in fields.items():field.update();pricing[key]=field.get_value_as_int()
        edit={'version':1,'expected_revision':self.state['saved_revision'],'pricing':pricing}
        def reviewed(plan):
            dialog=Gtk.MessageDialog(transient_for=self,modal=True,message_type=Gtk.MessageType.QUESTION,buttons=Gtk.ButtonsType.OK_CANCEL,text='Save pipeline prices?' if pipeline else 'Save validation prices?' if validation else 'Save storage lease prices?' if custody else 'Save transfer prices?' if transfer else 'Save public work prices?')
            summary='Stop issuing new public price quotes.' if pricing is None or transfer or custody or validation or pipeline else f"Inference: {pricing['inference_numerator']} credits per {pricing['inference_denominator']} output tokens.\nReview/adjudication: {pricing['verification_numerator']} credits per {pricing['verification_denominator']} verifications."
            if transfer:summary='Stop issuing new transfer price quotes.' if pricing is None else f"Delivery: {pricing['byte_numerator']} credits per {pricing['byte_denominator']} unique verified bytes.\nTransfer review/adjudication: {pricing['verification_numerator']} credits per {pricing['verification_denominator']} verifications."
            if custody:summary='Stop issuing new storage lease price quotes.' if pricing is None else f"Storage: {pricing['byte_second_numerator']} credits per {pricing['byte_second_denominator']} byte-seconds.\nStorage review/adjudication: {pricing['verification_numerator']} credits per {pricing['verification_denominator']} verifications.\nThree timed full-chunk samples and a funded quorum are required. Sampling does not prove continuous possession or independent operators."
            if validation:summary='Stop issuing new validation price quotes.' if pricing is None else f"Validation: {pricing['run_numerator']} credits per {pricing['run_denominator']} completed suites.\nValidation review/adjudication: {pricing['verification_numerator']} credits per {pricing['verification_denominator']} verifications.\nCompleted negative verdicts can be paid; payment does not admit a model."
            if pipeline:summary='Stop issuing new pipeline stage quotes.' if pricing is None else f"Pipeline: {pricing['stage_numerator']} credits per {pricing['stage_denominator']} completed stages.\nReview/adjudication: {pricing['verification_numerator']} credits per {pricing['verification_denominator']} verifications.\nEach stage requires independent CPU recomputation and funded quorum acceptance."
            dialog.format_secondary_text(summary+'\n\nActive services restart and running jobs may be interrupted. Existing signed offers retain their agreed terms. Contribution still requires your separate opt-in and available resources.')
            dialog.set_default_response(Gtk.ResponseType.CANCEL);response=dialog.run();dialog.destroy()
            if response!=Gtk.ResponseType.OK:return
            edit['accept_restart']=True
            self.task(lambda:self.client.call(operation+'-apply',{'edit':edit}),lambda _:self.refresh())
        self.task(lambda:self.client.call(operation+'-preview',{'edit':edit}),reviewed)
    def inspect_hardware(self,_):
        def done(value):
            self.hardware_state=value
            vendors=[name for key,name in [('nvidia_observed','NVIDIA'),('amd_observed','AMD')] if value[key]]
            statuses={'available':'Available','not_detected':'No device observed','tool_unavailable':'Inspection tool is not installed','query_failed':'Driver inspection failed','invalid_response':'Driver returned unusable device details','output_limit':'Driver output exceeded the inspection limit','timed_out':'Driver inspection timed out','unsupported':'Detailed inspection is not supported'}
            details=[]
            for vendor in ('nvidia','amd'):
                state=value.get(vendor+'_status')
                details.append(f"{vendor.upper()} inventory: {statuses.get(state,'Unavailable from this node version')}")
            for device in value.get('nvidia_devices',[]):
                details.append(f"GPU {device['index']}: {device['name']}\n  Device identity: {device['uuid']}\n  VRAM: {device['total_vram_bytes']/2**30:g} GiB total · {device['free_vram_bytes']/2**30:.2f} GiB free when inspected\n  Driver: {device['driver_version']}")
            self.hardware_status.set_text(f"Logical CPUs available to the inspection process: {value['logical_cpus']}\nCurrently available system RAM: {value['available_ram_bytes']/2**30:.2f} GiB\nBattery discharge observed: {'yes' if value['on_battery'] else 'no (AC or battery telemetry unavailable)'}\nGPU vendor presence: {', '.join(vendors) if vendors else 'neither NVIDIA nor AMD observed'}\n"+'\n'.join(details)+f"\nInspected at {datetime.datetime.now().astimezone().strftime('%H:%M:%S %Z')}. Free memory is an observation, not a reservation. GPU runtime compatibility and allocation isolation are not verified by this check.")
        def failed():
            self.hardware_state=None;self.hardware_status.set_text('Hardware inspection failed. No current hardware observation is available; retry after checking local node access.')
        self.task(lambda:self.client.call('hardware'),done,failed)
    def inference_page(self):
        box=Gtk.Box(orientation=Gtk.Orientation.VERTICAL,spacing=10)
        label=Gtk.Label(label='Choose a stored model or discover a community model. The daemon checks admission, availability and your spending limit. Community providers can see the data they process.',xalign=0);label.set_line_wrap(True);box.pack_start(label,False,False,0)
        def labeled(container,widget,title,name):
            label=Gtk.Label.new_with_mnemonic(title);label.set_xalign(0)
            label.set_mnemonic_widget(widget);widget.get_accessible().set_name(name)
            container.pack_start(label,False,False,0);container.pack_start(widget,False,False,0)
        self.model_choice=Gtk.ComboBoxText();labeled(box,self.model_choice,'_Model','Model')
        self.community_catalog_button=Gtk.Button(label='Choose a community model');self.community_catalog_button.connect('clicked',self.choose_public_inference);box.pack_start(self.community_catalog_button,False,False,0)
        options=Gtk.Box(spacing=12);self.mode_choice=Gtk.ComboBoxText()
        for key,title in [('local','Local'),('community','Community'),('auto','Automatic')]:self.mode_choice.append(key,title)
        self.mode_choice.set_active_id('local');labeled(options,self.mode_choice,'_Execution mode','Execution mode')
        self.budget=Gtk.SpinButton.new_with_range(0,1000000,1);labeled(options,self.budget,'Maximum _credits','Maximum credits')
        self.tokens=Gtk.SpinButton.new_with_range(1,32,1);self.tokens.set_value(16);labeled(options,self.tokens,'Output _tokens','Output tokens');box.pack_start(options,False,False,0)
        self.prompt=Gtk.TextView();self.prompt.set_wrap_mode(Gtk.WrapMode.WORD_CHAR);self.prompt.set_accepts_tab(False)
        self.prompt.get_accessible().set_name('Prompt');self.prompt.get_accessible().set_description('Enter the request. Tab moves to the next control; Enter inserts a new line.')
        prompt_label=Gtk.Label.new_with_mnemonic('_Prompt');prompt_label.set_xalign(0);prompt_label.set_mnemonic_widget(self.prompt);box.pack_start(prompt_label,False,False,0)
        prompt_scroll=Gtk.ScrolledWindow();prompt_scroll.set_min_content_height(100);prompt_scroll.add(self.prompt);box.pack_start(prompt_scroll,False,True,0)
        controls=Gtk.Box(spacing=12);self.generate_button=Gtk.Button.new_with_mnemonic('_Run model');self.generate_button.connect('clicked',self.generate);controls.pack_start(self.generate_button,False,False,0)
        self.web_ai_button=Gtk.Button.new_with_mnemonic('Open _Web AI');self.web_ai_button.connect('clicked',self.open_web_ai);controls.pack_start(self.web_ai_button,False,False,0)
        self.cancel_button=Gtk.Button.new_with_mnemonic('Cancel re_quest');self.cancel_button.set_sensitive(False);self.cancel_button.connect('clicked',lambda _:self.cancel_inference());controls.pack_start(self.cancel_button,False,False,0)
        self.inference_progress=Gtk.Spinner();self.inference_progress.set_no_show_all(True);controls.pack_start(self.inference_progress,False,False,0);box.pack_start(controls,False,False,0)
        self.inference_status=Gtk.Label(label='Ready. Connect to load the available models.',xalign=0);self.inference_status.set_line_wrap(True);self.inference_status.set_selectable(True);self.inference_status.get_accessible().set_name('Inference status');box.pack_start(self.inference_status,False,False,0)
        history=Gtk.Box(spacing=8);self.public_history=Gtk.ComboBoxText();self.public_history.get_accessible().set_name('Public request history');history.pack_start(self.public_history,True,True,0)
        for title,callback in [('Refresh public requests',self.refresh_public_requests),('View selected request',self.view_public_request)]:
            button=Gtk.Button(label=title);button.connect('clicked',callback);history.pack_start(button,False,False,0)
        box.pack_start(history,False,False,0)
        self.pipeline_controls=PipelineControls(self);box.pack_start(self.pipeline_controls,False,False,0)
        self.answer=Gtk.TextView(editable=False,cursor_visible=False);self.answer.set_wrap_mode(Gtk.WrapMode.WORD_CHAR);self.answer.set_accepts_tab(False);self.answer.get_accessible().set_name('Model response')
        scroll=Gtk.ScrolledWindow();scroll.add(self.answer);box.pack_start(scroll,True,True,0)
        return box
    def open_web_ai(self,_):
        def authorized_url():
            value=self.client.call('web-ui-url')
            if type(value) is not dict or set(value)!={'version','url'} or value['version']!=1 or type(value['url']) is not str:
                raise ValueError('Node returned an invalid Web AI launch response')
            parsed=urllib.parse.urlsplit(value['url'])
            try:address=ipaddress.ip_address(parsed.hostname or '')
            except ValueError as error:raise ValueError('Node returned a non-loopback Web AI address') from error
            if parsed.scheme!='http' or not address.is_loopback or parsed.username is not None or parsed.password is not None or parsed.path!='/' or parsed.query or not re.fullmatch(r'token=[0-9a-fA-F]{64}',parsed.fragment):
                raise ValueError('Node returned an unsafe Web AI address')
            try:
                if not 1<=parsed.port<=65535:raise ValueError
            except (TypeError,ValueError) as error:raise ValueError('Node returned an invalid Web AI port') from error
            return value['url']
        def launch(url):
            try:
                if not Gio.AppInfo.launch_default_for_uri(url,None):raise ValueError('No web browser is configured')
                self.status.set_text('Web AI opened in your default browser.')
            except (GLib.Error,ValueError) as error:self.status.set_text('Could not open Web AI: '+str(error))
        self.task(authorized_url,launch)
    def set_inference_status(self,text,running=False):
        self.inference_status.set_text(text);self.status.set_text(text)
        if running:self.inference_progress.show();self.inference_progress.start()
        else:self.inference_progress.stop();self.inference_progress.hide()
    def generate(self,_):
        if self.generating:self.set_inference_status('A model request is already running. Cancel it before starting another.',True);return
        if self.busy:self.set_inference_status('Wait for the current node refresh or settings operation to finish.');return
        root=self.model_choice.get_active_id()
        if not root:self.set_inference_status('No model is available yet. Click Connect to node and wait for the model list to load.');return
        buffer=self.prompt.get_buffer();prompt=buffer.get_text(buffer.get_start_iter(),buffer.get_end_iter(),True)
        if not prompt.strip():self.set_inference_status('Enter a prompt before running the model.');self.prompt.grab_focus();return
        request={'root':root,'prompt':prompt,'mode':self.mode_choice.get_active_id(),'max_tokens':self.tokens.get_value_as_int(),'budget':self.budget.get_value_as_int()}
        if request['mode']!='local':
            if not self.state or self.state.get('release_stage')!='private-poc':
                self.quote_public_request(request);return
            if request['mode']=='community' and request['budget']<request['max_tokens']:
                self.set_inference_status(f"Maximum credits must be at least the {request['max_tokens']}-token output limit for community execution.");self.budget.grab_focus();return
            dialog=Gtk.MessageDialog(transient_for=self,modal=True,message_type=Gtk.MessageType.QUESTION,buttons=Gtk.ButtonsType.OK_CANCEL,text='Allow this request to use community providers?')
            dialog.set_default_response(Gtk.ResponseType.CANCEL)
            dialog.format_secondary_text(f"Maximum total: {request['budget']} private provisional credits\nMode: {request['mode']}\nOutput limit: {request['max_tokens']} tokens\nModel: {root}\n\nThe daemon checks admission, available credit and the request budget. The private POC uses signed completion receipts; these do not provide trustless verification or public finality. Providers can see the data they process. Automatic mode may choose a remote provider. Cancelling starts no request.")
            response=dialog.run();dialog.destroy()
            if response!=Gtk.ResponseType.OK:self.set_inference_status('Request cancelled before submission. No credits reserved.');return
        self.start_inference(request)
    def start_inference(self,request):
        self.inference_client=Client(self.client.config,self.client.cli);client=self.inference_client;self.generating=True;self.generate_button.set_sensitive(False);self.cancel_button.set_sensitive(True);self.answer.get_buffer().set_text('')
        self.set_inference_status('Submitting the model request…',True)
        def receive(value):
            if self.closed:return False
            kind=value['event']
            if kind=='text':
                buffer=self.answer.get_buffer();buffer.insert(buffer.get_end_iter(),value['text']);self.set_inference_status('Receiving model output…',True)
            elif kind=='started':self.set_inference_status('Request submitted. Waiting for model execution…',True)
            elif kind=='progress':self.set_inference_status(f"Model is working — {value['elapsed_seconds']} seconds elapsed",True)
            elif kind=='failed':self.set_inference_status('Request failed: '+value['message'])
            elif kind=='completed':self.set_inference_status('Request completed.')
            return False
        def done():
            if not self.closed:
                self.generating=False;self.generate_button.set_sensitive(True);self.cancel_button.set_sensitive(False)
                self.inference_progress.stop();self.inference_progress.hide()
            return False
        def work():
            try:
                for event in client.stream(request):GLib.idle_add(receive,event)
            except Exception as error:GLib.idle_add(receive,{'event':'failed','message':str(error)})
            finally:GLib.idle_add(done)
        threading.Thread(target=work,daemon=True).start()
    def quote_public_request(self,request):
        query={key:request[key] for key in ('root','prompt','max_tokens','budget','mode')}
        self.set_inference_status('Requesting signed prices from the provider and verification committee…',True)
        def confirm(plan):
            if plan.get('execution_mode')=='local':
                self.start_inference(dict(request,mode='local',budget=0));return
            self.set_inference_status('Review the quoted public request.')
            lines='\n'.join(f"Role {line['role']}: {line['payee']} — up to {line['maximum_charge']} credits" for line in plan['lines'])
            dialog=Gtk.MessageDialog(transient_for=self,modal=True,message_type=Gtk.MessageType.QUESTION,buttons=Gtk.ButtonsType.OK_CANCEL,text='Fund this public request?')
            dialog.set_default_response(Gtk.ResponseType.CANCEL)
            dialog.format_secondary_text(f"Maximum debit: {plan['maximum_debit']} public credits\nReserved at these prices: {plan['reserved']}\nProvider: {plan['provider']}\nModel: {request['root']}\nOutput limit: {request['max_tokens']} tokens\n\n{lines}\n\nThe prompt is disclosed to the provider and funded verification participants. Output is shown after a matching accepted decision is finalized. This candidate uses community-governed reference verification. Cancellation requests an ordered stop; already-started work can be charged and refunds wait for settlement. An already-signed funding authorization may still reserve the reviewed amount. Quotes expire; stale approvals fail without changing the terms.")
            response=dialog.run();dialog.destroy()
            if response!=Gtk.ResponseType.OK:self.set_inference_status('Request cancelled before approval. No credits reserved.');return
            approval={'plan_hex':plan['plan_hex'],'intent':plan['intent'],'maximum_debit':plan['maximum_debit'],'prompt':request['prompt'],'accept':True}
            self.task(lambda:self.client.call('public-quote-submit',approval),lambda value:self.follow_public_request(value['intent']))
        self.task(lambda:self.client.call('public-quote',query),confirm,lambda:self.set_inference_status('Public quote unavailable. Check the node status and retry.'))
    def refresh_public_requests(self,_=None):
        def display(value):
            selected=self.public_history.get_active_id();self.public_history.remove_all()
            for row in value['requests']:self.public_history.append(row['intent'],row['intent'][:16]+' — '+row['status'])
            if not selected or not self.public_history.set_active_id(selected):self.public_history.set_active(0)
        self.task(lambda:self.client.call('public-requests'),display)
    def view_public_request(self,_=None):
        if self.generating:self.set_inference_status('Finish or cancel the displayed request before opening another.',True);return
        intent=self.public_history.get_active_id()
        if intent:self.follow_public_request(intent)
    def follow_public_request(self,intent):
        self.public_intent=intent;self.generating=True;self.generate_button.set_sensitive(False);self.cancel_button.set_sensitive(True)
        self.answer.get_buffer().set_text('');self.set_inference_status('Waiting for verified public request progress…',True)
        client=Client(self.client.config,self.client.cli);self.inference_client=client
        def display(value):
            if self.closed or self.public_intent!=intent:return False
            terminal='accepted' in value
            status=value['status'].replace('_',' ').lower()
            if terminal:
                # Backend supplies text only after exact transcript/decision matching.
                self.answer.get_buffer().set_text(value.get('text',''))
                self.public_intent=None;self.generating=False;self.generate_button.set_sensitive(True);self.cancel_button.set_sensitive(False)
                self.set_inference_status(f"{status.capitalize()}. Charged: {value['charged']}; refunded: {value['refunded']}. Saved outcome.")
            else:
                detail=status.capitalize()+'. Intent: '+intent
                if value['status']=='CANCELLED_AWAITING_SETTLEMENT' and value.get('settlement_deadline_height'):
                    detail+=' Credits remain reserved pending settlement. Final deadline: block '+str(value['settlement_deadline_height'])
                    if value.get('current_finalized_height'):detail+='; current verified block: '+str(value['current_finalized_height'])
                self.set_inference_status(detail,True)
            return False
        def work():
            try:
                while not self.closed and self.public_intent==intent:
                    try:
                        value=client.call('public-request-status',{'intent':intent});GLib.idle_add(display,value)
                        if 'accepted' in value:break
                    except Exception:
                        GLib.idle_add(display,{'status':'NETWORK_STATUS_UNAVAILABLE_RETRYING'})
                    if client.cancelled.wait(3):break
            finally:client.close()
        threading.Thread(target=work,daemon=True).start()
    def change_sharing(self,*_):
        if not self.state or self.busy:return
        enabled=not self.state.get('saved_sharing',self.state['sharing'])
        edit={'version':1,'expected_revision':self.state['saved_revision'],'enabled':enabled}
        def confirm(plan):
            if not plan['restart_required']:return
            dialog=Gtk.MessageDialog(transient_for=self,modal=True,message_type=Gtk.MessageType.WARNING,buttons=Gtk.ButtonsType.OK_CANCEL,text='Enable compute contribution?' if enabled else 'Disable compute contribution?')
            dialog.format_secondary_text(('Allow configured network peers to request the admitted workloads under your resource limits. This does not create credits or grant validator authority. Public work must be funded and verified; processing peers can see submitted data.\n\n' if enabled else 'Stop accepting new compute jobs from peers.\n\n')+'Saving restarts active services and can interrupt running jobs. Network: '+plan['mode'])
            response=dialog.run();dialog.destroy()
            if response!=Gtk.ResponseType.OK:
                self.status.set_text('Contribution change cancelled. Configuration was not changed.');return
            edit['accept_restart']=True
            self.task(lambda:self.client.call('sharing-apply',{'edit':edit}),lambda _:self.refresh())
        self.task(lambda:self.client.call('sharing-preview',{'edit':edit}),confirm)
    def cancel_inference(self):
        if self.public_intent:
            intent=self.public_intent
            self.task(lambda:self.client.call('public-cancel',{'intent':intent,'accept':True}),lambda _:self.set_inference_status('Cancellation recorded. Waiting for the finalized charge or refund.',True))
            return
        if self.inference_client:threading.Thread(target=self.inference_client.close,daemon=True).start()
        self.set_inference_status('Cancelling request…',True)
    def task(self, work, done, failed=None):
        if self.busy:return
        self.busy=True;self.status.set_text('Working…');self.connect_button.set_sensitive(False);self.apply_button.set_sensitive(False);self.pause_button.set_sensitive(False)
        self.tray.set_locked(True);self.hardware_button.set_sensitive(False);self.sharing_button.set_sensitive(False);self.join_button.set_sensitive(False);self.recovery_button.set_sensitive(False);self.recovery_status_button.set_sensitive(False);self.gpu_allocate_button.set_sensitive(False)
        for page in self.operation_pages.values():page.set_locked(True)
        self.storage_controls()
        def run():
            try:value=work();error=None
            except Exception as exc:value=None;error=str(exc)
            GLib.idle_add(finish,value,error)
        def finish(value,error):
            if self.closed:return False
            self.busy=False;self.connect_button.set_sensitive(True);self.apply_button.set_sensitive(self.resources_fresh);self.pause_button.set_sensitive(self.state is not None)
            if error:
                self.status.set_text(error)
                if failed:failed()
            else:self.status.set_text('Up to date');done(value)
            # Rendering the first successful snapshot establishes self.state.
            # A callback can also start a follow-up task; keep its controls locked.
            if not self.closed and not self.busy:
                self.apply_button.set_sensitive(self.resources_fresh)
                self.hardware_button.set_sensitive(True)
                self.pause_button.set_sensitive(self.state is not None)
                self.sharing_button.set_sensitive(self.state is not None and self.state.get('network') is not None)
                self.join_button.set_sensitive(self.state is not None and self.state.get('network_join_available',False))
                self.recovery_button.set_sensitive(self.state is not None and self.state.get('release_stage')!='private-poc');self.recovery_status_button.set_sensitive(self.recovery_button.get_sensitive())
                self.gpu_allocate_button.set_sensitive(self.state is not None)
                for page in self.operation_pages.values():page.set_locked(False)
                self.tray.set_locked(False)
                self.storage_controls()
            return False
        threading.Thread(target=run,daemon=True).start()
    def refresh(self,message=None):
        def work():
            value=self.client.call('snapshot');value['credit_report']=self.client.call('credits');return value
        def failed():
            self.tray.stale();self.resources_fresh=False
            self.credit_status.set_text('Refresh failed. Any displayed credit history is from an earlier snapshot; reconnect to update it.')
            for page in self.operation_pages.values():page.stale()
        def rendered(value):
            self.render(value)
            if message:self.status.set_text(message)
        self.task(work,rendered,failed)
    def render(self,value):
        if value['release_stage']=='private-poc':
            self.notice.set_text('Private node manager candidate. No production public network is configured.')
        else:
            account=value.get('public_account') or {};profile=account.get('profile_fingerprint','unavailable')
            self.notice.set_text(f"Public-network candidate ({value['release_stage']}). Profile: {profile}. This is not accepted production; unavailable, stale or conflicting finality disables funding.")
        profile=(value.get('public_account') or {}).get('profile_fingerprint')
        if value['release_stage']=='private-poc' or profile!=self.remote_model_profile:self.remote_model_roots.clear()
        choices=list(dict.fromkeys(list(value['models'])+sorted(self.remote_model_roots)))
        selected=self.model_choice.get_active_id();self.model_choice.remove_all()
        for root in choices:self.model_choice.append(root,root)
        if selected in choices:self.model_choice.set_active_id(selected)
        elif self.preferred_model in choices:self.model_choice.set_active_id(self.preferred_model)
        elif choices:self.model_choice.set_active(0)
        if value['models'] and not self.generating:self.inference_status.set_text('Ready. Choose execution settings, enter a prompt, and run the model.')
        selected=self.stored_model_choice.get_active_id();self.stored_model_choice.remove_all()
        for root in value['models']:self.stored_model_choice.append(root,root)
        if selected in value['models']:self.stored_model_choice.set_active_id(selected)
        elif value['models']:self.stored_model_choice.set_active(0)
        else:self.model_details.get_buffer().set_text('No models are stored on this node. Public catalog downloads are not available yet.')
        self.state=value;self.connect_button.set_label('Refresh');self.pause_button.set_label('Resume' if value['paused'] else 'Pause')
        self.join_button.set_sensitive(not self.busy and value.get('network_join_available',False))
        self.recovery_button.set_sensitive(not self.busy and value.get('release_stage')!='private-poc');self.recovery_status_button.set_sensitive(self.recovery_button.get_sensitive())
        self.tray.update(value)
        peers=(value.get('network') or {}).get('peers',[])
        self.sharing_button.set_label('Disable contribution…' if value.get('saved_sharing',value['sharing']) else 'Enable contribution…');self.sharing_button.set_sensitive(not self.busy and value.get('network') is not None)
        self.summary.set_text(f"Node: {value['node_id']}\n\nState: {'Paused' if value['paused'] else 'Running'}\nCommunity compute: {'enabled' if value['sharing'] else 'disabled'}\nConnected peers: {sum(p['connected'] for p in peers)}\nModel storage: {value['storage_used']/2**30:.2f} GiB / {value['storage_quota']/2**30:.2f} GiB\nRecent models: {len(value['models'])}\n\nCredit balances and signed history are shown in Credits.\n\n"+('Settings saved; daemon restart is pending.' if value['restart_pending'] else 'Saved settings match the running daemon.'))
        self.render_credits(value['credit_report'])
        for page in self.operation_pages.values():page.render(value)
        pricing=value.get('saved_public_pricing')
        self.public_price_enabled.set_active(pricing is not None)
        for key,field in self.public_prices.items():field.set_value(pricing[key] if pricing else 1)
        transfer_pricing=value.get('saved_public_transfer_pricing')
        self.transfer_price_enabled.set_active(transfer_pricing is not None)
        for key,field in self.transfer_prices.items():field.set_value(transfer_pricing[key] if transfer_pricing else 1048576 if key=='byte_denominator' else 1)
        custody_pricing=value.get('saved_public_custody_pricing')
        self.custody_price_enabled.set_active(custody_pricing is not None)
        for key,field in self.custody_prices.items():field.set_value(custody_pricing[key] if custody_pricing else 62914560 if key=='byte_second_denominator' else 1)
        validation_pricing=value.get('saved_public_validation_pricing')
        self.validation_price_enabled.set_active(validation_pricing is not None)
        for key,field in self.validation_prices.items():field.set_value(validation_pricing[key] if validation_pricing else 1)
        pipeline_pricing=value.get('saved_public_pipeline_pricing')
        self.pipeline_price_enabled.set_active(pipeline_pricing is not None)
        for key,field in self.pipeline_prices.items():field.set_value(pipeline_pricing[key] if pipeline_pricing else 1)
        self.validation_consent_button.set_label('Stop proposed-model validation…' if value.get('saved_validation_consent',False) else 'Allow proposed-model validation…')
        cache=value.get('saved_cache_repair') or {}
        self.storage_sharing_button.set_label('Disable storage sharing…' if value.get('saved_storage_serving',False) else 'Enable storage sharing…')
        self.cache_cycle_bytes.set_value(max(65540,cache.get('max_cycle_bytes',1048576)))
        self.cache_interval.set_value(cache.get('interval_seconds',15))
        self.storage_controls()
        repair_details="\n".join(f"{h.get('root','')}: {'verified local copy' if h.get('verified_local_copy') else 'incomplete local copy'} · {h.get('error') or 'waiting for the next bounded check'}" for h in value.get('cache_repair',{}).values() if h.get('scope'))
        self.cache_status.set_text(f"Storage serving: {'enabled' if value.get('saved_storage_serving',False) else 'disabled'}. Automatic public cache repair: {'enabled' if cache.get('enabled',False) and value.get('public_account') is not None else 'disabled'}. Selected local copies: {len(cache.get('roots',[]))}. No automatic credit spending or earnings."+("\n"+repair_details if repair_details else ""))
        policy=value['saved_resources'];self.resources_fresh=True
        for key,(field,scale) in self.fields.items():
            saved=(value['saved_storage_quota'] if key=='storage_quota' else policy[key])/scale
            # Imported valid settings may exceed the convenient initial range.
            # Never silently clamp or round them when editing another field.
            adjustment=field.get_adjustment()
            adjustment.set_lower(min(adjustment.get_lower(),saved));adjustment.set_upper(max(adjustment.get_upper(),saved))
            field.set_value(saved);self.resource_baseline[key]=field.get_text()
        for key,field in self.flags.items():field.set_active(policy[key])
        self.schedule.set_text(', '.join(policy['schedule_utc']))
        configured=', '.join(policy['gpu_devices']) if policy['gpu_devices'] else 'none'
        identities=policy.get('gpu_uuids',{})
        self.gpu_status.set_text(f"Selected GPU devices: {configured}. Whole-device VRAM allowance: {policy['gpu_vram_bytes']/2**30:g} GiB. Verified identities: {', '.join(identities.values()) or 'none; legacy selections must be reviewed'}. CPU/storage edits preserve this allocation. CUDA needs its separate runtime and starter-model variant. Other host applications remain outside DAInet's allocation.")
    def preview(self,_):
        if not self.state or not self.resources_fresh:return
        intervals=[item.strip() for item in self.schedule.get_text().split(',')]
        def minute(value):return int(value[:2])*60+int(value[3:])
        if not 1<=len(intervals)<=16 or any(not re.fullmatch(r'(?:[01][0-9]|2[0-3]):[0-5][0-9]-(?:(?:[01][0-9]|2[0-3]):[0-5][0-9]|24:00)',item) or minute(item[:5])>=minute(item[6:]) for item in intervals):
            self.status.set_text('Enter 1–16 UTC intervals in HH:MM-HH:MM format, with each start before its end. Split overnight intervals at midnight.');self.schedule.grab_focus();return
        policy=copy.deepcopy(self.state['saved_resources']);quota=self.state['saved_storage_quota']
        policy['schedule_utc']=intervals
        for key,(field,scale) in self.fields.items():
            if field.get_text()==self.resource_baseline[key]:continue
            field.update()
            value=round(field.get_value()*scale)
            if key=='storage_quota':quota=value
            else:policy[key]=value
        for key,field in self.flags.items():policy[key]=field.get_active()
        edit={'version':1,'expected_revision':self.state['saved_revision'],'resources':policy,'storage_quota':quota}
        def failed():
            self.resources_fresh=False
            self.status.set_text(self.status.get_text()+'. Refresh the node before reviewing another resource change.')
        def confirm(plan):
            if not plan['restart_required']:self.status.set_text('No changes to save');return
            dialog=Gtk.MessageDialog(transient_for=self,modal=True,message_type=Gtk.MessageType.QUESTION,buttons=Gtk.ButtonsType.OK_CANCEL,text='Save limits and restart active services?')
            changes=[]
            for key,(_,scale) in self.fields.items():
                old=self.state['saved_storage_quota'] if key=='storage_quota' else self.state['saved_resources'][key]
                new=plan['storage_quota'] if key=='storage_quota' else plan['resources'][key]
                if old!=new:changes.append(f'{self.field_labels[key]}: {old/scale:g} → {new/scale:g}')
            for key,field in self.flags.items():
                if self.state['saved_resources'][key]!=plan['resources'][key]:changes.append(f'{field.get_label()}: {"On" if plan["resources"][key] else "Off"}')
            if self.state['saved_resources']['schedule_utc']!=plan['resources']['schedule_utc']:
                changes.append('Allowed hours (UTC): '+', '.join(self.state['saved_resources']['schedule_utc'])+' → '+', '.join(plan['resources']['schedule_utc']))
            dialog.format_secondary_text('Running jobs may be interrupted.\n\n'+'\n'.join(changes))
            response=dialog.run();dialog.destroy()
            if response==Gtk.ResponseType.OK:
                edit['accept_restart']=True
                self.task(lambda:self.client.call('resource-apply',{'edit':edit}),lambda _:self.refresh(),failed)
        self.task(lambda:self.client.call('resource-preview',{'edit':edit}),confirm,failed)
    def close(self,*_):
        self.tray.close()
        self.closed=True;threading.Thread(target=self.client.close,daemon=True).start()
        if self.catalog_process and self.catalog_process.poll() is None:self.catalog_process.terminate()
        if self.setup_timer is not None:GLib.source_remove(self.setup_timer);self.setup_timer=None
        if self.inference_client:threading.Thread(target=self.inference_client.close,daemon=True).start()

class App(Gtk.Application):
    def __init__(self,client,preferred_model=None):super().__init__(application_id='org.dainet.NodeManager');self.client=client;self.preferred_model=preferred_model
    def do_activate(self):
        if not self.get_windows():Window(self,self.client,preferred_model=self.preferred_model)
        else:self.get_windows()[0].present()

def main():
    parser=argparse.ArgumentParser();parser.add_argument('--config',help='Development user-node config; omit for installed system node');parser.add_argument('--cli',default='/usr/bin/dainet');parser.add_argument('--preferred-model',help='Select this stored model when the node first connects');args=parser.parse_args()
    if os.geteuid()==0:parser.error('Run the app as your normal user; system management uses an authorization dialog')
    if args.config is None and args.cli!='/usr/bin/dainet':parser.error('--cli override requires --config')
    if args.preferred_model is not None and not re.fullmatch(r'blake3:[0-9a-f]{64}',args.preferred_model):parser.error('--preferred-model must be a BLAKE3 model root')
    App(Client(args.config,args.cli),args.preferred_model).run([])
if __name__=='__main__':main()
