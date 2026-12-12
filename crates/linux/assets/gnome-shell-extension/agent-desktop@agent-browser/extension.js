import Gio from 'gi://Gio';
import Meta from 'gi://Meta';
import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';

const BUS_NAME = 'dev.agentbrowser.AgentDesktop';
const OBJECT_PATH = '/dev/agentbrowser/AgentDesktop';
const PROTOCOL_VERSION = 1;
const INTERFACE = `<node>
  <interface name="dev.agentbrowser.AgentDesktop.Shell">
    <property name="Version" type="u" access="read"/>
    <method name="ListWindows">
      <arg type="s" name="windows" direction="out"/>
    </method>
  </interface>
</node>`;

function rectOf(rect) {
    return {x: rect.x, y: rect.y, width: rect.width, height: rect.height};
}

/**
 * Every window the compositor manages whose process is known, in the stage's
 * logical coordinates. `frame` is the edge of the window without any
 * client-side shadow; `buffer` is the whole surface the client draws. A
 * client's window coordinates start at one of the two.
 */
function listWindows() {
    return global.display.list_all_windows()
        .filter(window => window.get_pid() > 0)
        .map(window => ({
            pid: window.get_pid(),
            title: window.get_title() ?? '',
            wayland: window.get_client_type() === Meta.WindowClientType.WAYLAND,
            minimized: window.minimized,
            frame: rectOf(window.get_frame_rect()),
            buffer: rectOf(window.get_buffer_rect()),
        }));
}

export default class AgentDesktopExtension extends Extension {
    enable() {
        this._service = Gio.DBusExportedObject.wrapJSObject(INTERFACE, {
            get Version() {
                return PROTOCOL_VERSION;
            },
            ListWindows() {
                return JSON.stringify(listWindows());
            },
        });
        this._service.export(Gio.DBus.session, OBJECT_PATH);
        this._owner = Gio.bus_own_name_on_connection(
            Gio.DBus.session, BUS_NAME, Gio.BusNameOwnerFlags.NONE, null, null);
    }

    disable() {
        Gio.bus_unown_name(this._owner);
        this._owner = 0;
        this._service.unexport();
        this._service = null;
    }
}
