import Clutter from 'gi://Clutter';
import GLib from 'gi://GLib';
import Gio from 'gi://Gio';
import Meta from 'gi://Meta';
import St from 'gi://St';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';

const BUS_NAME = 'dev.agentbrowser.AgentDesktop';
const OBJECT_PATH = '/dev/agentbrowser/AgentDesktop';
const PROTOCOL_VERSION = 3;
const SHELL_DIR = 'agent-desktop-shell';
const TOKEN_FILE = 'token';
const MAX_QUERIES = 4096;
const MAX_TITLE_LENGTH = 4096;
const MAX_PLACE_COORDINATE = 1 << 20;
const MAX_REQUEST_CHARS = 16 * 1024 * 1024;
const INTERFACE = `<node>
  <interface name="dev.agentbrowser.AgentDesktop.Shell">
    <property name="Version" type="u" access="read"/>
    <method name="PlaceWindows">
      <arg type="s" name="token" direction="in"/>
      <arg type="s" name="queries" direction="in"/>
      <arg type="s" name="places" direction="out"/>
    </method>
    <method name="UpdateCursor">
      <arg type="s" name="token" direction="in"/>
      <arg type="s" name="request" direction="in"/>
    </method>
    <method name="Describe">
      <arg type="s" name="token" direction="in"/>
      <arg type="s" name="state" direction="out"/>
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
        if (!Number.isInteger(width) || width <= 0 || width > MAX_PLACE_COORDINATE)
            return null;
        if (!Number.isInteger(height) || height <= 0 || height > MAX_PLACE_COORDINATE)
            return null;
        queries.push({pid, title, width, height});
    }
    return queries;
}

function validRect(rect) {
    const values = [rect.x, rect.y, rect.width, rect.height];
    return values.every(value =>
        Number.isSafeInteger(value) && Math.abs(value) <= MAX_PLACE_COORDINATE) &&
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

const GLYPH = {width: 32, height: 40, dart: [[1, 5], [29.6, 22.5], [12.7, 23.7], [4.2, 38.4]]};
const LABEL_OFFSET = {x: 20, y: 30};
const MAX_REQUEST_LENGTH = 16384;
const ID = /^[A-Za-z0-9_-]{1,64}$/;
const MAX_LABEL = 480;
const MAX_TRAVEL_MS = 5000;
const MAX_DWELL_MS = 300;
const MAX_HOLD_MS = 30_000;
const MAX_COORDINATE = 100000;
const MAX_CURSORS = 16;
const SIZE_RANGE = [0.5, 4];
const PHASES = ['travel', 'drag', 'effect', 'caret', 'caret_follow'];
const STYLE_FIELDS = ['fill', 'rim', 'accent', 'size'];
const FIELDS = {
    enable: ['session', 'agent', 'label', 'style'],
    present: ['session', 'agent', 'label', 'style', 'phase', 'to', 'from', 'target', 'travel_ms', 'dwell_ms'],
    hide: ['session', 'agent'],
    show: ['session', 'agent'],
    disable: ['session'],
    hold: ['holdId', 'hold_ms'],
    release: ['holdId'],
};
const POINT = {x: [-MAX_COORDINATE, MAX_COORDINATE], y: [-MAX_COORDINATE, MAX_COORDINATE]};
const RECT = {...POINT, width: [0, MAX_COORDINATE], height: [0, MAX_COORDINATE]};
const DEFAULT_STYLE = {fill: [66, 153, 255], rim: [17, 19, 24], accent: [66, 153, 255], size: 1};

function invalid(reason) {
    throw new Error(`invalid cursor request: ${reason}`);
}

function only(value, fields, name) {
    if (typeof value !== 'object' || value === null || Array.isArray(value) ||
        Object.keys(value).some(key => !fields.includes(key)))
        invalid(name);
    return value;
}

function optional(value, read) {
    return value === undefined || value === null ? null : read(value);
}

function string(value, valid, name) {
    return optional(value, text => typeof text === 'string' && valid(text) ? text : invalid(name));
}

function number(value, low, high, name) {
    if (typeof value !== 'number' || !Number.isFinite(value) || value < low || value > high)
        invalid(name);
    return value;
}

function whole(value, high, name) {
    if (!Number.isInteger(number(value, 0, high, name)))
        invalid(name);
    return value;
}

function ranged(value, ranges, name) {
    only(value, Object.keys(ranges), name);
    return Object.fromEntries(Object.entries(ranges).map(
        ([key, [low, high]]) => [key, number(value[key], low, high, name)]));
}

function rgb(value, name) {
    if (!Array.isArray(value) || value.length !== 3)
        invalid(name);
    return value.map(channel => Math.round(number(channel, 0, 1, name) * 255));
}

function styleOf(style) {
    return optional(style, value => {
        only(value, STYLE_FIELDS, 'style');
        return {
            fill: rgb(value.fill, 'fill'),
            rim: rgb(value.rim, 'rim'),
            accent: rgb(value.accent, 'accent'),
            size: number(value.size, ...SIZE_RANGE, 'size'),
        };
    });
}

/**
 * The request a bus peer sent, rebuilt from validated fields only. A request
 * longer than the cap, an unknown action or field, a colour that is not
 * three fractions, or a number out of range is refused whole, so no text a
 * peer sends reaches a style sheet and no value reaches the stage unchecked.
 */
function sanitize(request) {
    if (typeof request !== 'string' || request.length > MAX_REQUEST_LENGTH)
        invalid('request');
    const control = JSON.parse(request);
    const action = control?.action;
    if (typeof action !== 'string' || !Object.hasOwn(FIELDS, action))
        invalid('action');
    only(control, ['action', ...FIELDS[action]], 'field');
    if (action === 'hold' || action === 'release') {
        const holdId = string(control.holdId, text => ID.test(text), 'holdId') ?? invalid('holdId');
        return action === 'hold'
            ? {action, holdId, holdMs: whole(control.hold_ms, MAX_HOLD_MS, 'hold_ms')}
            : {action, holdId};
    }
    if (action === 'present' && !PHASES.includes(control.phase))
        invalid('phase');
    return {
        action,
        session: string(control.session, text => ID.test(text), 'session') ?? invalid('session'),
        agent: string(control.agent, text => ID.test(text), 'agent'),
        label: string(control.label, text => text.length > 0 && text.length <= MAX_LABEL, 'label'),
        style: styleOf(control.style),
        phase: control.phase ?? null,
        to: optional(control.to, value => ranged(value, POINT, 'to')),
        from: optional(control.from, value => ranged(value, POINT, 'from')),
        target: optional(control.target, value => ranged(value, RECT, 'target')),
        travelMs: control.travel_ms === undefined ? 0 : whole(control.travel_ms, MAX_TRAVEL_MS, 'travel_ms'),
        dwellMs: control.dwell_ms === undefined ? 0 : whole(control.dwell_ms, MAX_DWELL_MS, 'dwell_ms'),
    };
}

function css([red, green, blue]) {
    return `rgb(${red}, ${green}, ${blue})`;
}

/**
 * One agent's cursor: a dart whose tip is the root's origin and a label pill
 * beside it. The root sits at the point the cursor points to.
 */
class AgentCursor {
    constructor(layer, style) {
        this.root = new St.Widget({reactive: false});
        this.arrow = new St.DrawingArea({reactive: false});
        this.arrow.connect('repaint', area => this.paint(area));
        this.label = new St.Label({reactive: false, visible: false});
        this.root.add_child(this.arrow);
        this.root.add_child(this.label);
        this.placed = false;
        this.arrival = null;
        this.dwellSource = 0;
        this.restyle(style);
        layer.add_child(this.root);
    }

    paint(area) {
        const {fill, rim, size} = this.style;
        const cr = area.get_context();
        GLYPH.dart.forEach(([x, y], index) =>
            index === 0 ? cr.moveTo(x * size, y * size) : cr.lineTo(x * size, y * size));
        cr.closePath();
        cr.setSourceRGB(...fill.map(channel => channel / 255));
        cr.fillPreserve();
        cr.setSourceRGB(...rim.map(channel => channel / 255));
        cr.setLineWidth(1.5 * size);
        cr.stroke();
        cr.$dispose();
    }

    restyle(style) {
        if (JSON.stringify(style) === JSON.stringify(this.style))
            return;
        const scale = style.size;
        this.style = style;
        this.arrow.set_size(GLYPH.width * scale, GLYPH.height * scale);
        this.arrow.set_position(-GLYPH.dart[0][0] * scale, -GLYPH.dart[0][1] * scale);
        this.label.set_position(LABEL_OFFSET.x * scale, LABEL_OFFSET.y * scale);
        this.label.style = `background-color: ${css(style.accent)}; color: white; ` +
            'padding: 2px 10px; border-radius: 12px; max-width: 360px;';
        this.arrow.queue_repaint();
    }

    setLabel(label) {
        this.label.visible = Boolean(label);
        this.label.text = label ?? '';
    }

    stopArrival() {
        if (this.dwellSource) {
            GLib.source_remove(this.dwellSource);
            this.dwellSource = 0;
        }
        const done = this.arrival;
        this.arrival = null;
        this.root.remove_all_transitions();
        if (done)
            done();
    }

    dwell(dwellMs, done) {
        if (dwellMs === 0) {
            done();
            return;
        }
        this.arrival = done;
        this.dwellSource = GLib.timeout_add(GLib.PRIORITY_DEFAULT, dwellMs, () => {
            this.dwellSource = 0;
            this.arrival = null;
            done();
            return GLib.SOURCE_REMOVE;
        });
    }

    travel(to, durationMs, dwellMs, done) {
        const distance = Math.hypot(to.x - this.root.x, to.y - this.root.y);
        this.stopArrival();
        if (!this.placed || durationMs === 0 || distance < 1) {
            this.placed = true;
            this.root.set_position(to.x, to.y);
            this.dwell(dwellMs, done);
            return;
        }
        this.arrival = done;
        this.root.ease({
            x: to.x,
            y: to.y,
            duration: durationMs,
            mode: Clutter.AnimationMode.EASE_OUT_QUAD,
            onStopped: finished => {
                if (this.arrival !== done)
                    return;
                this.arrival = null;
                if (finished)
                    this.dwell(dwellMs, done);
                else
                    done();
            },
        });
    }

    destroy() {
        this.stopArrival();
        this.root.destroy();
    }
}

/**
 * Plays validated cursor requests on one layer above every window. Each hold
 * hides the layer until released or expired, and the layer returns when no
 * holds remain. An effect moves its cursor to the destination, as the X11 cursor does, without
 * drawing the ripple or outline; a caret is acknowledged without being drawn, and a travel
 * answers once the cursor arrives and its dwell has passed.
 */
class Overlay {
    constructor() {
        this.layer = new St.Widget({reactive: false});
        Main.uiGroup.add_child(this.layer);
        this.agents = new Map();
        this.holds = new Map();
    }

    keyOf(control) {
        return `${control.session}\u0000${control.agent ?? ''}`;
    }

    agentFor(control) {
        const key = this.keyOf(control);
        if (this.agents.has(key)) {
            if (control.style !== null)
                this.agents.get(key).restyle(control.style);
        } else {
            while (this.agents.size >= MAX_CURSORS) {
                const [oldest, agent] = this.agents.entries().next().value;
                agent.destroy();
                this.agents.delete(oldest);
            }
            this.agents.set(key, new AgentCursor(this.layer, control.style ?? DEFAULT_STYLE));
        }
        return this.agents.get(key);
    }

    reach(control) {
        const prefix = `${control.session}\u0000`;
        return [...this.agents].filter(([key]) =>
            control.agent !== null ? key === this.keyOf(control) : key.startsWith(prefix));
    }

    updateVisibility() {
        this.layer.visible = this.holds.size === 0;
    }

    show() {
        for (const source of this.holds.values())
            GLib.source_remove(source);
        this.holds.clear();
        this.updateVisibility();
    }

    release(holdId) {
        if (!this.holds.has(holdId))
            return;
        GLib.source_remove(this.holds.get(holdId));
        this.holds.delete(holdId);
        this.updateVisibility();
    }

    hold(holdId, holdMs) {
        if (this.holds.has(holdId))
            GLib.source_remove(this.holds.get(holdId));
        const source = GLib.timeout_add(GLib.PRIORITY_DEFAULT, holdMs, () => {
            this.holds.delete(holdId);
            this.updateVisibility();
            return GLib.SOURCE_REMOVE;
        });
        this.holds.set(holdId, source);
        this.layer.visible = false;
    }

    play(control, done) {
        switch (control.action) {
        case 'hold':
            this.hold(control.holdId, control.holdMs);
            break;
        case 'release':
            this.release(control.holdId);
            break;
        case 'disable':
            this.reach(control).forEach(([key, agent]) => {
                agent.destroy();
                this.agents.delete(key);
            });
            break;
        case 'hide':
        case 'show':
            this.reach(control).forEach(([, agent]) => {
                agent.root.visible = control.action === 'show';
            });
            break;
        case 'enable': {
            const agent = this.agentFor(control);
            agent.setLabel(control.label);
            agent.root.visible = true;
            break;
        }
        case 'present':
            return this.present(control, done);
        }
        return done();
    }

    present(control, done) {
        const agent = this.agentFor(control);
        agent.root.visible = true;
        if (control.phase === 'travel' || control.phase === 'drag') {
            if (control.label !== null)
                agent.setLabel(control.label);
            const to = control.from ?? control.to;
            if (to)
                return agent.travel(
                    to, control.travelMs, control.phase === 'travel' ? control.dwellMs : 0, done);
        } else if (control.phase === 'effect' && control.to) {
            return agent.travel(control.to, 0, 0, done);
        }
        return done();
    }

    describe() {
        return {
            held: !this.layer.visible,
            cursors: [...this.agents].map(([key, agent]) => ({
                session: key.split('\u0000')[0],
                x: agent.root.x,
                y: agent.root.y,
                visible: agent.root.visible,
                label: agent.label.visible ? agent.label.text : null,
            })),
        };
    }

    destroy() {
        this.show();
        this.agents.forEach(agent => agent.destroy());
        this.agents.clear();
        this.layer.destroy();
    }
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
            this._overlay = new Overlay();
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
        if (this._overlay) {
            this._overlay.destroy();
            this._overlay = null;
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

    _authorizeCall(token, invocation, onAuthorized) {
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
                onAuthorized();
            });
    }

    PlaceWindowsAsync([token, queries], invocation) {
        this._authorizeCall(token, invocation, () => {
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

    UpdateCursorAsync([token, request], invocation) {
        this._authorizeCall(token, invocation, () => {
            let control;
            try {
                control = sanitize(request);
            } catch (error) {
                invocation.return_dbus_error(
                    'org.freedesktop.DBus.Error.InvalidArgs', String(error));
                return;
            }
            this._overlay.play(control, () => invocation.return_value(new GLib.Variant('()', [])));
        });
    }

    DescribeAsync([token], invocation) {
        this._authorizeCall(token, invocation, () => {
            invocation.return_value(
                new GLib.Variant('(s)', [JSON.stringify(this._overlay.describe())]));
        });
    }
}
