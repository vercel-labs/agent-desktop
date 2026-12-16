import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import Meta from 'gi://Meta';
import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';

const BUS_NAME = 'dev.agentbrowser.AgentDesktop';
const OBJECT_PATH = '/dev/agentbrowser/AgentDesktop';
const PROTOCOL_VERSION = 2;
const SHELL_DIR = 'agent-desktop-shell';
const TOKEN_FILE = 'token';
const MAX_QUERIES = 4096;
const MAX_TITLE_LENGTH = 4096;
const MAX_COORDINATE = 1 << 20;
const MAX_REQUEST_CHARS = 16 * 1024 * 1024;
const INTERFACE = `<node>
  <interface name="dev.agentbrowser.AgentDesktop.Shell">
    <property name="Version" type="u" access="read"/>
    <method name="PlaceWindows">
      <arg type="s" name="token" direction="in"/>
      <arg type="s" name="queries" direction="in"/>
      <arg type="s" name="places" direction="out"/>
    </method>
  </interface>
</node>`;

function rectOf(rect) {
    return {x: rect.x, y: rect.y, width: rect.width, height: rect.height};
}

function queryInfo(path) {
    try {
        return Gio.File.new_for_path(path).query_info(
            'standard::type,unix::mode,unix::uid',
            Gio.FileQueryInfoFlags.NOFOLLOW_SYMLINKS,
            null);
    } catch (error) {
        return null;
    }
}

function privateDirectory(path, uid, exact) {
    const info = queryInfo(path);
    if (!info || info.get_file_type() !== Gio.FileType.DIRECTORY ||
        !info.has_attribute('unix::mode') || !info.has_attribute('unix::uid'))
        return false;
    const mode = info.get_attribute_uint32('unix::mode') & 0o777;
    return info.get_attribute_uint32('unix::uid') === uid &&
        (mode & 0o077) === 0 && (!exact || mode === 0o700);
}

function privateFile(path, uid) {
    const info = queryInfo(path);
    if (!info || info.get_file_type() !== Gio.FileType.REGULAR ||
        !info.has_attribute('unix::mode') || !info.has_attribute('unix::uid'))
        return false;
    return info.get_attribute_uint32('unix::uid') === uid &&
        (info.get_attribute_uint32('unix::mode') & 0o777) === 0o600;
}

function currentUid() {
    try {
        return Gio.Credentials.new().get_unix_user();
    } catch (error) {
        return null;
    }
}

function shellPaths() {
    const base = GLib.getenv('XDG_RUNTIME_DIR');
    if (!base || !GLib.path_is_absolute(base))
        return null;
    const dir = GLib.build_filenamev([base, SHELL_DIR]);
    return {base, dir, token: GLib.build_filenamev([dir, TOKEN_FILE])};
}

function randomToken() {
    let stream = null;
    try {
        stream = Gio.File.new_for_path('/dev/urandom').read(null);
        const bytes = [];
        while (bytes.length < 32) {
            const chunk = stream.read_bytes(32 - bytes.length, null).toArray();
            if (chunk.length === 0)
                return null;
            for (const byte of chunk)
                bytes.push(byte);
        }
        return bytes.map(byte => byte.toString(16).padStart(2, '0')).join('');
    } catch (error) {
        return null;
    } finally {
        if (stream) {
            try {
                stream.close(null);
            } catch (error) {
            }
        }
    }
}

function removeFile(path) {
    try {
        Gio.File.new_for_path(path).delete(null);
    } catch (error) {
    }
}

function writeToken(path, token, uid) {
    try {
        const flags = Gio.FileCreateFlags.PRIVATE | Gio.FileCreateFlags.REPLACE_DESTINATION;
        const file = Gio.File.new_for_path(path);
        const payload = new TextEncoder().encode(token);
        const [written] = file.replace_contents(payload, null, false, flags, null);
        if (written && privateFile(path, uid))
            return true;
    } catch (error) {
    }
    removeFile(path);
    return false;
}

function sameToken(expected, supplied) {
    if (typeof expected !== 'string' || typeof supplied !== 'string' ||
        expected.length !== supplied.length)
        return false;
    let difference = 0;
    for (let index = 0; index < expected.length; index++)
        difference |= expected.charCodeAt(index) ^ supplied.charCodeAt(index);
    return difference === 0;
}

function parseQueries(json) {
    if (typeof json !== 'string' || json.length > MAX_REQUEST_CHARS)
        return null;
    let parsed;
    try {
        parsed = JSON.parse(json);
    } catch (error) {
        return null;
    }
    if (!Array.isArray(parsed) || parsed.length > MAX_QUERIES)
        return null;
    const queries = [];
    for (const entry of parsed) {
        if (entry === null || typeof entry !== 'object' || Array.isArray(entry))
            return null;
        const {pid, title, width, height} = entry;
        if (!Number.isInteger(pid) || pid <= 0 || pid > 0xffffffff)
            return null;
        if (typeof title !== 'string' || title.length > MAX_TITLE_LENGTH)
            return null;
        if (!Number.isInteger(width) || width <= 0 || width > MAX_COORDINATE)
            return null;
        if (!Number.isInteger(height) || height <= 0 || height > MAX_COORDINATE)
            return null;
        queries.push({pid, title, width, height});
    }
    return queries;
}

function validRect(rect) {
    const values = [rect.x, rect.y, rect.width, rect.height];
    return values.every(value =>
        Number.isSafeInteger(value) && Math.abs(value) <= MAX_COORDINATE) &&
        rect.width >= 0 && rect.height >= 0;
}

function validPlace(frame, space) {
    if (!validRect(frame) || !validRect(space))
        return false;
    return frame.x >= space.x && frame.y >= space.y &&
        frame.x + frame.width <= space.x + space.width &&
        frame.y + frame.height <= space.y + space.height;
}

function nativeWindows() {
    const windows = [];
    for (const window of global.display.list_all_windows()) {
        if (window.get_client_type() !== Meta.WindowClientType.WAYLAND)
            continue;
        windows.push({
            pid: window.get_pid(),
            title: window.get_title() ?? '',
            minimized: window.minimized,
            frame: rectOf(window.get_frame_rect()),
            buffer: rectOf(window.get_buffer_rect()),
        });
    }
    return windows;
}

function placeOf(query, windows) {
    let found = null;
    for (const window of windows) {
        if (window.pid !== query.pid || window.title !== query.title)
            continue;
        let space = null;
        if (window.frame.width === query.width && window.frame.height === query.height)
            space = window.frame;
        else if (window.buffer.width === query.width && window.buffer.height === query.height)
            space = window.buffer;
        if (!space)
            continue;
        if (found)
            return null;
        found = {window, space};
    }
    if (!found || found.window.minimized)
        return null;
    const {window, space} = found;
    return validPlace(window.frame, space) ? {frame: window.frame, space} : null;
}

export default class AgentDesktopExtension extends Extension {
    get Version() {
        return PROTOCOL_VERSION;
    }

    enable() {
        try {
            const paths = shellPaths();
            const uid = currentUid();
            if (!paths || uid === null || !privateDirectory(paths.base, uid, false))
                return;
            if (GLib.mkdir_with_parents(paths.dir, 0o700) !== 0 ||
                !privateDirectory(paths.dir, uid, true))
                return;
            const token = randomToken();
            if (!/^[0-9a-f]{64}$/.test(token) || !writeToken(paths.token, token, uid))
                return;
            this._token = token;
            this._tokenPath = paths.token;
            this._uid = uid;
            this._bus = Gio.DBus.session;
            this._service = Gio.DBusExportedObject.wrapJSObject(INTERFACE, this);
            this._service.export(this._bus, OBJECT_PATH);
            this._owner = Gio.bus_own_name_on_connection(
                this._bus, BUS_NAME, Gio.BusNameOwnerFlags.NONE, null, null);
        } catch (error) {
            this.disable();
        }
    }

    disable() {
        if (this._owner) {
            Gio.bus_unown_name(this._owner);
            this._owner = 0;
        }
        if (this._service) {
            this._service.unexport();
            this._service = null;
        }
        if (this._tokenPath)
            removeFile(this._tokenPath);
        this._token = null;
        this._tokenPath = null;
        this._uid = null;
        this._bus = null;
    }

    _authorized(token) {
        return typeof token === 'string' && typeof this._token === 'string' &&
            sameToken(this._token, token);
    }

    PlaceWindowsAsync([token, queries], invocation) {
        const deny = () => invocation.return_dbus_error(
            'org.freedesktop.DBus.Error.AccessDenied', 'unauthorized caller');
        if (!this._authorized(token) || !this._bus)
            return deny();
        let sender = null;
        try {
            sender = invocation.get_sender();
        } catch (error) {
            sender = null;
        }
        if (!sender)
            return deny();
        this._bus.call(
            'org.freedesktop.DBus',
            '/org/freedesktop/DBus',
            'org.freedesktop.DBus',
            'GetConnectionCredentials',
            new GLib.Variant('(s)', [sender]),
            new GLib.VariantType('(a{sv})'),
            Gio.DBusCallFlags.NONE,
            2000,
            null,
            (connection, result) => {
                if (!this._authorized(token)) {
                    deny();
                    return;
                }
                let uid = null;
                try {
                    const reply = connection.call_finish(result);
                    const credentials = reply.get_child_value(0);
                    const value = credentials.lookup_value(
                        'UnixUserID', new GLib.VariantType('u'));
                    if (value)
                        uid = value.get_uint32();
                } catch (error) {
                    uid = null;
                }
                if (uid === null || uid !== this._uid) {
                    deny();
                    return;
                }
                const parsed = parseQueries(queries);
                if (!parsed) {
                    invocation.return_dbus_error(
                        'org.freedesktop.DBus.Error.InvalidArgs', 'invalid placement queries');
                    return;
                }
                try {
                    const windows = nativeWindows();
                    const places = parsed.map(query => placeOf(query, windows));
                    invocation.return_value(new GLib.Variant('(s)', [JSON.stringify(places)]));
                } catch (error) {
                    invocation.return_dbus_error(
                        'org.freedesktop.DBus.Error.Failed', 'placement query failed');
                }
            });
    }
}
