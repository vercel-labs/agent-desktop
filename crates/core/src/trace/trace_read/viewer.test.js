const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const {test} = require('node:test');
const {runInNewContext} = require('node:vm');

function viewer() {
  function element() {
    return {
      children: [], style: {}, classList: {add() {}, remove() {}},
      appendChild(child) { this.children.push(child); },
      addEventListener(name, handler) { this[name] = handler; },
      scrollIntoView() {},
      set textContent(value) { this.children = []; this.text = value; },
      get textContent() { return this.text; },
    };
  }
  const ids = {};
  const document = {
    getElementById(id) { return ids[id] ??= element(); },
    createElement: element, createTextNode: element,
    querySelector: () => ({offsetHeight: 0}),
    documentElement: {style: {setProperty() {}}},
    addEventListener() {},
  };
  document.getElementById('trace-data').textContent = JSON.stringify({events: [
    {event: 'command.start', command: 'click'},
    {event: 'action.artifacts'},
    {event: 'command.end', command: 'click', ok: true, duration_ms: 42},
  ]});
  document.getElementById('filter').value = '';
  runInNewContext(readFileSync(require.resolve('./viewer.js'), 'utf8'), {
    document, window: {addEventListener() {}},
  });
  return {
    ids,
    filter(value) { ids.filter.value = value; ids.filter.input(); },
  };
}

test('filtering by event name does not turn a completed command into an incomplete one', () => {
  const {ids, filter} = viewer();
  assert.equal(JSON.parse(ids['detail-body'].textContent).status, 'ok');
  filter('Command.Start');
  assert.equal(ids['match-count'].textContent, '1 / 3');
  assert.equal(JSON.parse(ids['detail-body'].textContent).event, 'command.start');
  filter('command.');
  assert.equal(ids.timeline.children.length, 2);
  ids.timeline.children[1].click();
  assert.equal(JSON.parse(ids['detail-body'].textContent).duration_ms, 42);
  filter('');
  assert.equal(ids.timeline.children.length, 1);
  assert.equal(JSON.parse(ids['detail-body'].textContent).status, 'ok');
});

test('an empty result clears the previous selection and screenshots', () => {
  const {ids, filter} = viewer();
  assert.equal(ids.shots.children.length, 2);
  filter('no-such-event');
  assert.equal(ids['match-count'].textContent, '0 / 3');
  assert.equal(ids['detail-title'].textContent, 'Detail');
  assert.equal(ids['detail-body'].textContent, '');
  assert.equal(ids.shots.children.length, 0);
});
