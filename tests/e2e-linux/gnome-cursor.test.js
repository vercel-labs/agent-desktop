const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');

const source = fs.readFileSync(path.join(__dirname, '../../crates/linux/assets/gnome-shell-extension/agent-desktop@agent-browser/extension.js'), 'utf8');
const start = source.indexOf('const GLYPH = {');
const end = source.indexOf('\nexport default class AgentDesktopExtension', start);
assert.ok(start >= 0 && end > start);

function clock() {
    const scheduled = new Map();
    let next = 1;
    return {
        GLib: {
            PRIORITY_DEFAULT: 0,
            SOURCE_REMOVE: false,
            timeout_add(_priority, ms, callback) {
                const id = next++;
                scheduled.set(id, {ms, callback});
                return id;
            },
            source_remove(id) {
                scheduled.delete(id);
            },
        },
        scheduled,
        fire(id) {
            const timer = scheduled.get(id);
            scheduled.delete(id);
            timer.callback();
        },
    };
}

function load(GLib) {
    return vm.runInNewContext(
        `${source.slice(start, end)}\n({AgentCursor, Overlay, sanitize, MAX_DWELL_MS})`,
        {GLib, Clutter: {AnimationMode: {EASE_OUT_QUAD: 0}}},
    );
}

function fakeRoot() {
    return {
        x: 0,
        y: 0,
        transition: null,
        destroyed: false,
        set_position(x, y) {
            this.x = x;
            this.y = y;
        },
        ease(params) {
            this.transition = params;
        },
        remove_all_transitions() {
            const transition = this.transition;
            this.transition = null;
            if (transition)
                transition.onStopped(false);
        },
        destroy() {
            this.destroyed = true;
        },
    };
}

function fakeCursor(AgentCursor, root, placed = true) {
    const cursor = Object.create(AgentCursor.prototype);
    cursor.root = root;
    cursor.placed = placed;
    cursor.arrival = null;
    cursor.dwellSource = 0;
    return cursor;
}

test('enable and presentation restore a hidden cursor without releasing a screenshot hold', () => {
    const {Overlay} = load(clock().GLib);
    const overlay = Object.create(Overlay.prototype);
    const agent = {
        root: {visible: true},
        setLabel() {},
        travel(_to, _duration, _dwell, done) { done(); },
    };
    overlay.layer = {visible: true};
    overlay.agents = new Map([['session\0agent', agent]]);
    overlay.holds = new Map();
    const control = {
        session: 'session', agent: 'agent', style: null, label: null, travelMs: 0, dwellMs: 0,
    };
    const play = request => overlay.play({...control, ...request}, () => {});

    overlay.hold('capture', 30000);
    for (const request of [
        {action: 'enable'},
        {action: 'present', phase: 'travel', to: {x: 1, y: 2}},
        {action: 'present', phase: 'drag', to: {x: 1, y: 2}},
        {action: 'present', phase: 'effect', to: {x: 1, y: 2}},
    ]) {
        play({action: 'hide'});
        assert.equal(agent.root.visible, false);
        play(request);
        assert.equal(agent.root.visible, true);
        assert.equal(overlay.layer.visible, false);
    }
});

test('present passes the configured dwell to a travel only', () => {
    const {Overlay} = load(clock().GLib);
    const overlay = Object.create(Overlay.prototype);
    const dwells = [];
    const agent = {
        root: {visible: true},
        setLabel() {},
        travel(_to, _duration, dwellMs, done) {
            dwells.push(dwellMs);
            done();
        },
    };
    overlay.layer = {visible: true};
    overlay.agents = new Map([['session\0agent', agent]]);
    overlay.holds = new Map();
    const control = {
        session: 'session', agent: 'agent', style: null, label: null, travelMs: 200, dwellMs: 120,
    };
    for (const request of [
        {action: 'present', phase: 'travel', to: {x: 1, y: 2}},
        {action: 'present', phase: 'drag', from: {x: 1, y: 2}, to: {x: 3, y: 4}},
        {action: 'present', phase: 'effect', to: {x: 5, y: 6}},
    ])
        overlay.play({...control, ...request}, () => {});
    assert.deepEqual(dwells, [120, 0, 0]);
});

test('sanitize accepts a whole dwell in range and refuses one outside it', () => {
    const {sanitize, MAX_DWELL_MS} = load(clock().GLib);
    const present = extra => JSON.stringify({
        action: 'present',
        session: 'session',
        phase: 'travel',
        to: {x: 1, y: 2},
        travel_ms: 200,
        ...extra,
    });
    assert.equal(sanitize(present({})).dwellMs, 0);
    assert.equal(sanitize(present({dwell_ms: MAX_DWELL_MS})).dwellMs, MAX_DWELL_MS);
    for (const dwell of [-1, MAX_DWELL_MS + 1, 1.5, '180'])
        assert.throws(() => sanitize(present({dwell_ms: dwell})));
});

test('a travel acknowledges only after its ease and dwell and a snap still dwells', () => {
    const timers = clock();
    const {AgentCursor} = load(timers.GLib);
    const root = fakeRoot();
    const cursor = fakeCursor(AgentCursor, root, false);
    const calls = [];

    cursor.travel({x: 10, y: 0}, 200, 120, () => calls.push('snap'));
    assert.deepEqual(calls, []);
    assert.equal(root.transition, null);
    assert.equal(timers.scheduled.size, 1);
    const [[snapId, snapTimer]] = timers.scheduled;
    assert.equal(snapTimer.ms, 120);
    timers.fire(snapId);
    assert.deepEqual(calls, ['snap']);

    cursor.travel({x: 100, y: 0}, 200, 120, () => calls.push('eased'));
    assert.ok(root.transition);
    root.transition.onStopped(true);
    root.transition = null;
    assert.deepEqual(calls, ['snap']);
    assert.equal(timers.scheduled.size, 1);
    const [[dwellId, dwellTimer]] = timers.scheduled;
    assert.equal(dwellTimer.ms, 120);
    timers.fire(dwellId);
    assert.deepEqual(calls, ['snap', 'eased']);
});

test('a newer travel or destroy cancels a waiting dwell and acknowledges it once', () => {
    const timers = clock();
    const {AgentCursor} = load(timers.GLib);
    const root = fakeRoot();
    const cursor = fakeCursor(AgentCursor, root);
    const calls = [];

    cursor.travel({x: 100, y: 0}, 200, 120, () => calls.push('first'));
    root.transition.onStopped(true);
    root.transition = null;
    assert.equal(timers.scheduled.size, 1);

    cursor.travel({x: 200, y: 0}, 200, 120, () => calls.push('second'));
    assert.deepEqual(calls, ['first']);
    assert.equal(timers.scheduled.size, 0);
    assert.ok(root.transition);

    cursor.travel({x: 300, y: 0}, 200, 120, () => calls.push('third'));
    assert.deepEqual(calls, ['first', 'second']);
    assert.equal(timers.scheduled.size, 0);
    assert.ok(root.transition);

    root.transition.onStopped(true);
    root.transition = null;
    assert.equal(timers.scheduled.size, 1);
    cursor.destroy();
    assert.deepEqual(calls, ['first', 'second', 'third']);
    assert.equal(timers.scheduled.size, 0);
    assert.equal(root.destroyed, true);
});
