const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');

const source = fs.readFileSync(path.join(__dirname, '../../crates/linux/assets/gnome-shell-extension/agent-desktop@agent-browser/extension.js'), 'utf8');
const start = source.indexOf('class Overlay {');
const end = source.indexOf('\nexport default class AgentDesktopExtension', start);
assert.ok(start >= 0 && end > start);
const Overlay = vm.runInNewContext(`${source.slice(start, end)}\nOverlay`, {
    GLib: {PRIORITY_DEFAULT: 0, timeout_add: () => 1, source_remove: () => {}},
});

test('enable and presentation restore a hidden cursor without releasing a screenshot hold', () => {
    const overlay = Object.create(Overlay.prototype);
    const agent = {
        root: {visible: true},
        setLabel() {},
        travel(_to, _duration, done) { done(); },
    };
    overlay.layer = {visible: true};
    overlay.agents = new Map([['session\0agent', agent]]);
    overlay.holds = new Map();
    const control = {session: 'session', agent: 'agent', style: null, label: null};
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
