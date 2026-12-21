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

for (const [name, d] of Object.entries(PATHS)) assert.match(d, /^M[\dMmLlHhVvCcSsAaZz .,-]+$/, name);
console.log("icons: ok");
