#!/usr/bin/python3
"""Native Linux node manager candidate. No public deployment is implied by this UI."""
import argparse
import copy
import datetime
import json
import os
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

class Window(Gtk.ApplicationWindow):
    def __init__(self, application, client, preferences=None, preferred_model=None):
        super().__init__(application=application,title='DAInet — Node manager')
        self.client=client;self.state=None;self.busy=False;self.closed=False;self.fields={};self.field_labels={};self.inference_client=None;self.generating=False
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
        return box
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
        self.credit_values['sponsored'].set_text('Not configured')
        report=value['report']
        if report is None:
            for key,label in self.credit_values.items():
                if key not in ('public','sponsored'):label.set_text('Not configured')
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
            with open(path,'rb') as source:data=source.read(16385)
            if not data or len(data)>16384:raise ValueError('Funding request must contain 1–16384 bytes.')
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
            self.task(lambda:self.client.call('public-funding-submit',arguments),lambda result:self.refresh('Funding submitted for '+result['intent']+'. Inclusion is not finality.'))
        self.task(lambda:self.client.call('public-funding-preview',{'funding_hex':encoded}),reviewed)
    def setup_page(self):
        box=Gtk.Box(orientation=Gtk.Orientation.VERTICAL,spacing=12)
        label=Gtk.Label(label='Prepare this computer for local AI execution',xalign=0);box.pack_start(label,False,False,0)
        description=Gtk.Label(label='Install the pinned CPU reference runtime in its isolated environment. Review the plan before administrator authorization starts setup. Download and activate the local starter model from Models after enabling local CPU execution in Resources. Network joining is a separate step.',xalign=0);description.set_line_wrap(True);box.pack_start(description,False,False,0)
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
    def runtime_notices(self,_):
        path=Path('/usr/share/doc/dainet/CPU_RUNTIME_NOTICES.txt') if self.client.config is None else Path(__file__).resolve().parent.parent/'runtime/python/CPU_NOTICES.txt'
        try:
            with path.open('rb') as source:data=source.read(1024*1024+1)
            if len(data)>1024*1024:raise ValueError('Notices exceed display limit')
            text=data.decode('utf-8')
        except (OSError,ValueError):self.status.set_text('Dependency notices could not be loaded.');return
        dialog=Gtk.Dialog(title='CPU runtime dependency notices',transient_for=self,modal=True);dialog.add_button('Close',Gtk.ResponseType.CLOSE);dialog.set_default_size(800,600)
        view=Gtk.TextView(editable=False,cursor_visible=False);view.set_wrap_mode(Gtk.WrapMode.WORD_CHAR);view.get_buffer().set_text(text)
        scroll=Gtk.ScrolledWindow();scroll.add(view);dialog.get_content_area().pack_start(scroll,True,True,0);dialog.show_all();dialog.run();dialog.destroy()
    def check_setup(self):
        def failed():
            if self.setup_timer is not None:GLib.source_remove(self.setup_timer);self.setup_timer=None
            self.setup_state=None;self.setup_install_button.set_sensitive(False)
            self.setup_details.get_buffer().set_text('Runtime status could not be refreshed. Setup may still be running. Use Check runtime setup to reconnect; the app will not repeatedly request authorization.')
        self.task(lambda:self.client.call('runtime-plan'),self.render_setup,failed)
    def render_setup(self,value):
        self.setup_state=value
        phases={'preparing':'Preparing installation','distribution_dependencies':'Installing Linux dependencies','creating_environment':'Creating isolated Python environment','installing_dependencies':'Downloading and installing pinned dependencies','verifying_runtime':'Checking actual runtime imports','activating_runtime':'Activating runtime service','completed':'Setup completed'}
        phase=phases.get((value.get('progress') or {}).get('phase'),'No setup progress recorded')
        if value['setup_active']:state='Setup is running. It continues if you close this app.'
        elif value['setup_result'] not in ('success','unknown',''):state='Setup failed or was interrupted. Review the service result and retry.'
        elif value['installed'] and value['broker_active']:state='Pinned CPU runtime is installed and the broker is active.'
        elif value['installed']:state='Pinned CPU runtime is installed; the broker is stopped.'
        else:state='The selected CPU runtime is not installed.'
        text=f"{state}\n\n{phase}\nService result: {value['setup_result']}\nRequired free disk: {value['required_free_bytes']/2**30:.0f} GiB\nAvailable disk: {value['free_bytes']/2**30:.1f} GiB\n{value['download_size_note']}\n\n"+('A GPU runtime is configured. CPU setup cannot replace it from this screen.\n\n' if value['gpu_configured'] else '')+'Pinned dependencies:\n'+'\n'.join(value['dependencies'])+'\n\nInstalling the runtime does not enable sharing or admit a model. The installed adapters support the GPT-2 protocol fixture and the pinned SmolLM2 CPU starter model.'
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
        dialog=Gtk.MessageDialog(transient_for=self,modal=True,message_type=Gtk.MessageType.QUESTION,buttons=Gtk.ButtonsType.OK_CANCEL,text='Install and activate the CPU runtime?')
        dialog.format_secondary_text('Setup downloads pinned dependencies, requires at least 3 GiB of free disk, and can restart the runtime broker and interrupt active jobs. Exact download size is not yet cataloged.\n\nInstallation continues as a Linux service if you close this app. It does not change GPU drivers, enable sharing or modify system Python packages.')
        response=dialog.run();dialog.destroy()
        if response!=Gtk.ResponseType.OK:return
        self.task(lambda:self.client.call('runtime-install',{'expected_lock_sha256':plan['lock_sha256'],'accept_install':True}),lambda _:self.check_setup())
    def models_page(self):
        box=Gtk.Box(orientation=Gtk.Orientation.VERTICAL,spacing=12)
        label=Gtk.Label(label='Inspect signed model metadata, verify local chunks and choose what to keep. Pinning protects downloaded chunks from cache cleanup; it does not admit a model for execution.',xalign=0);label.set_line_wrap(True);box.pack_start(label,False,False,0)
        trained=Gtk.Label(label='Local starter model: SmolLM2 135M Instruct · Apache-2.0\n259 MiB verified download · 2 GiB CPU RAM allowance · 512-token context · short answers\nInstall the CPU runtime in Setup and enable local execution in Resources first.',xalign=0);trained.set_line_wrap(True);box.pack_start(trained,False,False,0)
        catalog_controls=Gtk.Box(spacing=10)
        self.catalog_download_button=Gtk.Button(label='Download / verify starter model');self.catalog_download_button.connect('clicked',self.download_catalog);catalog_controls.pack_start(self.catalog_download_button,False,False,0)
        self.catalog_install_button=Gtk.Button(label='Use starter model locally');self.catalog_install_button.connect('clicked',self.install_catalog);catalog_controls.pack_start(self.catalog_install_button,False,False,0)
        cancel_download=Gtk.Button(label='Cancel download');cancel_download.connect('clicked',lambda _:self.catalog_process.terminate() if self.catalog_process and self.catalog_process.poll() is None else None);catalog_controls.pack_start(cancel_download,False,False,0)
        if self.client.config is not None:
            self.catalog_download_button.set_sensitive(False);self.catalog_install_button.set_sensitive(False)
        box.pack_start(catalog_controls,False,False,0)
        self.catalog_progress=Gtk.Label(label='Pinned publisher revision: 12fd25f77366fa6b3b4b768ec3050bf629380bac. This local model does not confer public network admission.',xalign=0);self.catalog_progress.set_line_wrap(True);box.pack_start(self.catalog_progress,False,False,0)
        self.stored_model_choice=Gtk.ComboBoxText();box.pack_start(self.stored_model_choice,False,False,0)
        controls=Gtk.Box(spacing=10)
        for action,title in [('inspect','Inspect model'),('health','Verify local chunks'),('pin','Keep on this node'),('unpin','Allow cache cleanup')]:
            button=Gtk.Button(label=title);button.connect('clicked',lambda _,action=action:self.model_operation(action));controls.pack_start(button,False,False,0)
        box.pack_start(controls,False,False,0)
        self.model_details=Gtk.TextView(editable=False,cursor_visible=False);self.model_details.set_wrap_mode(Gtk.WrapMode.WORD_CHAR)
        self.model_details.get_buffer().set_text('Connect to see models stored on this node. Public catalog downloads are not available yet.')
        scroll=Gtk.ScrolledWindow();scroll.add(self.model_details);box.pack_start(scroll,True,True,0)
        return box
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
    def install_catalog(self,*_):
        if self.busy or self.client.config is not None:return
        if not self.state or not self.state.get('local_onboarding_available'):
            self.status.set_text('Connect to a local-only node first. A community registry requires independent model admission.');return
        dialog=Gtk.MessageDialog(transient_for=self,modal=True,message_type=Gtk.MessageType.QUESTION,buttons=Gtk.ButtonsType.OK_CANCEL,text='Enable the starter model for local inference?')
        dialog.format_secondary_text('Import the verified downloaded files into this node, allow local inference and restart active DAInet services. Running jobs may be interrupted. The model requires local CPU execution enabled with at least 2 GiB RAM; your resource limits stay in effect.\n\nSharing must be disabled. This action grants no network admission or credits. A loopback-only API is configured if none exists.')
        response=dialog.run();dialog.destroy()
        if response!=Gtk.ResponseType.OK:return
        revision=self.state['saved_revision']
        def done(value):
            self.catalog_progress.set_text('Model imported and locally authorized. '+('Service activation is pending; inspect node status.' if value['restart_pending'] else 'Open Use AI to run it.'))
            self.refresh()
        self.task(lambda:self.client.call('catalog-install',{'expected_revision':revision,'accept_install':True}),done)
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
        label=Gtk.Label(label='When you close the app',xalign=0);box.pack_start(label,False,False,0)
        self.close_choice=Gtk.ComboBoxText()
        for key,title in [('ask','Ask every time'),('background','Keep the node running in the background'),('pause','Pause the node before closing')]:self.close_choice.append(key,title)
        self.close_choice.set_active_id(self.preferences.close_action);box.pack_start(self.close_choice,False,False,0)
        self.save_preferences=Gtk.Button(label='Save app preference');self.save_preferences.connect('clicked',self.save_close_preference);box.pack_start(self.save_preferences,False,False,0)
        details=Gtk.Label(label='This preference applies to this node and your Linux user. It does not enable sharing or start the node.\n\nPausing lasts until the node is resumed or its service restarts. Closing the window cancels requests started here. Tray pause/resume opens the manager before any administrator authorization.\n\nNetwork onboarding and verified updates are still under development.',xalign=0,yalign=0);details.set_line_wrap(True);box.pack_start(details,False,False,0)
        self.tray_status=Gtk.Label(label='Checking desktop tray support…',xalign=0);self.tray_status.set_line_wrap(True);box.pack_start(self.tray_status,False,False,0)
        return box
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
        self.gpu_status=Gtk.Label(label='GPU allocation unavailable in this candidate. Hardware detection does not establish model compatibility or an enforceable per-device VRAM allowance. The installed starter model supports CPU execution only.',xalign=0);self.gpu_status.set_line_wrap(True);self.gpu_status.set_selectable(True);box.pack_start(self.gpu_status,False,False,0)
        self.apply_button=Gtk.Button.new_with_mnemonic('_Preview resource changes');self.apply_button.set_sensitive(False);self.apply_button.connect('clicked',self.preview);box.pack_start(self.apply_button,False,False,0)
        return scroll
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
        label=Gtk.Label(label='Choose a stored model. The daemon checks admission, availability and your spending limit. Community providers can see the data they process.',xalign=0);label.set_line_wrap(True);box.pack_start(label,False,False,0)
        def labeled(container,widget,title,name):
            label=Gtk.Label.new_with_mnemonic(title);label.set_xalign(0)
            label.set_mnemonic_widget(widget);widget.get_accessible().set_name(name)
            container.pack_start(label,False,False,0);container.pack_start(widget,False,False,0)
        self.model_choice=Gtk.ComboBoxText();labeled(box,self.model_choice,'_Model','Model')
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
            if request['mode']=='community' and request['budget']<request['max_tokens']:
                self.set_inference_status(f"Maximum credits must be at least the {request['max_tokens']}-token output limit for community execution.");self.budget.grab_focus();return
            dialog=Gtk.MessageDialog(transient_for=self,modal=True,message_type=Gtk.MessageType.QUESTION,buttons=Gtk.ButtonsType.OK_CANCEL,text='Allow this request to use community providers?')
            dialog.set_default_response(Gtk.ResponseType.CANCEL)
            dialog.format_secondary_text(f"Maximum total: {request['budget']} private provisional credits\nMode: {request['mode']}\nOutput limit: {request['max_tokens']} tokens\nModel: {root}\n\nThe daemon checks admission, available credit and the request budget. The private POC uses signed completion receipts; these do not provide trustless verification or public finality. Providers can see the data they process. Automatic mode may choose a remote provider. Cancelling starts no request.")
            response=dialog.run();dialog.destroy()
            if response!=Gtk.ResponseType.OK:self.set_inference_status('Request cancelled before submission. No credits reserved.');return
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
    def cancel_inference(self):
        if self.inference_client:threading.Thread(target=self.inference_client.close,daemon=True).start()
        self.set_inference_status('Cancelling request…',True)
    def task(self, work, done, failed=None):
        if self.busy:return
        self.busy=True;self.status.set_text('Working…');self.connect_button.set_sensitive(False);self.apply_button.set_sensitive(False);self.pause_button.set_sensitive(False)
        self.tray.set_locked(True);self.hardware_button.set_sensitive(False)
        for page in self.operation_pages.values():page.set_locked(True)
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
                for page in self.operation_pages.values():page.set_locked(False)
                self.tray.set_locked(False)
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
        selected=self.model_choice.get_active_id();self.model_choice.remove_all()
        for root in value['models']:self.model_choice.append(root,root)
        if selected in value['models']:self.model_choice.set_active_id(selected)
        elif self.preferred_model in value['models']:self.model_choice.set_active_id(self.preferred_model)
        elif value['models']:self.model_choice.set_active(0)
        if value['models'] and not self.generating:self.inference_status.set_text('Ready. Choose execution settings, enter a prompt, and run the model.')
        selected=self.stored_model_choice.get_active_id();self.stored_model_choice.remove_all()
        for root in value['models']:self.stored_model_choice.append(root,root)
        if selected in value['models']:self.stored_model_choice.set_active_id(selected)
        elif value['models']:self.stored_model_choice.set_active(0)
        else:self.model_details.get_buffer().set_text('No models are stored on this node. Public catalog downloads are not available yet.')
        self.state=value;self.connect_button.set_label('Refresh');self.pause_button.set_label('Resume' if value['paused'] else 'Pause')
        self.tray.update(value)
        peers=(value.get('network') or {}).get('peers',[])
        self.summary.set_text(f"Node: {value['node_id']}\n\nState: {'Paused' if value['paused'] else 'Running'}\nCommunity compute: {'enabled' if value['sharing'] else 'disabled'}\nConnected peers: {sum(p['connected'] for p in peers)}\nModel storage: {value['storage_used']/2**30:.2f} GiB / {value['storage_quota']/2**30:.2f} GiB\nRecent models: {len(value['models'])}\n\nCredit balances and signed history are shown in Credits.\n\n"+('Settings saved; daemon restart is pending.' if value['restart_pending'] else 'Saved settings match the running daemon.'))
        self.render_credits(value['credit_report'])
        for page in self.operation_pages.values():page.render(value)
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
        self.gpu_status.set_text(f'GPU allocation unavailable in this candidate. Saved device selections: {configured}. Saved VRAM allowance: {policy["gpu_vram_bytes"]/2**30:g} GiB. These saved GPU settings are preserved when editing CPU or storage limits. The app cannot verify device access or enforce a per-device VRAM allowance; the starter model supports CPU execution only.')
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
