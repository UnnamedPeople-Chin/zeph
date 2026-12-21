// Animations: one source of durations, and the same choices everywhere.
import { readFileSync } from "node:fs";
import assert from "node:assert/strict";

const read = (p) => readFileSync(new URL(p, import.meta.url), "utf8");
let failures = 0;
function check(name, fn) {
  try { fn(); console.log("ok - " + name); } catch (e) { failures++; console.error("FAIL - " + name + "\n" + e.message); }
}
const css = read("./motion.css");
const choices = JSON.parse(read("../src-tauri/src/settings.rs").match(/MOTIONS: \[&str; \d+\] = (\[[^\]]+\])/)[1]);
// The values a rule sets, as { "--motion-move": "0ms", ... }.
function rule(selector) {
  const at = css.indexOf(selector + " {");
  assert.notEqual(at, -1, "no rule for " + selector);
  return Object.fromEntries([...css.slice(at, css.indexOf("}", at)).matchAll(/(--motion-[a-z]+): ([^;]+);/g)].map((m) => [m[1], m[2]]));
}

check("Settings offers the choices the app knows", () => {
  const select = read("./index.html").match(/<select id="motion">([\s\S]*?)<\/select>/)[1];
  assert.deepEqual([...select.matchAll(/value="(\w+)"/g)].map((m) => m[1]), choices);
  assert.ok(read("./main.js").includes("const MOTIONS = " + JSON.stringify(choices).replaceAll(",", ", ")));
});
check("reduced stops movement but keeps fades, for the system setting too", () => {
  const reduced = rule(':root[data-motion="reduced"]');
  assert.deepEqual(reduced, { "--motion-move": "0ms", "--motion-shake": "0ms", "--motion-press": "1", "--motion-zoom": "1", "--motion-rise": "0px", "--motion-loop": "0ms", "--motion-dash": "1" });
  assert.deepEqual(rule(':root:not([data-motion="full"], [data-motion="off"])'), reduced);
});
check("off removes every duration", () => {
  const off = rule(':root[data-motion="off"]');
  const timed = Object.entries(rule(":root")).filter(([, v]) => v.endsWith("ms")).map(([k]) => k);
  for (const name of timed) assert.equal(off[name], "0ms", name);
});
check("pages take every duration from motion.css", () => {
  for (const f of ["index", "lock", "preview", "shell"]) assert.ok(read(`./${f}.html`).includes('href="motion.css"'), f);
  for (const f of ["style.css", "lock.css", "preview.css", "dialog.css", "shell.html"]) {
    const text = read("./" + f);
    assert.doesNotMatch(text, /prefers-reduced-motion/, f);
    for (const [line] of text.matchAll(/\b(?:transition|animation):[^;}]+/g)) assert.doesNotMatch(line, /[\d.]+m?s\b/, f + ": " + line);
  }
});

if (failures) { console.log(`\n${failures} motion test(s) failed`); process.exit(1); }
console.log("\nall motion tests passed");
