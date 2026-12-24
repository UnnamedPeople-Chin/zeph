// Run with: node --test src-tauri/resources/look.test.mjs
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { runInNewContext } from 'node:vm';
import { test } from 'node:test';

const read = (path) => readFileSync(new URL(path, import.meta.url), 'utf8');
const source = read('./look.js');

function page({ first, surface = '#161717', origin = 'https://web.whatsapp.com', rules = [], sheets = true }) {
  const state = { surface, timers: [], observers: [], props: {} };
  class CSSStyleSheet {
    text = '';
    replaceSync(text) { this.text = text; }
  }
  const root = { style: { setProperty: (k, v) => { state.props[k] = v; } }, matches: (s) => s === '.page' };
  const document = {
    documentElement: root, body: {}, readyState: 'complete', adoptedStyleSheets: [], addEventListener() {},
    styleSheets: [{ get cssRules() { throw new Error('another origin'); } }, { cssRules: rules }],
  };
  const window = { __zephLookFirst: first };
  runInNewContext(source, {
    window, document, CSSStyleSheet: sheets ? CSSStyleSheet : undefined, location: { origin },
    // WhatsApp's own value shows only while our sheet is empty.
    getComputedStyle: () => ({ getPropertyValue: () => (document.adoptedStyleSheets[0]?.text ? '#0b1220' : state.surface) }),
    MutationObserver: class { constructor(fn) { state.observers.push(fn); } observe() {} },
    matchMedia: () => ({ addEventListener() {} }),
    setTimeout: (fn) => state.timers.push(fn),
  });
  return {
    state, window,
    css: () => document.adoptedStyleSheets.map((s) => s.text).join(''),
    tick: () => state.timers.splice(0).forEach((fn) => fn()),
  };
}
const zeph = { accent: 'iris', page_colors: 'zeph', wordmark: 'whatsapp' };

test('the chat list width reaches chat-list.js with every change', () => {
  const p = page({ first: zeph }), got = [];
  p.window.__zephList = (width) => got.push(width);
  p.window.__zephLook({ ...zeph, chat_list: 320 });
  assert.deepEqual(got, [320]);
});

test('a dark page gets the night-blue surfaces and the accent', () => {
  const css = page({ first: zeph }).css();
  assert.match(css, /--WDS-surface-default:rgb\(11,18,32\)!important/);
  assert.match(css, /--WDS-surface-default-RGB:11,18,32!important/);
  assert.match(css, /--WDS-accent:rgb\(183,164,255\)/);
  // The unread badges and the ring of an unseen status.
  assert.match(css, /--WDS-persistent-always-branded:rgb\(183,164,255\)!important/);
  assert.match(css, /--status-ring-unread:var\(--WDS-accent\)!important/);
  assert.doesNotMatch(css, /wordmark/);
});

test('Glass lights WhatsApp\'s surfaces, which stay solid, and nothing else', () => {
  const rule = (selectorText, color) => ({ selectorText, style: { getPropertyValue: (n) => (n === 'background-color' ? color : '') } });
  const rules = [rule('.page1', 'var(--WDS-surface-default)'), rule('.wash', 'var(--WDS-background-elevated-wash-inset)'), rule('.bar1', 'var(--WDS-systems-chat-surface-tray)'),
    rule('.bubble', 'var(--WDS-systems-bubble-surface-incoming)'), rule('.page1::-webkit-scrollbar-track', 'var(--WDS-surface-default)'),
    { media: {}, cssRules: [rule('.print', 'var(--WDS-surface-default)')] }];
  const glass = { ...zeph, backdrop: 'glass', glass: 1 }, p = page({ first: glass, rules }), css = p.css();
  assert.match(css, /:where\(\.page1,\.wash\):where\(:not\(\[role=row\] \*\)\)\{background-image:radial-gradient\([^}]*rgba\(183,164,255,0\.240\)/);
  assert.match(css, /:where\(\.bar1\)[^{]*\{background-image:linear-gradient/);
  assert.match(css, /--WDS-surface-default:rgb\(13,17,25\)!important/);
  assert.doesNotMatch(css, /\.bubble|scrollbar|\.print/);
  // WhatsApp's page sits in a transform: light tied to the window would start over in every row and bar.
  assert.doesNotMatch(css, /background-attachment/);
  assert.match(css, /at 0 0,/);
  assert.match(css, /60vw 110vh/);
  // Rows show their list, except messages, and nothing else becomes see-through.
  const clear = css.match(/([^{}]*)\{background:none\}/)[1];
  assert.equal(clear.match(/:not\(#main \*\)\) :is\(/g).length, 2);
  assert.doesNotMatch(clear, /bar1/);
  p.window.__zephLook({ ...glass, backdrop: 'zeph' });
  assert.doesNotMatch(p.css(), /background-image/);
  p.window.__zephLook({ ...glass, page_colors: 'whatsapp' });
  assert.doesNotMatch(p.css(), /background-image/);
  p.state.surface = '#FFFFFF';
  p.window.__zephLook(glass);
  assert.doesNotMatch(p.css(), /background-image/);
});

test('a light page gets the light tones, also when the theme changes later', () => {
  const p = page({ first: zeph });
  p.state.surface = '#FFFFFF';
  p.state.observers.forEach((fn) => fn());
  p.tick();
  assert.match(p.css(), /--WDS-background-wash-inset:rgb\(237,242,249\)/);
  assert.doesNotMatch(p.css(), /11,18,32\)!important;--WDS-surface-default-RGB/);
});

test('it waits for WhatsApp\'s styles and changes nothing without them', () => {
  const p = page({ first: zeph, surface: '' });
  assert.equal(p.css(), '');
  p.state.surface = '#161717';
  p.tick();
  assert.match(p.css(), /--WDS-surface-default/);
});

test('original colours and the Zeph name can be combined, and undone', () => {
  const p = page({ first: zeph });
  p.window.__zephLook({ accent: 'iris', page_colors: 'whatsapp', wordmark: 'zeph' });
  assert.doesNotMatch(p.css(), /--WDS-surface-default:/);
  assert.match(p.css(), /content:"Zeph"/);
  assert.equal(p.state.props['--zeph-card'], '#232626');
  p.window.__zephLook(zeph);
  assert.match(p.css(), /--WDS-surface-default:/);
  assert.doesNotMatch(p.css(), /wordmark/);
});

test('the default chat theme is coloured too, a chosen one is not', () => {
  const rule = (selectorText, outgoing, accent, surface = '') => ({
    selectorText,
    style: { getPropertyValue: (n) => ({ '--WDS-systems-bubble-surface-outgoing': outgoing, '--WDS-accent': accent, '--WDS-surface-default': surface })[n] || '' },
  });
  const css = page({ first: zeph, rules: [
    rule('.default', '#144D37', '#21C063'), rule('.light', '#D9FDD3', '#1DAA61'), rule('.pink', '#6D1E3E', '#FF518B'),
    { cssRules: [rule('.page', '#144d37', '#21c063', '#161717')] }, rule('.other', '#144D37', '#21C063', '#0A1014'),
  ] }).css();
  assert.ok(css.startsWith(':root,.default,.page{'), css.slice(0, 80));
});

test("a status opens on the theme's dark, also from a light page", () => {
  for (const [backdrop, rgb] of [['zeph', '11,18,32'], ['graphite', '0,0,0']]) {
    for (const surface of ['#161717', '#FFFFFF']) {
      const css = page({ first: { ...zeph, backdrop }, surface }).css();
      const rule = css.match(/\[data-animate-status-viewer\][^{]*\{([^}]*)\}/);
      assert.equal(rule?.[1], `--WDS-surface-elevated-emphasized:rgb(${rgb})!important;`, `${backdrop} ${surface}`);
    }
  }
  assert.doesNotMatch(page({ first: { ...zeph, page_colors: 'whatsapp' } }).css(), /status-viewer/);
});

test('an own name cannot break out of the style, an empty one shows WhatsApp', () => {
  const css = (wordmark_text) => page({ first: { ...zeph, wordmark: 'custom', wordmark_text } }).css();
  assert.match(css('Ruang Kerja'), /content:"Ruang Kerja"/);
  assert.match(css('a"}*{x:y} é🔥'), /content:"a\\22 \\7d \\2a \\7b x\\3a y\\7d  \\e9 \\1f525 "/);
  assert.doesNotMatch(css(''), /wordmark/);
});

test('other sites are left alone', () => {
  assert.equal(page({ first: zeph, origin: 'https://example.com' }).window.__zephLook, undefined);
});

test('the panels Zeph draws on the page wear the colours of its own pages', () => {
  const css = readFileSync(new URL('../../settings-ui/accent.css', import.meta.url), 'utf8');
  const base = readFileSync(new URL('../../settings-ui/style.css', import.meta.url), 'utf8');
  const token = (rule, name) => rule.match(new RegExp(`--${name}: (#[0-9a-f]{6})`))[1];
  const rules = {
    zeph: base.slice(base.indexOf(':root[data-theme="dark"] {')),
    ...Object.fromEntries(['abyss', 'graphite', 'pixel', 'glass'].map((b) => [b, css.match(new RegExp(`^:root\\[data-theme="dark"\\]\\[data-backdrop="${b}"\\] \\{.*$`, 'm'))[0]])),
  };
  for (const [backdrop, rule] of Object.entries(rules)) {
    const { state } = page({ first: { accent: 'iris', backdrop } });
    for (const [ours, theirs] of [['card', 'card'], ['hover', 'hover'], ['line', 'border'], ['off', 'switch-off'], ['fg', 'fg'], ['dim', 'dim']])
      assert.equal(state.props['--zeph-' + ours], token(rule, theirs), backdrop + ' ' + ours);
    assert.equal(state.props['--zeph-fill'], '#b7a4ff');
    assert.equal(state.props['--zeph-radius'], backdrop === 'pixel' ? '0px' : '14px');
    // Only Glass lets a panel show what is behind it, and never less than 80% solid.
    assert.equal(state.props['--zeph-blur'] === 'none', backdrop !== 'glass', backdrop);
    if (backdrop === 'glass') {
      for (const [glass, alpha] of [[0.2, '0.96'], [1, '0.80']]) {
        const { state: s } = page({ first: { accent: 'iris', backdrop, glass } });
        assert.equal(s.props['--zeph-panel'], `rgba(27,34,49,${alpha})`);
      }
    } else assert.equal(state.props['--zeph-panel'], state.props['--zeph-card'], backdrop);
  }
  const light = page({ surface: '#ffffff', first: { accent: 'iris' } });
  assert.equal(light.state.props['--zeph-scheme'], 'light');
  assert.equal(light.state.props['--zeph-card'], '#ffffff');
  assert.equal(light.state.props['--zeph-ink'], '#5a3fc0');
});

test('an engine that cannot take the style still gets the panels\' colours', () => {
  const p = page({ first: { accent: 'iris' }, sheets: false });
  assert.equal(p.css(), '');
  for (const name of ['card', 'fg', 'dim', 'fill']) assert.match(p.state.props['--zeph-' + name] || '', /^#[0-9a-f]{6}$/, name);
});

test('the accents are those of accent.css', () => {
  const css = read('../../settings-ui/accent.css');
  for (const [, name, dark, light, text] of source.matchAll(/(\w+): \["(#\w+)", "(#\w+)", "(#\w+)"\]/g)) {
    const suffix = name === 'breeze' ? '' : `[data-accent="${name}"]`;
    assert.ok(css.includes(`:root${suffix} { --accent: ${light}; --accent-text: ${text};`), name);
    assert.ok(css.includes(`:root[data-theme="dark"]${suffix} { --accent: ${dark};`), name);
  }
});

test('text stays readable on every coloured surface', () => {
  const lum = (c) => c.map((v) => ((v /= 255) <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4)).reduce((s, v, i) => s + v * [0.2126, 0.7152, 0.0722][i], 0);
  const ratio = (a, b) => { const [x, y] = [lum(a), lum(b)].sort((m, n) => n - m); return (x + 0.05) / (y + 0.05); };
  for (const surface of ['#161717', '#FFFFFF']) {
    const text = surface === '#161717' ? [250, 250, 250] : [10, 10, 10];
    for (const accent of ['breeze', 'ember', 'iris', 'moss']) {
      const css = page({ first: { ...zeph, accent }, surface }).css();
      const value = (n) => css.match(new RegExp(`--WDS-${n}-RGB:([\\d,]+)`))[1].split(',').map(Number);
      const at = `${accent} on ${surface}`;
      assert.ok(ratio(text, value('systems-bubble-surface-outgoing')) >= 7, `own message, ${at}`);
      assert.ok(ratio(value('accent-emphasized'), value('accent-deemphasized')) >= 4.5, `selected filter, ${at}`);
      assert.ok(ratio(value('content-on-accent'), value('accent')) >= 4.5, `button, ${at}`);
      assert.ok(ratio(value('content-on-accent'), value('persistent-always-branded')) >= 4.5, `unread badge, ${at}`);
      assert.ok(ratio(value('content-action-emphasized'), value('surface-emphasized')) >= 4.5, `link, ${at}`);
    }
  }
});
