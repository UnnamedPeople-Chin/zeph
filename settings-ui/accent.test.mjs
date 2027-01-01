// The accent colours: readable in both themes, and the same set everywhere.
import { readFileSync, readdirSync } from "node:fs";
import assert from "node:assert/strict";

const read = (p) => readFileSync(new URL(p, import.meta.url), "utf8");
let failures = 0;
function check(name, fn) {
  try { fn(); console.log("ok - " + name); } catch (e) { failures++; console.error("FAIL - " + name + "\n" + e.message); }
}

const css = read("./accent.css");
const rust = read("../src-tauri/src/settings.rs");
const names = JSON.parse(rust.match(/ACCENTS: \[&str; \d+\] = (\[[^\]]+\])/)[1]);

function luminance(hex) {
  const [r, g, b] = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255)
    .map((c) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4));
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}
function contrast(a, b) {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
}
function colours(selector) {
  const at = css.indexOf("\n" + selector + " {");
  assert.notEqual(at, -1, "no rule for " + selector);
  const rule = css.slice(at, css.indexOf("}", at));
  return { fill: rule.match(/--accent: (#\w{6})/)[1], text: rule.match(/--accent-text: (#\w{6})/)[1] };
}
const suffix = (name) => (name === names[0] ? "" : `[data-accent="${name}"]`);
const onAccent = css.match(/--on-accent: (#\w{6})/)[1];

// Page and card backgrounds the accent is drawn on.
const surfaces = { light: ["#edf2f9", "#ffffff", "#f5f8fc", "#f7f5f3"], dark: ["#0b1220", "#131e31", "#0f192a", "#1b2940", "#1d1f1f"] };

for (const name of names) {
  for (const [theme, root] of [["light", ":root"], ["dark", ':root[data-theme="dark"]']]) {
    check(`${name} is readable in the ${theme} theme`, () => {
      const { fill, text } = colours(root + suffix(name));
      assert.ok(contrast(fill, onAccent) >= 4.5, "text on a filled button");
      for (const surface of surfaces[theme]) {
        assert.ok(contrast(text, surface) >= 4.5, `text on ${surface}: ${contrast(text, surface).toFixed(2)}`);
        assert.ok(contrast(fill, surface) >= 3, `shape on ${surface}: ${contrast(fill, surface).toFixed(2)}`);
      }
    });
  }
  check(`${name}: following the system uses the same dark colours`, () => {
    const { fill, text } = colours(':root[data-theme="dark"]' + suffix(name));
    assert.ok(css.includes(`  :root${suffix(name)}:not([data-theme="light"]) { --accent: ${fill}; --accent-text: ${text}; }`));
  });
  check(`${name} is offered in Settings and known to the WhatsApp page`, () => {
    assert.ok(read("./index.html").includes(`id="accent_${name}"`));
    assert.match(read("../src-tauri/resources/integration.js"), new RegExp(`ACCENTS=\\{[^}]*\\b${name}:"#`));
  });
}

check("no page keeps its own accent colour", () => {
  for (const f of ["index", "lock", "preview", "shell"]) assert.ok(read(`./${f}.html`).includes('href="accent.css"'), f);
  for (const f of ["style.css", "lock.css", "preview.css", "dialog.css", "shell.html"]) {
    assert.doesNotMatch(read("./" + f), /#(06b6d4|0891b2|0e7490|22d3ee)|6, ?182, ?212|8, ?145, ?178/i, f);
  }
});

check("account colours: six, readable letters in both themes, kept in one place", () => {
  const sets = [...css.matchAll(/--t0-bg:[^}]*/g)].map(([set]) => [...set.matchAll(/--t(\d)-bg: (#\w{6}); --t\1-fg: (#\w{6});/g)]);
  const count = Number(read("../src-tauri/src/accounts.rs").match(/pub const COLOURS: u8 = (\d+);/)[1]);
  assert.equal(sets.length, 3, "light, dark from the system, dark as chosen");
  assert.equal(String(sets[1]), String(sets[2]), "the two dark sets are the same");
  sets.forEach((set, s) => {
    assert.deepEqual(set.map((r) => Number(r[1])), [...Array(count).keys()]);
    for (const [, i, bg, fg] of set) assert.ok(contrast(fg, bg) >= 4.5, `t${i} in set ${s}: ${contrast(fg, bg).toFixed(2)}`);
  });
  for (const f of ["shell.html", "style.css"]) assert.doesNotMatch(read("./" + f), /--t\d-(bg|fg):/, f);
  const names = read("./main.js").match(/function accountColours[\s\S]*?const names=\[([^\]]+)\]/)[1].split(",");
  assert.equal(names.length, count, "one swatch per account colour in Settings");
});

// WebKit before macOS 14.5 drops a colour written with light-dark(): the account
// menu was see-through there. It may only back up a --zeph- colour (look.js) or
// follow a plain value of the same property.
check("no colour depends on light-dark()", () => {
  const files = ["./", "../src-tauri/resources/"].flatMap((dir) => readdirSync(new URL(dir, import.meta.url))
    .filter((f) => /\.(css|html|js)$/.test(f) && !/^(mode|tray|popup)-menu\./.test(f)) // Windows only
    .map((f) => dir + f));
  assert.ok(files.length > 15, "found the pages");
  for (const f of files) {
    const left = read(f).replace(/var\(--zeph-\w+, ?light-dark\([^()]*\)\)/g, "")
      .replace(/(background|color):#\w+;\1:light-dark\([^()]*\)/g, "").match(/.{0,40}light-dark\(.{0,20}/);
    assert.equal(left, null, `${f}: ${left}`);
  }
});

check("glass backdrop keeps WCAG AA contrast over the top-left glow", () => {
  const glass = read("./glass.css");
  const cardDrop = Number(glass.match(/calc\(100% - (\d+)% \* var\(--glass/)[1]) / 100;
  const whiteA = Number(glass.match(/rgb\(255 255 255 \/ (\.\d+|\d+(?:\.\d+)?)\)/)[1]);
  const glowA = Number(glass.match(/var\(--accent\) calc\((\d+)% \* var\(--glass/)[1]) / 100;
  const parse = (h) => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16));
  const over = (fg, bg, a) => fg.map((v, i) => v * a + bg[i] * (1 - a));
  const hexOf = (rgb) => "#" + rgb.map((v) => Math.round(v).toString(16).padStart(2, "0")).join("");
  const bg = parse("#0d1119"), cardBase = parse("#1b2231"), white = [255, 255, 255];
  for (const name of names) {
    const { fill, text } = colours(':root[data-theme="dark"]' + suffix(name));
    for (const g of [0.6, 1.0]) {
      const glowBg = over(parse(fill), bg, glowA * g);
      const baseW = 1 - cardDrop * g, whiteW = 1 - baseW;
      const effA = baseW + whiteW * whiteA;
      const cardMix = [0, 1, 2].map((i) => (cardBase[i] * baseW + white[i] * whiteW * whiteA) / effA);
      const eff = hexOf(over(cardMix, glowBg, effA));
      assert.ok(contrast("#eef2fa", eff) >= 4.5, `${name} g=${g} fg`);
      assert.ok(contrast("#c4cde0", eff) >= 4.5, `${name} g=${g} dim`);
      assert.ok(contrast(text, eff) >= 4.5, `${name} g=${g} accent-text`);
      assert.ok(contrast("#ff8a8f", eff) >= 4.5, `${name} g=${g} danger`);
      assert.ok(contrast("#f0b44c", eff) >= 4.5, `${name} g=${g} warn`);
      assert.ok(contrast("#7482a0", eff) >= 3.0, `${name} g=${g} input-border`);
    }
  }
});

if (failures) { console.log(`\n${failures} accent test(s) failed`); process.exit(1); }
console.log("\nall accent tests passed");
