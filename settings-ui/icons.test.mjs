// Run: node settings-ui/icons.test.mjs
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import assert from "node:assert/strict";

const { PATHS } = createRequire(import.meta.url)("./icons.js");
const html = readFileSync(new URL("index.html", import.meta.url), "utf8");
const used = [...html.matchAll(/data-icon="([^"]*)"/g)].map((m) => m[1]);

// An unknown name would stop panel.js, and with it the whole settings page.
assert.deepEqual(used.filter((name) => !(name in PATHS)), [], "data-icon names without a drawing");
assert.deepEqual(Object.keys(PATHS).filter((name) => !used.includes(name)), [], "drawings nothing uses");

// Every setting has an icon, or belongs to the row above it.
const bare = [...html.matchAll(/<(?:label|div) class="row(?: [^"]*)?"[^>]*>/g)].map((m) => m[0])
  .filter((tag) => !tag.includes("data-icon=") && !/class="row sub\b/.test(tag));
assert.deepEqual(bare, [], "rows without an icon");

// The About page's logo vanished in 1.2.1 with the script that drew it, and
// nothing complained: what a script takes from another must exist.
const scripts = [...html.matchAll(/<script src="([^"]+)"/g)].map((m) => readFileSync(new URL(m[1], import.meta.url), "utf8")).join("\n");
const taken = [...new Set([...scripts.matchAll(/\bZeph[A-Z]\w*(?=[.(])|(?<=window\.)Zeph[A-Z]\w*/g)].map((m) => m[0]))];
assert.ok(taken.length, "found shared functions");
assert.deepEqual(taken.filter((name) => !new RegExp(`\\.${name} ?= ?`).test(scripts)), [], "used but not defined on the Settings page");

for (const [name, d] of Object.entries(PATHS)) assert.match(d, /^M[\dMmLlHhVvCcSsAaZz .,-]+$/, name);
console.log("icons: ok");
