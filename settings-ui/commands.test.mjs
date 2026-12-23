// Run with: node --test settings-ui/commands.test.mjs
// Each page of Zeph may call only the commands its capability file lists. One that
// is missing there fails only when a person presses the button that needs it.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

const read = (path) => readFileSync(new URL(path, import.meta.url), "utf8");
const commands = new Set([...read("../src-tauri/build.rs").matchAll(/"([a-z]+(?:_[a-z]+)*)",/g)].map((m) => m[1]));
const pages = { index: "settings", lock: "lock", shell: "shell", "mode-menu": "mode-menu", "tray-menu": "mode-menu", "extensions-menu": "mode-menu", preview: "preview" };

for (const [page, capability] of Object.entries(pages)) {
  test(`${page}.html may call every command its scripts use`, () => {
    const allowed = new Set(JSON.parse(read(`../src-tauri/capabilities/${capability}.json`)).permissions
      .map((p) => String(p).replace(/^allow-/, "").replaceAll("-", "_")));
    const html = read(`${page}.html`);
    const scripts = [...html.matchAll(/<script[^>]*\ssrc="([^"]+)"/g)].map((m) => read(m[1])).join("\n") + html;
    const called = [...scripts.matchAll(/\binvoke\(([^,)]*)/g)].flatMap((m) => [...m[1].matchAll(/"([a-z_]+)"/g)].map((x) => x[1]));
    assert.ok(called.length, "found no command: has the way pages call them changed?");
    assert.deepEqual(called.filter((c) => !commands.has(c)), [], "not registered in build.rs");
    assert.deepEqual([...new Set(called)].filter((c) => !allowed.has(c)), [], `not allowed in ${capability}.json`);
  });
}
