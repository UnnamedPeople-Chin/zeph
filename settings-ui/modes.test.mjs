// Run with: node settings-ui/modes.test.mjs
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { runInNewContext } from 'node:vm';

const read = (name) => readFileSync(new URL(name, import.meta.url), 'utf8');
const window = {}, said = new Set();
runInNewContext(read('modes.js'), { window, t: (s) => { said.add(s); return s; } });
const { icons, name, hint } = window.ZephModes;

const modes = ['normal', 'focus', 'work', 'personal'];
assert.deepEqual(Object.keys(icons), modes);
for (const lock of [true, false]) {
  for (const hasWork of [true, false]) {
    for (const mode of modes) assert.ok(name(mode) && hint(mode, { lock, hasWork }), `${mode} is explained`);
  }
}
// Work locks only with the app lock set up, and silences everything without a work account.
assert.match(hint('work', { lock: true, hasWork: true }), /bloqueia/);
assert.doesNotMatch(hint('work', { lock: false, hasWork: true }), /bloqueia/);
assert.match(hint('work', { lock: true, hasWork: false }), /Nenhuma conta/);

// Every text of the menu, in each of the four languages.
for (const m of (read('mode-menu.js') + read('tray-menu.js') + read('extensions-menu.js')).matchAll(/\bt\("([^"]+)"/g)) said.add(m[1]);
const translations = read('i18n.js').replaceAll('\r\n', '\n');
for (const s of said) {
  assert.equal(translations.split(`\n    ${JSON.stringify(s)}: "`).length - 1, 4, `translated: ${s}`);
}

// The bar and the menu share the icons and the names.
for (const page of ['shell.html', 'mode-menu.html', 'tray-menu.html', 'extensions-menu.html']) assert.match(read(page), /<script src="modes\.js">/);
console.log('modes: ok');
