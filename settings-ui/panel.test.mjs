// Zero-dependency behavioral tests for settings-ui/panel.js + main.js
// automatic saving, and the proxy fields that wait for Apply.
// Run: node settings-ui/panel.test.mjs
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import vm from "node:vm";
import assert from "node:assert/strict";

const here = dirname(fileURLToPath(import.meta.url));
const require = createRequire(import.meta.url);
const realI18n = require("./i18n.js");
const hotkeySrc = readFileSync(join(here, "hotkey.js"), "utf8").replace(/\r\n/g, "\n");
const mainSrc = readFileSync(join(here, "main.js"), "utf8").replace(/\r\n/g, "\n");
const panelSrc = readFileSync(join(here, "panel.js"), "utf8").replace(/\r\n/g, "\n");

const flush = () => new Promise((r) => setTimeout(r, 0));

function createHarness(opts = {}) {
  const winListeners = new Map();
  const docListeners = new Map();
  const elements = new Map();
  const intervals = [];
  const timeouts = [];
  const invokeCalls = [];
  const confirmCalls = [];

  let currentLang = opts.initialLang || "en";
  let storedSettings = {
    platform: "windows",
    language: currentLang,
    zoom: 1,
    theme: "system",
    title_bar: "auto",
    rendering: "auto",
    close_to_tray: true,
    start_minimized: false,
    autostart: false,
    notifications: true,
    notification_sound: true,
    suppress_web_notification_sounds: false,
    hotkey_enabled: true,
    hotkey: "CmdOrCtrl+Shift+W",
    blur_hotkey_enabled: true,
    blur_hotkey: "CmdOrCtrl+Shift+B",
    menu_bar_icon: true,
    menubar_only: false,
    menubar_supported: false,
    hide_dock_icon: false,
    notify_when_focused: false,
    notify_active_chat: false,
    notify_when_locked: false,
    respect_muted: true,
    quiet_hours: false,
    quiet_start: "22:00",
    quiet_end: "08:00",
    single_window: false,
    single_window_supported: false,
    single_window_active: false,
    auto_update_check: true,
    auto_update_install: false,
    hide_app_banner: false,
    page_overlays: true,
    nav_style: "minimal",
    show_unread_counts: true,
    show_profile_picker: false,
    sleep_idle_hours: 0,
    download_dir: null,
    custom_icon: false,
    proxy_mode: "off",
    proxy_host: "",
    proxy_port: 0,
    proxy_supported: true,
    proxy_in_use: "",
    ...opts.settings,
  };

  function translateText(s) {
    const key = realI18n.norm(s);
    const table = { en: realI18n.EN, es: realI18n.ES, ar: realI18n.AR, id: realI18n.ID }[currentLang];
    if (!table) return s;
    if (Object.prototype.hasOwnProperty.call(table, key)) return table[key];
    if (Object.prototype.hasOwnProperty.call(realI18n.EN, key)) return realI18n.EN[key];
    return s;
  }

  function addListener(map, type, fn) {
    if (!map.has(type)) map.set(type, []);
    map.get(type).push(fn);
  }
  function dispatchMap(map, event) {
    const list = map.get(event.type) || [];
    for (const fn of [...list]) fn.call(null, event);
  }

  class FakeEl {
    constructor(id, tag = "DIV") {
      this.id = id;
      this.tagName = tag;
      this.listeners = new Map();
      this.children = [];
      this.options = [];
      this.dataset = {};
      this.hidden = false;
      this.disabled = false;
      this.checked = false;
      this._value = "";
      this._textContent = "";
      this.title = "";
      this.scrollTop = 0;
      this.focus = () => {};
      this.parent = null;
      this.classList = { add() {}, remove() {}, toggle() {} };
    }
    get value() { return this._value; }
    set value(v) { this._value = String(v); }
    get textContent() { return this._textContent; }
    set textContent(v) {
      // Simulate i18n.js MutationObserver translating text written to the DOM.
      this._textContent = this.id === "note" ? translateText(String(v)) : String(v);
    }
    addEventListener(type, fn) { addListener(this.listeners, type, fn); }
    dispatchEvent(event) {
      if (!event.target) event.target = this;
      dispatchMap(this.listeners, event);
      if (this.parent) this.parent.dispatchEvent(event);
    }
    appendChild(c) { c.parent = this; this.children.push(c); return c; }
    append(...nodes) { for (const n of nodes) this.appendChild(n); }
    replaceChildren() { this.children = []; }
    insertBefore(node, ref) {
      const idx = ref ? this.options.indexOf(ref) : -1;
      if (idx >= 0) this.options.splice(idx, 0, node);
      else this.options.push(node);
    }
    remove() {}
    setAttribute() {}
    closest() {
      const lbl = new FakeEl("", "LABEL");
      const title = new FakeEl("", "SPAN");
      const sub = new FakeEl("", "SPAN");
      lbl.querySelector = (sel) => (sel === ".row-title" ? title : sub);
      return lbl;
    }
    querySelector() { return null; }
  }

  const prefsEl = new FakeEl("prefs", "MAIN");
  const getEl = (id) => {
    if (!elements.has(id)) {
      const el = new FakeEl(id);
      if (["close_to_tray", "language", "zoom", "theme", "motion", "page_colors", "wordmark", "wordmark_text", "nav_style_minimal", "nav_style_top", "nav_style_rail", "title_bar", "rendering", "sleep_idle_hours", "quiet_hours", "quiet_start", "quiet_end", "proxy_mode", "proxy_host", "proxy_port", "hotkey", "blur_hotkey", "auto_update_check", "auto_update_install", "startup_account", "lock_pw1", "lock_on_launch", "idle_min", "accent_breeze", "accent_ember"].includes(id)) {
        el.parent = prefsEl;
      }
      if (id === "zoom") {
        const opt = new FakeEl("", "OPTION");
        opt.value = "1";
        el.options.push(opt);
      }
      elements.set(id, el);
    }
    return elements.get(id);
  };

  const ctx = {
    Event: class Event {
      constructor(type, init = {}) {
        this.type = type;
        this.bubbles = !!init.bubbles;
        this.defaultPrevented = false;
        this.target = null;
      }
      preventDefault() { this.defaultPrevented = true; }
    },
    navigator: { platform: "Win32", userAgent: "Windows" },
    location: { hash: "" },
    history: { replaceState() {} },
    setTimeout: (fn, ms) => {
      const id = setTimeout(fn, opts.fastTimers ? 0 : ms);
      timeouts.push(id);
      return id;
    },
    clearTimeout,
    setInterval: (fn, ms) => {
      const id = { fn, ms };
      intervals.push(id);
      return id;
    },
    clearInterval: () => {},
    I18n: {
      lang: () => currentLang,
      locale: () => (currentLang === "id" ? "id" : currentLang),
      setLang: (next) => { currentLang = next; },
    },
    t: (s, args) => {
      let out = translateText(s);
      if (args) {
        for (let i = 0; i < args.length; i++) out = out.split("{" + i + "}").join(String(args[i]));
      }
      return out;
    },
    Dlg: {
      confirm: async (message, o) => {
        confirmCalls.push({ message, opts: o });
        return opts.confirmResult ?? false;
      },
      alert: async () => {},
      prompt: async () => null,
    },
    __TAURI__: {
      core: {
        invoke: async (cmd, payload) => {
          invokeCalls.push({ cmd, payload });
          if (cmd === "get_settings") return { ...storedSettings };
          if (cmd === "set_settings") {
            if (opts.onSetSettings) return await opts.onSetSettings(payload.settings, storedSettings);
            storedSettings = { ...payload.settings };
            return opts.saveWarning ?? null;
          }
          if (cmd === "choose_app_icon") return opts.pickedIcon ?? false;
          if (cmd === "reset_app_icon") { storedSettings.custom_icon = false; return null; }
          if (cmd === "list_accounts") return [];
          if (cmd === "get_lock_status") return { enabled: false };
          if (cmd === "notification_diagnostics") return { accounts: [], adapters: {}, recent: [], native: {}, recording: true, version: "0.7.1" };
          return null;
        },
      },
    },
    document: {
      readyState: "complete",
      hidden: true,
      activeElement: null,
      documentElement: { lang: currentLang, dir: "ltr", dataset: {}, style: { setProperty() {} } },
      getElementById: getEl,
      querySelector: (sel) => (sel === ".prefs" ? prefsEl : null),
      querySelectorAll: () => [],
      createElement: (tag) => new FakeEl("", tag.toUpperCase()),
      createElementNS: () => new FakeEl("", "SVG"),
      addEventListener: (type, fn) => addListener(docListeners, type, fn),
    },
    addEventListener: (type, fn) => addListener(winListeners, type, fn),
    removeEventListener: () => {},
    dispatchEvent: (ev) => dispatchMap(winListeners, ev),
  };
  ctx.window = ctx;
  ctx.globalThis = ctx;

  vm.createContext(ctx);
  vm.runInContext(hotkeySrc, ctx);
  vm.runInContext(mainSrc, ctx);
  dispatchMap(winListeners, new ctx.Event("DOMContentLoaded"));
  vm.runInContext(panelSrc, ctx);

  return {
    ctx,
    getEl,
    invokeCalls,
    confirmCalls,
    cleanup: () => { for (const id of timeouts) clearTimeout(id); },
    async fireInput(id, value) {
      const el = getEl(id);
      if (value !== undefined) el.value = value;
      el.dispatchEvent(new ctx.Event("input", { bubbles: true }));
    },
    async changeControl(id, value) {
      const el = getEl(id);
      if (typeof value === "boolean") el.checked = value;
      else if (value !== undefined) el.value = value;
      el.dispatchEvent(new ctx.Event("input", { bubbles: true }));
      el.dispatchEvent(new ctx.Event("change", { bubbles: true }));
      await flush();
    },
    async click(id) {
      getEl(id).dispatchEvent(new ctx.Event("click"));
      await flush();
    },
    stored: () => storedSettings,
    saves: () => invokeCalls.filter((c) => c.cmd === "set_settings"),
    closed: () => invokeCalls.some((c) => c.cmd === "close_app_panel"),
    async clickBack() {
      await getEl("back-to-chat").onclick();
    },
  };
}

let failures = 0;
async function check(name, fn) {
  try {
    await fn();
    console.log("  ok  " + name);
  } catch (e) {
    failures++;
    console.error("  FAIL " + name + "\n       " + (e && e.stack ? e.stack : e));
  }
}

async function scenario(name, opts, fn) {
  await check(name, async () => {
    const h = createHarness({ initialLang: "en", ...opts });
    try {
      await flush();
      await fn(h);
    } finally {
      h.cleanup();
    }
  });
}

for (const lang of ["id", "es", "ar", "en", "pt-BR"]) {
  await scenario(`changing the language to ${lang} saves it and Back does not prompt`, {}, async (h) => {
    await h.changeControl("language", lang);
    assert.equal(h.stored().language, lang);
    await h.clickBack();
    assert.equal(h.confirmCalls.length, 0);
    assert.ok(h.closed());
  });
}

await scenario("a switch saves as soon as it changes", {}, async (h) => {
  await h.changeControl("close_to_tray", false);
  assert.equal(h.saves().length, 1);
  assert.equal(h.stored().close_to_tray, false);
  await h.clickBack();
  assert.equal(h.confirmCalls.length, 0);
  assert.ok(h.closed());
});

await scenario("a save with a warning shows it and does not block Back", { saveWarning: "restart needed" }, async (h) => {
  await h.changeControl("close_to_tray", false);
  assert.equal(h.getEl("note").dataset.tone, "warn");
  await h.clickBack();
  assert.ok(h.closed());
});

await scenario("a refused change goes back to the stored value and shows the error", {
  onSetSettings: async () => { throw new Error("disk full"); },
}, async (h) => {
  await h.changeControl("close_to_tray", false);
  assert.equal(h.getEl("close_to_tray").checked, true);
  assert.equal(h.getEl("note").dataset.tone, "error");
  await h.clickBack();
  assert.ok(h.closed(), "an old failure must not trap the user in settings");
});

let running = 0, overlapped = false;
await scenario("quick changes are saved one after another and none is lost", {
  onSetSettings: async (next, stored) => {
    overlapped = overlapped || running > 0;
    running++;
    await new Promise((r) => setTimeout(r, 5));
    Object.assign(stored, next);
    running--;
    return null;
  },
}, async (h) => {
  h.changeControl("close_to_tray", false);
  h.changeControl("nav_style_rail", true);
  h.changeControl("zoom", "1");
  await h.clickBack();
  assert.equal(overlapped, false);
  assert.equal(h.saves().length, 3);
  assert.equal(h.stored().close_to_tray, false);
  assert.equal(h.stored().nav_style, "rail");
  assert.ok(h.closed(), "Back waits for the saves");
});

await scenario("an edit still in a focused field is saved by Back", {}, async (h) => {
  const field = h.getEl("hotkey");
  field.value = "Ctrl+Shift+Z";
  field.blur = () => field.dispatchEvent(new h.ctx.Event("change"));
  h.ctx.document.activeElement = field;
  await h.clickBack();
  assert.match(h.stored().hotkey, /Shift\+Z$/);
  assert.ok(h.closed());
});

await scenario("proxy fields wait for Apply, also while other settings save", {}, async (h) => {
  await h.changeControl("proxy_mode", "socks5");
  await h.fireInput("proxy_host", "10.0.0.1");
  assert.equal(h.saves().length, 0);
  assert.equal(h.getEl("proxy_actions").hidden, false);
  await h.changeControl("close_to_tray", false);
  assert.equal(h.stored().proxy_mode, "off");
  assert.equal(h.getEl("proxy_host").value, "10.0.0.1", "the draft survives another save");
  await h.clickBack();
  assert.equal(h.confirmCalls.length, 1);
  assert.ok(!h.closed());
  await h.fireInput("proxy_port", "1080");
  await h.click("proxy_apply");
  assert.equal(h.stored().proxy_host, "10.0.0.1");
  assert.equal(h.stored().proxy_port, 1080);
  assert.equal(h.getEl("proxy_actions").hidden, true);
  await h.clickBack();
  assert.equal(h.confirmCalls.length, 1);
  assert.ok(h.closed());
});

await scenario("a refused proxy stays in its fields to be corrected", {
  onSetSettings: async () => { throw new Error("invalid proxy"); },
}, async (h) => {
  await h.changeControl("proxy_mode", "http");
  await h.fireInput("proxy_port", "bad");
  await h.click("proxy_apply");
  assert.equal(h.getEl("proxy_port").value, "bad");
  assert.equal(h.getEl("note").dataset.tone, "error");
  await h.clickBack();
  assert.equal(h.confirmCalls.length, 1);
  assert.ok(!h.closed());
});

await scenario("discarding proxy edits restores the stored proxy", {}, async (h) => {
  await h.changeControl("proxy_mode", "http");
  await h.click("proxy_discard");
  assert.equal(h.getEl("proxy_mode").value, "off");
  await h.clickBack();
  assert.equal(h.confirmCalls.length, 0);
});

await scenario("controls with their own command do not save the settings", {}, async (h) => {
  for (const [id, value] of [["startup_account", "acct-1"], ["lock_pw1", "secret123"], ["lock_on_launch", true], ["idle_min", "5"]]) {
    await h.changeControl(id, value);
  }
  assert.equal(h.saves().length, 0);
  await h.clickBack();
  assert.equal(h.confirmCalls.length, 0);
  assert.ok(h.closed());
});

await scenario("a recorded shortcut is saved at once", {}, async (h) => {
  await h.click("record_hotkey");
  h.ctx.dispatchEvent(Object.assign(new h.ctx.Event("keydown"), {
    key: "K", code: "KeyK", ctrlKey: true, shiftKey: true, altKey: false, metaKey: false,
    stopPropagation() {},
  }));
  await flush();
  assert.match(h.stored().hotkey, /Shift\+K$/);
});

await scenario("switching nav_style keeps page_overlays in step", {}, async (h) => {
  await h.changeControl("nav_style_rail", true);
  assert.equal(h.stored().nav_style, "rail");
  assert.equal(h.stored().page_overlays, false);
});

for (const [name, settings, one] of [
  ["a Mac that cannot keep accounts apart says so instead of offering a form that fails", { platform: "macos" }, true],
  ["a Mac that can keep accounts apart offers to add one", { platform: "macos", single_window_supported: true }, false],
  ["Windows offers to add an account", {}, false],
]) await scenario(name, { settings }, async (h) => {
  assert.equal(h.getEl("macos-note").hidden, !one);
  assert.equal(h.getEl("add_account_row").hidden, one);
});

await scenario("the accent applies to the page and is saved", {}, async (h) => {
  const page = h.ctx.document.documentElement;
  assert.equal(page.dataset.accent, "breeze");
  await h.changeControl("accent_ember", true);
  assert.equal(page.dataset.accent, "ember");
  assert.equal(h.stored().accent, "ember");
});

const logoShown = (h) => ["accent", "original", "custom"].filter((k) => h.ctx.document.getElementById("logo_" + k).checked).join();

await scenario("animations follow the system until another choice is saved", {}, async (h) => {
  assert.equal(h.ctx.document.getElementById("motion").value, "system");
  await h.changeControl("motion", "off");
  assert.equal(h.ctx.document.documentElement.dataset.motion, "off");
  assert.equal(h.stored().motion, "off");
});

await scenario("the logo follows the accent until the original is chosen", {}, async (h) => {
  assert.equal(logoShown(h), "accent");
  await h.changeControl("logo_original", true);
  assert.equal(logoShown(h), "original");
  assert.equal(h.stored().logo, "original");
  assert.equal(h.saves().length, 1);
});

await scenario("cancelling the image picker keeps the previous logo", {}, async (h) => {
  await h.changeControl("logo_custom", true);
  assert.equal(logoShown(h), "accent");
  assert.equal(h.saves().length, 0);
});

await scenario("a chosen image is selected, and picking a Zeph logo drops it", { pickedIcon: true }, async (h) => {
  await h.changeControl("logo_custom", true);
  assert.equal(logoShown(h), "custom");
  await h.changeControl("logo_accent", true);
  assert.equal(logoShown(h), "accent");
  assert.ok(h.invokeCalls.some((c) => c.cmd === "reset_app_icon"));
  assert.equal(h.stored().logo, "accent");
});

await scenario("WhatsApp's colours and name are chosen in Look", {}, async (h) => {
  const get = (id) => h.ctx.document.getElementById(id).value;
  assert.equal(get("page_colors"), "zeph");
  assert.equal(get("wordmark"), "whatsapp");
  await h.changeControl("page_colors", "whatsapp");
  await h.changeControl("wordmark", "zeph");
  assert.equal(h.stored().page_colors, "whatsapp");
  assert.equal(h.stored().wordmark, "zeph");
  assert.equal(h.ctx.document.getElementById("wordmark_text_row").hidden, true);
  await h.changeControl("wordmark", "custom");
  assert.equal(h.ctx.document.getElementById("wordmark_text_row").hidden, false);
  await h.changeControl("wordmark_text", " Ruang Kerja ");
  assert.equal(h.stored().wordmark, "custom");
  assert.equal(h.stored().wordmark_text, "Ruang Kerja");
});

// The press on an open menu's button dismisses the popover before the click.
await scenario("the three-dot button opens its menu and closes it again", {}, async () => {
  const source = mainSrc.match(/function wireMenuButton[\s\S]*?\n}\n/)[0];
  let opened = 0, hidden = 0, expanded = "false";
  const document = { getElementById: () => ({ hidePopover: () => { hidden++; expanded = "false"; } }) };
  const on = {};
  const button = { getAttribute: () => expanded, addEventListener: (type, fn) => { on[type] = fn; } };
  vm.runInNewContext(source + "wireMenuButton(button, open)", { button, document, open: () => { opened++; expanded = "true"; } });
  const press = () => { on.pointerdown(); if (expanded === "true") expanded = "false"; on.click(); };
  press();
  assert.equal(opened, 1);
  press();
  assert.equal(opened, 1, "the second press only closes");
  assert.equal(hidden, 1);
  press();
  assert.equal(opened, 2);
  on.click();
  assert.equal(opened, 3, "a keyboard click has no press before it");
});

if (failures) process.exit(1);
