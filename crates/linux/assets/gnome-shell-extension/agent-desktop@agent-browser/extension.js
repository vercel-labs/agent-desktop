import Clutter from 'gi://Clutter';
import GLib from 'gi://GLib';
import Gio from 'gi://Gio';
import Meta from 'gi://Meta';
import St from 'gi://St';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';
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
    <method name="UpdateCursor">
      <arg type="s" name="request" direction="in"/>
    </method>
    <method name="Describe">
      <arg type="s" name="state" direction="out"/>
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

const GLYPH = {width: 32, height: 40, dart: [[1, 5], [29.6, 22.5], [12.7, 23.7], [4.2, 38.4]]};
const LABEL_OFFSET = {x: 20, y: 30};
const MAX_REQUEST_LENGTH = 16384;
const ID = /^[A-Za-z0-9_-]{1,64}$/;
const MAX_LABEL = 480;
const MAX_TRAVEL_MS = 5000;
const MAX_HOLD_MS = 30_000;
const MAX_COORDINATE = 100000;
const MAX_CURSORS = 16;
const SIZE_RANGE = [0.5, 4];
const PHASES = ['travel', 'drag', 'effect', 'caret', 'caret_follow'];
const STYLE_FIELDS = ['fill', 'rim', 'accent', 'size'];
const FIELDS = {
    enable: ['session', 'agent', 'label', 'style'],
    present: ['session', 'agent', 'label', 'style', 'phase', 'to', 'from', 'target', 'travel_ms'],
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

    travel(to, durationMs, done) {
        const distance = Math.hypot(to.x - this.root.x, to.y - this.root.y);
        this.root.remove_all_transitions();
        if (!this.placed || durationMs === 0 || distance < 1) {
            this.placed = true;
            this.root.set_position(to.x, to.y);
            done();
            return;
        }
        this.root.ease({
            x: to.x,
            y: to.y,
            duration: durationMs,
            mode: Clutter.AnimationMode.EASE_OUT_QUAD,
            onStopped: () => done(),
        });
    }

    destroy() {
        this.root.remove_all_transitions();
        this.root.destroy();
    }
}

/**
 * Plays validated cursor requests on one layer above every window. Each hold
 * hides the layer until released or expired, and the layer returns when no
 * holds remain. An effect moves its cursor to the destination, as the X11 cursor does, without
 * drawing the ripple or outline; a caret is acknowledged without being drawn.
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
                return agent.travel(to, control.travelMs, done);
        } else if (control.phase === 'effect' && control.to) {
            return agent.travel(control.to, 0, done);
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
    enable() {
        this._overlay = new Overlay();
        const overlay = this._overlay;
        this._service = Gio.DBusExportedObject.wrapJSObject(INTERFACE, {
            get Version() {
                return PROTOCOL_VERSION;
            },
            ListWindows() {
                return JSON.stringify(listWindows());
            },
            Describe() {
                return JSON.stringify(overlay.describe());
            },
            UpdateCursorAsync([request], invocation) {
                let control;
                try {
                    control = sanitize(request);
                } catch (error) {
                    invocation.return_dbus_error(
                        'org.freedesktop.DBus.Error.InvalidArgs', String(error));
                    return;
                }
                overlay.play(control, () => invocation.return_value(new GLib.Variant('()', [])));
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
        this._overlay.destroy();
        this._overlay = null;
    }
}
