// Run: node settings-ui/search.test.mjs
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import vm from "node:vm";

let failures = 0;
function check(name, fn) {
  try { fn(); console.log("  ok  " + name); }
  catch (e) { failures++; console.log("  FAIL " + name + "\n       " + e.message.split("\n").join("\n       ")); }
}

const searchSrc = readFileSync(new URL("./search.js", import.meta.url), "utf8");

class El {
  constructor(tag, attrs = {}) {
    this.tagName = tag.toUpperCase();
    this.id = attrs.id || "";
    this.className = attrs.class || "";
    this.hidden = !!attrs.hidden;
    this.dataset = attrs.dataset ? { ...attrs.dataset } : {};
    this.children = [];
    this.parentElement = null;
    this.listeners = {};
    this.value = "";
    this._text = attrs.text || "";
    this.focused = false;
    this._order = 0;
  }
  get textContent() {
    if (this._text) return this._text;
    return this.children.map((c) => c.textContent).join(" ");
  }
  set textContent(v) { this._text = String(v); this.children = []; }
  get firstElementChild() { return this.children[0] || null; }
  get previousElementSibling() {
    if (!this.parentElement) return null;
    const i = this.parentElement.children.indexOf(this);
    return i > 0 ? this.parentElement.children[i - 1] : null;
  }
  get nextElementSibling() {
    if (!this.parentElement) return null;
    const i = this.parentElement.children.indexOf(this);
    return i >= 0 && i + 1 < this.parentElement.children.length ? this.parentElement.children[i + 1] : null;
  }
  append(...kids) {
    for (const k of kids) { k.parentElement = this; this.children.push(k); }
  }
  appendChild(k) { this.append(k); return k; }
  replaceChildren(...kids) { this.children = []; this.append(...kids); }
  addEventListener(type, fn) { (this.listeners[type] ||= []).push(fn); }
  dispatch(type, ev = {}) {
    ev.target ??= this;
    ev.preventDefault ??= () => { ev.defaultPrevented = true; };
    for (const fn of this.listeners[type] || []) fn(ev);
  }
  focus() { this.focused = true; }
  select() {}
  matches(sel) {
    return sel.split(",").map((s) => s.trim()).some((part) => {
      if (part === ".row") return this.className.split(/\s+/).includes("row");
      if (part === ".row-title") return this.className.split(/\s+/).includes("row-title");
      if (part === ".row-subtitle") return this.className.split(/\s+/).includes("row-subtitle");
      if (part === ".accent-name") return this.className.split(/\s+/).includes("accent-name");
      if (part === ".nav-card-title") return this.className.split(/\s+/).includes("nav-card-title");
      if (part === ".nav-card-sub") return this.className.split(/\s+/).includes("nav-card-sub");
      if (part === "button.result") return this.tagName === "BUTTON" && this.className.split(/\s+/).includes("result");
      if (part === "h3") return this.tagName === "H3";
      if (part === "#ai_enabled") return this.id === "ai_enabled";
      if (part === "#route-status") return this.id === "route-status";
      if (part === "#notification-history") return this.id === "notification-history";
      return false;
    });
  }
  closest(sel) {
    for (let cur = this; cur; cur = cur.parentElement) if (cur.matches(sel)) return cur;
    return null;
  }
  querySelectorAll(sel) {
    const out = [];
    const walk = (n) => {
      for (const c of n.children) {
        if (c.matches(sel)) out.push(c);
        walk(c);
      }
    };
    walk(this);
    return out;
  }
  querySelector(sel) { return this.querySelectorAll(sel)[0] || null; }
  compareDocumentPosition(other) {
    return this._order < other._order ? 4 : 2;
  }
}

function setupHarness() {
  const input = new El("input", { id: "settings_search" });
  const list = new El("div", { id: "search-list" });
  const status = new El("p", { id: "search-status" });

  // Group 1: sec-sistema (has .sub-nav link, plus h3 "Respostas rápidas" and AI row)
  const gSys = new El("section", { id: "sec-sistema", class: "group" });
  const hReplies = new El("h3", { text: "Respostas rápidas" });
  const rReplies = new El("div", { class: "row", dataset: { icon: "conversa" } });
  rReplies.append(new El("span", { class: "row-title", text: "Textos prontos" }));
  const hAi = new El("h3", { text: "Tradução e resumos" });
  const rAi = new El("div", { class: "row", dataset: { icon: "ai" } });
  rAi.append(new El("span", { class: "row-title", text: "Tradução e resumos" }), new El("input", { id: "ai_enabled" }));
  gSys.append(hReplies, rReplies, hAi, rAi);

  // Group 2: sec-aparencia (Glass + accent + nav cards)
  const gLook = new El("section", { id: "sec-aparencia", class: "group" });
  const rBackdrop = new El("div", { class: "row", dataset: { icon: "camadas" } });
  rBackdrop.append(
    new El("span", { class: "row-title", text: "Fundo" }),
    new El("span", { class: "accent-name", text: "Midnight" }),
    new El("span", { class: "accent-name", text: "Glass" }),
  );
  const rNav = new El("div", { class: "row", dataset: { icon: "barra" } });
  rNav.append(
    new El("span", { class: "row-title", text: "Barra de contas" }),
    new El("span", { class: "nav-card-title", text: "Abas no topo" }),
    new El("span", { class: "nav-card-sub", text: "Barra lateral" }),
  );
  gLook.append(rBackdrop, rNav);

  // Assign document order
  let ord = 1;
  const numberAll = (n) => { n._order = ord++; for (const c of n.children) numberAll(c); };
  numberAll(gSys);
  numberAll(gLook);

  const aiOptions = [
    new El("option", { text: "Ollama" }),
    new El("option", { text: "Google Gemini" }),
    new El("option", { text: "OpenAI" }),
  ];

  const winListeners = {};
  const doc = {
    getElementById: (id) => ({ settings_search: input, "search-list": list, "search-status": status })[id] || null,
    createElement: (tag) => new El(tag),
    addEventListener: () => {},
    querySelector: (sel) => {
      if (sel === '.sub-nav a[href="#sec-sistema"]') return new El("a", { text: "Comportamento" });
      if (sel === '.settings-nav a[href="#sec-sistema"]') return new El("a", { text: "Sistema" });
      if (sel === '.settings-nav a[href="#sec-aparencia"]') return new El("a", { text: "Aparência" });
      return null;
    },
    querySelectorAll: (sel) => {
      if (sel === '.prefs>.group[id^="sec-"]') return [gSys, gLook];
      if (sel === "#ai_service option") return aiOptions;
      return [];
    },
  };
  const win = {
    ZephNav: { pageOf: (id) => id, search: () => {}, show: () => {} },
    ZephIcons: { icon: () => new El("svg") },
    addEventListener: (type, fn) => (winListeners[type] ||= []).push(fn),
    emit: (type) => { for (const fn of winListeners[type] || []) fn(); },
  };
  const ctx = vm.createContext({
    document: doc,
    window: win,
    Node: { DOCUMENT_POSITION_FOLLOWING: 4 },
    t: (s, args) => (args ? s.replace("{0}", args[0]) : s),
    setTimeout,
  });
  vm.runInContext(searchSrc, ctx);
  return { input, list, status, win };
}

check("indexes h3 headings inside sub-nav groups (Quick replies)", () => {
  const { input, list } = setupHarness();
  input.value = "respostas rapidas";
  input.dispatch("input");
  assert.equal(list.children.length, 1);
  assert.equal(list.children[0].querySelector(".row-title").textContent, "Textos prontos");
});

check("indexes appearance backdrop cards (Glass) and navigation cards (Barra lateral)", () => {
  const { input, list } = setupHarness();
  input.value = "glass";
  input.dispatch("input");
  assert.equal(list.children.length, 1);
  assert.equal(list.children[0].querySelector(".row-title").textContent, "Fundo");

  input.value = "barra lateral";
  input.dispatch("input");
  assert.equal(list.children.length, 1);
  assert.equal(list.children[0].querySelector(".row-title").textContent, "Barra de contas");
});

check("indexes AI translation providers even when AI form is collapsed", () => {
  const { input, list } = setupHarness();
  input.value = "ollama";
  input.dispatch("input");
  assert.equal(list.children.length, 1);
  assert.equal(list.children[0].querySelector(".row-title").textContent, "Tradução e resumos");
});

check("ArrowDown moves focus into results and section switch clears status", () => {
  const { input, list, status, win } = setupHarness();
  input.value = "o";
  input.dispatch("input");
  assert.ok(list.children.length >= 2);
  input.dispatch("keydown", { key: "ArrowDown" });
  assert.equal(list.children[0].focused, true);

  list.dispatch("keydown", { key: "ArrowDown", target: list.children[0] });
  assert.equal(list.children[1].focused, true);

  win.emit("zeph:section");
  assert.equal(input.value, "");
  assert.equal(status.textContent, "");
  assert.equal(list.children.length, 0);
});

if (failures) { console.log(`\n${failures} search test(s) failed`); process.exit(1); }
console.log("\nall search tests passed");
