// Run with: node --test src-tauri/resources/translate.test.mjs
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { runInNewContext } from 'node:vm';
import { test } from 'node:test';

const source = readFileSync(new URL('./translate.js', import.meta.url), 'utf8');

function page(ready, origin = 'https://web.whatsapp.com') {
  const on = {}, calls = [];
  const listen = (type, fn) => { on[type] = fn; };
  const window = { addEventListener: listen, __TAURI__: { core: { invoke(name) { calls.push(name); return Promise.resolve(ready); } } } };
  const document = { addEventListener: listen, activeElement: null, querySelectorAll: () => [] };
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

test('nothing is sent by pointing at a message, and Alt+T is left alone while it is off', async () => {
  const p = page(false);
  p.on.mouseover({ target: { closest: () => ({ matches: () => true, querySelectorAll: () => [el('SPAN', {}, text('Hi'))] }) } });
  let stopped = false;
  p.on.keydown({ code: 'KeyT', altKey: true, preventDefault() { stopped = true; }, stopImmediatePropagation() {} });
  await new Promise((r) => setTimeout(r));
  assert.deepEqual(p.calls, ['translate_ready']);
  assert.equal(stopped, false);
});
