"""GTK3 desktop indicator compatibility adapter; no node credentials or polling."""
import hashlib
import importlib
import time
import gi
gi.require_version('Gtk', '3.0')
from gi.repository import Gtk, GLib


class Tray:
    def __init__(self, window):
        self.window = window
        self.indicator = None
        self.backend = None
        self.connected = False
        self.closed = False
        self.observed = None
        self.paused = None
        self.sharing = None
        self.locked = False
        self.timer = None
        self.connection_handler = None
        self.menu = Gtk.Menu()
        self.summary = Gtk.MenuItem(label='DAInet — connect to inspect node state')
        self.summary.set_sensitive(False)
        self.menu.append(self.summary)
        self.open_item = Gtk.MenuItem(label='Open node manager')
        self.open_item.connect('activate', lambda _: self.show())
        self.menu.append(self.open_item)
        self.pause_item = Gtk.MenuItem(label='Pause node')
        self.pause_item.set_sensitive(False)
        self.pause_item.connect('activate', self.change_pause)
        self.menu.append(self.pause_item)
        self.menu.append(Gtk.SeparatorMenuItem())
        self.quit_item = Gtk.MenuItem(label='Quit node manager…')
        self.quit_item.connect('activate', self.quit)
        self.menu.append(self.quit_item)
        self.menu.show_all()
        # Supported distro GTK3 libraries, loaded optionally. A missing indicator
        # must never prevent starting the management window.
        for name in ('AyatanaAppIndicator3', 'AppIndicator3'):
            try:
                gi.require_version(name, '0.1')
                backend = importlib.import_module('gi.repository.' + name)
                identifier = hashlib.sha256(str(window.client.config or 'system').encode()).hexdigest()[:16]
                indicator = backend.Indicator.new('dainet-' + identifier, 'network-workgroup', backend.IndicatorCategory.APPLICATION_STATUS)
                indicator.set_title('DAInet node manager')
                indicator.set_menu(self.menu)
                self.backend = backend
                self.indicator = indicator
                self.connection_handler = indicator.connect('connection-changed', self.connection_changed)
                indicator.set_status(backend.IndicatorStatus.ACTIVE)
                break
            except (ImportError, ValueError, GLib.Error):
                continue
        self.timer = GLib.timeout_add_seconds(5, self.expire)
        self.describe_availability()

    @property
    def available(self):
        return not self.closed and self.indicator is not None and self.connected

    def describe_availability(self):
        if self.closed:
            return
        if self.available:
            text = 'Tray connected. Keep running hides this window; use the tray to reopen or pause.'
        else:
            text = 'No connected tray is available. Keep running exits the manager; reopen it from the application menu. The node keeps its current state.'
        self.window.tray_status.set_text(text)

    def connection_changed(self, _, connected):
        if self.closed:
            return
        self.connected = bool(connected)
        self.describe_availability()
        if not self.connected and not self.window.get_visible():
            self.show()
            self.window.status.set_text('Tray disconnected. The manager was reopened; node state was not changed.')

    def show(self):
        if not self.closed and not self.window.closed:
            self.window.show_all()
            self.window.present()

    def fresh(self):
        return self.observed is not None and time.monotonic() - self.observed < 30

    def update(self, snapshot):
        self.paused = snapshot['paused']
        self.sharing = snapshot['sharing']
        self.observed = time.monotonic()
        self.render()

    def stale(self):
        self.observed = None
        self.render()

    def set_locked(self, locked):
        self.locked = bool(locked)
        self.render()

    def render(self):
        if self.closed:
            return
        fresh = self.fresh()
        if fresh:
            text = 'Node paused' if self.paused else 'Node running — community compute ' + ('enabled' if self.sharing else 'disabled')
        else:
            text = 'Node state needs refresh — open the manager'
        self.summary.set_label('DAInet — ' + text)
        self.pause_item.set_label('Resume node' if self.paused else 'Pause node')
        self.pause_item.set_sensitive(fresh and not self.locked)
        self.quit_item.set_sensitive(not self.locked)
        if self.indicator:
            icon = 'dialog-question' if not fresh else ('media-playback-pause' if self.paused else 'network-workgroup')
            self.indicator.set_icon_full(icon, text)

    def expire(self):
        if self.closed:
            return False
        self.render()
        return True

    def change_pause(self, _):
        if self.closed or self.locked or not self.fresh():
            self.show()
            return
        desired = not self.paused
        # Any authorization dialog must have a visible foreground parent. Never
        # poll the privileged helper, auto-resume or launch a hidden prompt.
        self.show()
        self.window.change_pause(desired)

    def quit(self, _):
        if self.closed or self.locked:
            return
        self.show()
        self.window.request_close(force_exit=True)

    def close(self):
        self.closed = True
        if self.timer is not None:
            GLib.source_remove(self.timer)
            self.timer = None
        if self.indicator:
            if self.connection_handler is not None:
                self.indicator.disconnect(self.connection_handler)
            self.indicator.set_status(self.backend.IndicatorStatus.PASSIVE)
            self.indicator = None
        self.menu.destroy()
