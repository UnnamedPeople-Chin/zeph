// Run with: node --test src-tauri/resources/translate.test.mjs
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { runInNewContext } from 'node:vm';
import { test } from 'node:test';

const source = readFileSync(new URL('./translate.js', import.meta.url), 'utf8');

function page(ready, origin = 'https://web.whatsapp.com', messages = []) {
  const on = {}, calls = [];
  const listen = (type, fn) => { on[type] = fn; }; // the last listener is the shortcuts'
  const window = { addEventListener: listen, __TAURI__: { core: { invoke(name) { calls.push(name); return Promise.resolve(ready); } } } };
  const document = { addEventListener: listen, activeElement: null, querySelectorAll: () => messages };
  runInNewContext(source, { window, document, location: { origin }, performance: { now: () => 0 }, navigator: { platform: 'Win32' } });
  return { window, on, calls };
}
const text = (nodeValue) => ({ nodeType: 3, nodeValue });
const el = (nodeName, attrs, ...childNodes) => ({
  nodeType: 1, nodeName, childNodes,
  hasAttribute: (k) => k in attrs, getAttribute: (k) => attrs[k] ?? null,
  closest: (sel) => (attrs.quoted && sel.includes('quoted-message') ? {} : null),
});

test('it runs on WhatsApp only', () => {
  assert.equal(page(true, 'https://example.com').window.__zephTranslate, undefined);
});

test('the text is the message alone: emoji and line breaks in, the quote and an old translation out', () => {
  const quote = el('SPAN', { quoted: true }, text('earlier message'));
  const own = el('SPAN', {}, text('Hi '), el('IMG', { alt: '😁' }), el('BR', {}), el('SPAN', {}, text('there')), el('DIV', { 'data-zeph': 'translation' }, text('Halo')));
  const { textOf } = page(true).window.__zephTranslate;
  assert.equal(textOf({ querySelectorAll: () => [quote, own] }), 'Hi 😁\nthere');
  assert.equal(textOf({ querySelectorAll: () => [quote] }), '');
});

test('a summary takes the chosen message and the later ones, with names, and keeps the newest', () => {
  const message = (name, words) => ({
    querySelectorAll: () => (words ? [el('SPAN', {}, text(words))] : []),
    querySelector: () => name && { getAttribute: () => `[10:00, 12/23/2026] ${name}: ` },
  });
  const all = [message('Ana', 'before'), message('Ana: work', 'one\ntwo'), message('Ben', ''), message('', 'no name')];
  let { linesFrom } = page(true, undefined, all).window.__zephTranslate;
  const got = linesFrom(all[1]);
  assert.deepEqual([...got.lines], ['Ana: work: one two', 'no name']);
  assert.equal(got.cut, false);
  const many = Array.from({ length: 200 }, (_, n) => message('A', `m${n}`));
  const cut = page(true, undefined, many).window.__zephTranslate.linesFrom(many[0]);
  assert.deepEqual([cut.lines.length, cut.lines[0], cut.lines.at(-1), cut.cut], [150, 'A: m50', 'A: m199', true]);
});

test('with a service that only translates, Alt+T works and Alt+S is left alone', async () => {
  const message = { querySelectorAll: () => [el('SPAN', {}, text('Hi'))], matches: () => true, closest: () => message, isConnected: true };
  for (const [ready, taken] of [['translate', false], ['all', true]]) {
    const p = page(ready, undefined, [message]);
    const press = (code) => {
      let stopped = false;
      try { p.on.keydown({ code, altKey: true, preventDefault() { stopped = true; }, stopImmediatePropagation() {} }); } catch { /* drawing needs a real page */ }
      return stopped;
    };
    press('KeyT');
    await new Promise((r) => setTimeout(r));
    assert.equal(press('KeyS'), taken, ready);
    assert.equal(press('KeyT'), true, ready);
  }
});

test('nothing is sent by pointing at a message, and Alt+T is left alone while it is off', async () => {
  const p = page(false);
  p.on.mouseover({ target: { closest: () => ({ matches: () => true, querySelectorAll: () => [el('SPAN', {}, text('Hi'))] }) } });
  let stopped = false;
  p.on.keydown({ code: 'KeyT', altKey: true, preventDefault() { stopped = true; }, stopImmediatePropagation() {} });
  await new Promise((r) => setTimeout(r));
  assert.deepEqual(p.calls, ['translate_ready']);
  assert.equal(stopped, false);
});

test('draft bar does not crash on missing textBox and leaves Alt+Shift+T unblocked', () => {
  assert.ok(source.includes('tb && tb.closest("[data-pre-plain-text]")'), 'null-guards textBox(over)');
  assert.ok(source.includes('option{background:#fff;background:var(--zeph-card,#fff)}'), 'solid option background in Glass');
  assert.ok(source.includes('e.code === "KeyT" && e.altKey && e.shiftKey'), 'allows Alt+Shift+T from draft bar');
  assert.ok(source.includes('panel.copy.textContent = L("copy")'), 'resets Copy label after copying');
  assert.ok(source.includes('escaped = true; box.focus()'), 'keeps the release of Esc from WhatsApp too');
});

test('linesFrom returns empty when the chosen message is gone', () => {
  const message = (name, words) => ({
    querySelectorAll: () => (words ? [el('SPAN', {}, text(words))] : []),
    querySelector: () => name && { getAttribute: () => `[10:00, 12/23/2026] ${name}: ` },
  });
  const all = [message('Ana', 'one'), message('Ben', 'two')];
  const { linesFrom } = page(true, undefined, all).window.__zephTranslate;
  const got = linesFrom(message('Gone', 'missing'));
  assert.deepEqual([...got.lines], []);
  assert.equal(got.cut, false);
});
