// Run with: node --test src-tauri/resources/quick-replies.test.mjs
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { runInNewContext } from 'node:vm';
import { test } from 'node:test';

const source = readFileSync(new URL('./quick-replies.js', import.meta.url), 'utf8');

function page(origin = 'https://web.whatsapp.com') {
  const on = {}, asked = [];
  const window = {
    addEventListener(type, fn) { on[type] = fn; },
    __TAURI__: { core: { invoke(name) { asked.push(name); return Promise.resolve([{ title: 'Price', text: 'Rp10.000' }]); } } },
  };
  runInNewContext(source, { window, location: { origin }, document: { addEventListener(type, fn) { on[type] = fn; } } });
  return { window, on, asked };
}
const box = (text) => ({ textContent: text, querySelector: () => null });
function slash(target, extra = {}) {
  let stopped = false;
  const e = { key: '/', target: { closest: () => target }, preventDefault() { stopped = true; }, stopImmediatePropagation() {}, ...extra };
  return { e, stopped: () => stopped };
}

test('it runs on WhatsApp only', () => {
  assert.equal(page('https://example.com').window.__zephReplies, undefined);
});

test('names that start with the letters come first, accents and case do not matter', () => {
  const { find } = page().window.__zephReplies;
  const list = [{ title: 'Alamat', text: 'Jalan harga' }, { title: 'Harga', text: 'Rp10.000' }, { title: 'Olá', text: 'Oi' }];
  assert.deepEqual([...find(list, 'HAR')].map((r) => r.title), ['Harga', 'Alamat']);
  assert.deepEqual([...find(list, 'ola')].map((r) => r.title), ['Olá']);
  assert.equal(find(list, '').length, 3);
  assert.equal(find(list, 'zzz').length, 0);
});

test('the text under a name does not repeat it', () => {
  const { rest } = page().window.__zephReplies;
  assert.equal(rest('Price', 'Rp10.000\nper piece'), 'Rp10.000 per piece');
  assert.equal(rest('See you soon!', 'See you soon!'), '');
  assert.equal(rest('Opening hours', 'Opening hours\nMonday to Friday'), 'Monday to Friday');
  // Without a name of its own, a reply is named after 60 characters of its first line.
  const cut = (text) => rest(text.slice(0, 60), text);
  assert.equal(cut('Thanks for your order! We will send a photo when it is ready.'), '', 'only the full stop is left');
  assert.equal(cut('Thanks for your order! We will send you a message when it is ready.'), 'ready.');
  assert.equal(cut('Thanks for your order! We will send you a photo when it is ready to collect.'), 'ready to collect.', 'a word cut in two is shown whole');
  assert.equal(rest('Price', 'Prices start at 5'), 'Prices start at 5', 'a longer word is not the name');
});

test('"/" is left alone without replies, in a started message and with modifiers', async () => {
  const p = page();
  const early = slash(box(''));
  p.on.keydown(early.e);
  assert.equal(early.stopped(), false, 'no replies are known yet');
  assert.equal(p.asked.length, 1, 'but it asks for them');
  p.on.focusin({ target: { closest: () => box('') } });
  await new Promise((r) => setTimeout(r));
  assert.deepEqual([...new Set(p.asked)], ['quick_replies']);
  for (const [text, extra] of [['1', {}], ['', { ctrlKey: true }], ['', { isComposing: true }]]) {
    const k = slash(box(text), extra);
    p.on.keydown(k.e);
    assert.equal(k.stopped(), false);
  }
  const outside = slash(null);
  p.on.keydown(outside.e);
  assert.equal(outside.stopped(), false);
});

test('nothing in it can send a message', () => {
  assert.doesNotMatch(source, /\.click\(|\.submit\(|KeyboardEvent|data-icon|send['"]/);
});

test('the search bar shows where the focus is, in both colour modes', () => {
  assert.match(source, /\.search:focus-within\{outline:2px solid var\(--zeph-ink/);
  const forced = source.slice(source.indexOf('@media(forced-colors:active)'));
  assert.match(forced, /\.search:focus-within\{outline-color:Highlight\}/);
});
