// Run with: node --test src-tauri/resources/privacy.test.mjs
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { runInNewContext } from 'node:vm';
import { test } from 'node:test';

const source = readFileSync(new URL('./privacy.js', import.meta.url), 'utf8');

// Minimal DOM: enough for privacy.js to build its style and panel.
function node(tag) {
  return {
    tag, children: [], attrs: {}, hidden: false, textContent: '', style: {},
    setAttribute(k, v) { this.attrs[k] = String(v); if (k === 'hidden') this.hidden = true; },
    removeAttribute(k) { delete this.attrs[k]; },
    getAttribute(k) { return this.attrs[k]; },
    appendChild(c) { this.children.push(c); return c; },
    append(...c) { this.children.push(...c); },
    addEventListener() {},
    attachShadow() { this._shadow = node('#shadow'); return this._shadow; },
  };
}

function harness({ stored = null, storedKey = 'zeph.privacy.v2', documentElement = true, lang = 'en' } = {}) {
  const listeners = {}, docListeners = {};
  const store = new Map(stored ? [[storedKey, JSON.stringify(stored)]] : []);
  const html = node('html');
  const document = {
    documentElement: documentElement ? html : null,
    body: null, head: node('head'),
    createElement: node,
    addEventListener(ev, fn) { docListeners[ev] = fn; },
  };
  const window = { addEventListener(ev, fn) { listeners[ev] = fn; }, __WR_LANG: lang, location: { origin: 'https://web.whatsapp.com' } };
  runInNewContext(source, {
    window, document,
    localStorage: { getItem: k => store.has(k) ? store.get(k) : null, setItem: (k, v) => store.set(k, v), removeItem: k => store.delete(k) },
    setTimeout: () => 0, clearTimeout() {}, console,
  });
  return { window, document, html, listeners, docListeners, store };
}

function walk(root, out = []) {
  out.push(root);
  for (const c of root.children || []) walk(c, out);
  if (root._shadow) walk(root._shadow, out);
  return out;
}

test('mask leaves notifications alone while the blur is off', () => {
  const { window } = harness();
  const r = window.__zephPrivacy.mask('Alice', { body: 'hi', icon: 'x' });
  assert.equal(JSON.stringify(r), JSON.stringify({ title: 'Alice', options: { body: 'hi', icon: 'x' } }));
});

test('mask hides sender, text and photo while the blur is on', () => {
  const { window } = harness();
  window.__zephPrivacy.toggle();
  const r = window.__zephPrivacy.mask('Alice', { body: 'hi', icon: 'x', tag: 't' });
  assert.equal(r.title, 'WhatsApp');
  assert.equal(r.options.body, 'New message');
  assert.equal(r.options.icon, undefined);
  assert.equal(r.options.tag, 't');
});

test('init still runs when the script starts before <html> exists (WebView2)', () => {
  const { docListeners, document, html } = harness({ documentElement: false, stored: { on: true } });
  assert.equal(typeof docListeners.DOMContentLoaded, 'function');
  document.documentElement = html; document.body = node('body');
  assert.doesNotThrow(() => docListeners.DOMContentLoaded());
});

test('non-Portuguese languages localize Indonesian and fall back to English, never Portuguese', () => {
  const idH = harness({ lang: 'id' });
  idH.window.__zephPrivacy.toggle();
  assert.equal(idH.window.__zephPrivacy.mask('Alice', { body: 'hi' }).options.body, 'Pesan baru');

  const esH = harness({ lang: 'es' });
  esH.window.__zephPrivacy.toggle();
  assert.equal(esH.window.__zephPrivacy.mask('Alice', { body: 'hi' }).options.body, 'New message');
});

test('privacy panel switches, sliders, and close button have accessible names', () => {
  const { docListeners, document, html } = harness({ lang: 'id' });
  document.body = node('body');
  docListeners.DOMContentLoaded();
  const nodes = walk(html);
  const ids = new Set(nodes.map(n => n.attrs.id).filter(Boolean));
  const switches = nodes.filter(n => n.attrs.role === 'switch');
  assert.ok(switches.length >= 10, 'expected switches to be rendered');
  for (const sw of switches) {
    assert.ok(sw.attrs['aria-labelledby'] && ids.has(sw.attrs['aria-labelledby']), 'switch missing matching aria-labelledby');
  }
  const sliders = nodes.filter(n => n.tag === 'input' && n.attrs.type === 'range');
  assert.ok(sliders.length >= 7, 'expected range sliders');
  for (const r of sliders) {
    assert.ok(r.attrs['aria-label'] && r.attrs['aria-label'].length > 0, 'slider missing aria-label');
  }
  const closeBtn = nodes.find(n => n.attrs.class === 'close');
  assert.ok(closeBtn && closeBtn.attrs['aria-label'] === 'Tutup', 'close button missing localized aria-label');
});

test('a mode sets the blur on or off and a repeat changes nothing', () => {
  const { window } = harness();
  const p = window.__zephPrivacy;
  p.set(true);
  assert.equal(p.mask('Alice', { body: 'hi' }).title, 'WhatsApp');
  p.set(true);
  assert.equal(p.mask('Alice', { body: 'hi' }).title, 'WhatsApp', 'set(true) twice must not flip it off');
  p.set(false);
  assert.equal(p.mask('Alice', { body: 'hi' }).title, 'Alice');
});

test('blur settings saved under the old whatRust key move to the new key', () => {
  const { window, store } = harness({ stored: { on: true }, storedKey: 'whatrust.privacy.v2' });
  assert.equal(window.__zephPrivacy.mask('Alice', { body: 'hi' }).title, 'WhatsApp', 'the saved blur is still on');
  assert.ok(store.has('zeph.privacy.v2'));
  assert.ok(!store.has('whatrust.privacy.v2'));
});

test('saved blur settings load from the current key', () => {
  const { window } = harness({ stored: { on: true } });
  assert.equal(window.__zephPrivacy.mask('Alice', { body: 'hi' }).title, 'WhatsApp');
});
