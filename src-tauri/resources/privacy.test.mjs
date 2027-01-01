// Run with: node --test src-tauri/resources/privacy.test.mjs
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { runInNewContext } from 'node:vm';
import { test } from 'node:test';

const source = readFileSync(new URL('./privacy.js', import.meta.url), 'utf8');

// Minimal DOM: enough for privacy.js to build its style and panel.
function node(tag) {
  return {
    tag, children: [], attrs: {}, hidden: false, textContent: '', style: {}, offsetWidth: 360, offsetHeight: 320,
    setAttribute(k, v) { this.attrs[k] = String(v); if (k === 'hidden') this.hidden = true; },
    removeAttribute(k) { delete this.attrs[k]; },
    getAttribute(k) { return this.attrs[k]; },
    appendChild(c) { this.children.push(c); return c; },
    append(...c) { this.children.push(...c); },
    on: {},
    addEventListener(ev, fn) { this.on[ev] = fn; },
    focus() { node.focused = this; },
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
  const timers = { count: 0 };
  const window = { addEventListener(ev, fn) { listeners[ev] = fn; }, __WR_LANG: lang, innerWidth: 1280, innerHeight: 800, location: { origin: 'https://web.whatsapp.com' } };
  runInNewContext(source, {
    window, document,
    localStorage: { getItem: k => store.has(k) ? store.get(k) : null, setItem: (k, v) => store.set(k, v), removeItem: k => store.delete(k) },
    setTimeout: () => { timers.count += 1; return 0; }, clearTimeout() {}, console,
  });
  return { window, document, html, listeners, docListeners, store, timers };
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

test('every language of Zeph has its own words, an unknown one reads English', () => {
  const idH = harness({ lang: 'id' });
  idH.window.__zephPrivacy.toggle();
  assert.equal(idH.window.__zephPrivacy.mask('Alice', { body: 'hi' }).options.body, 'Pesan baru');

  const esH = harness({ lang: 'es' });
  esH.window.__zephPrivacy.toggle();
  assert.equal(esH.window.__zephPrivacy.mask('Alice', { body: 'hi' }).options.body, 'Mensaje nuevo');

  const frH = harness({ lang: 'fr' });
  frH.window.__zephPrivacy.toggle();
  assert.equal(frH.window.__zephPrivacy.mask('Alice', { body: 'hi' }).options.body, 'New message');
});

function opened(options) {
  const h = harness(options);
  h.document.body = node('body');
  h.docListeners.DOMContentLoaded();
  h.nodes = () => walk(h.html);
  h.panel = h.nodes().find((n) => n.attrs.role === 'dialog');
  return h;
}

test('no word is missing in any language', () => {
  for (const lang of ['pt-BR', 'en', 'es', 'ar', 'id']) {
    const h = opened({ lang });
    for (const n of h.nodes()) assert.ok(!/undefined/.test(n.textContent + (n.attrs['aria-label'] || '')), lang + ' ' + n.tag);
    assert.equal(h.panel.attrs.dir, lang === 'ar' ? 'rtl' : 'ltr');
  }
});

test('Esc closes the panel and does not reach WhatsApp, which would close the chat', () => {
  const h = opened();
  const seen = [];
  const esc = () => ({ key: 'Escape', preventDefault() { seen.push('prevented'); }, stopImmediatePropagation() { seen.push('stopped'); } });
  h.listeners.keydown(esc());
  assert.deepEqual(seen, [], 'a closed panel leaves Esc to WhatsApp');
  h.window.__zephPrivacy.panel(true);
  h.window.__zephPrivacy.panel(true);
  assert.equal(h.panel.hidden, false, 'asked for twice, still open');
  h.listeners.keydown(esc());
  assert.deepEqual(seen, ['prevented', 'stopped']);
  assert.equal(h.panel.hidden, true);
});

test('the panel stays open while the chats are used, and folds down to the main switch', () => {
  const h = opened();
  h.window.__zephPrivacy.panel();
  assert.equal(h.docListeners.pointerdown, undefined, 'a click on a chat must not close it');
  const fold = h.nodes().find((n) => n.attrs.class === 'close fold');
  assert.equal(fold.attrs['aria-label'], 'Collapse');
  fold.on.click();
  assert.equal(h.panel.attrs['data-folded'], 'true');
  assert.equal(fold.attrs['aria-label'], 'Expand');
  const top = h.panel.children.find((n) => n.attrs.class === 'top');
  assert.ok(walk(top).some((n) => n.attrs.role === 'switch'), 'the main switch is outside the part that folds');
  h.window.__zephPrivacy.panel();
  h.window.__zephPrivacy.panel();
  assert.equal(h.panel.attrs['data-folded'], 'false', 'opens whole again');
});

test('toggle tells the new state, for the other accounts', () => {
  const { window } = harness();
  assert.equal(window.__zephPrivacy.toggle(), true);
  assert.equal(window.__zephPrivacy.toggle(), false);
});

test('the switches follow a change made outside the panel', () => {
  const h = opened();
  const main = h.nodes().find((n) => n.attrs['aria-labelledby'] === 'zeph-blur-on');
  assert.equal(main.attrs['aria-checked'], 'false');
  h.window.__zephPrivacy.set(true);
  assert.equal(main.attrs['aria-checked'], 'true');
});

test('the amount shows only for what is blurred', () => {
  const h = opened();
  const row = h.nodes().find((n) => n.attrs.class === 'row' && walk(n).some((c) => c.attrs.id === 'zeph-blur-names'));
  const value = row.children.find((n) => n.attrs.class === 'value');
  const sw = row.children.find((n) => n.attrs.role === 'switch');
  assert.equal(value.hidden, true);
  sw.on.click();
  assert.equal(value.hidden, false);
  assert.equal(value.textContent, '8 px');
});

test('current WhatsApp hooks are among the blur targets', () => {
  const h = opened({ stored: { on: true, g: { chat: { on: true }, names: { on: true }, avatars: { on: true } } } });
  const css = h.document.head.children[0].textContent;
  for (const hook of ['msg-container', 'last-msg-status', 'cell-frame-sub-title', 'cell-frame-title', 'cell-frame-icon']) assert.ok(css.includes(hook), hook);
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

test('the panel header and amount rows pad logically, so RTL needs no override', () => {
  const h = opened();
  const css = h.nodes().find((n) => n.tag === 'style').textContent;
  assert.ok(css.includes('padding-inline:16px 10px'), 'header padding is logical');
  assert.ok(css.includes('padding-inline:38px 12px'), 'amount row padding is logical');
  assert.ok(!css.includes('[dir=rtl] .head{padding'), 'no physical RTL header override');
  assert.ok(!css.includes('[dir=rtl] .amt{padding'), 'no physical RTL amount override');
});

test('the panel can be moved from the keyboard, not only by dragging', () => {
  const h = opened();
  const head = h.nodes().find((n) => n.attrs.class === 'head');
  assert.equal(head.attrs.tabindex, '0', 'the header is reachable with Tab');
  assert.ok(head.attrs['aria-label'], 'the header says what the keys do');
  const key = (k, shiftKey = false) => ({ key: k, shiftKey, prevented: false, preventDefault() { this.prevented = true; } });
  const right = key('ArrowRight');
  head.on.keydown(right);
  assert.equal(right.prevented, true, 'the arrow key does not scroll the chat');
  assert.equal(h.panel.style.inset, '12px auto auto 28px');
  head.on.keydown(key('ArrowDown'));
  assert.equal(h.panel.style.inset, '28px auto auto 28px');
  head.on.keydown(key('ArrowLeft', true));
  assert.equal(h.panel.style.inset, '28px auto auto 12px', 'Shift takes a bigger step and stops at the edge');
  head.on.keydown(key('Tab'));
  assert.equal(h.panel.style.inset, '28px auto auto 12px', 'other keys leave the panel alone');
});

test('moving the mouse rearms the idle timer once, not once per pixel', () => {
  const h = harness({ stored: { on: true, idle: { on: true, secs: 60 } } });
  const before = h.timers.count;
  for (let i = 0; i < 20; i += 1) h.listeners.mousemove();
  assert.equal(h.timers.count - before, 1, 'twenty mousemove events in a row rearm once');
  const afterMoves = h.timers.count;
  h.listeners.mousedown();
  assert.equal(h.timers.count - afterMoves, 1, 'other input still rearms straight away');
});
