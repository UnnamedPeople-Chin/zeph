// Quick replies: "/" in an empty message opens the texts saved in Settings, and
// picking one puts it in the message box. Sending stays with the person. Letters that
// match no reply, such as a bot's "/menu", go on in the message as they were typed.
(function () {
  "use strict";
  if (location.origin !== "https://web.whatsapp.com" || window.__zephReplies) return;
  var BOX = "#main footer [contenteditable='true']";
  var LANGS = ["pt-BR", "en", "es", "ar", "id"];
  var WORDS = {
    title: ["Respostas rápidas", "Quick replies", "Respuestas rápidas", "ردود سريعة", "Balasan cepat"],
    search: ["Buscar respostas rápidas", "Search quick replies", "Buscar respuestas rápidas", "ابحث في الردود السريعة", "Cari balasan cepat"],
    esc: ["Manter o que digitei", "Keep as typed", "Dejar lo escrito", "إبقاء ما كتبته", "Biarkan apa adanya"]
  };
  var CSS =
    ":host{color-scheme:var(--zeph-scheme,light dark)}" +
    ".panel{position:fixed;z-index:2147483646;box-sizing:border-box;display:flex;flex-direction:column;overflow:hidden;border:1px solid var(--zeph-line,light-dark(#c9d5e6,#24344e));border-radius:var(--zeph-radius,14px);background:#fff;background:var(--zeph-panel,var(--zeph-card,light-dark(#fff,#131e31)));backdrop-filter:var(--zeph-blur,none);color:#0f1b2d;color:var(--zeph-fg,light-dark(#0f1b2d,#e8eef8));font:400 14px/1.4 system-ui,-apple-system,\"Segoe UI\",Roboto,sans-serif;text-align:left;box-shadow:0 8px 28px #0005}.panel[dir=rtl]{text-align:right}" +
    "ul{flex:1;min-height:0;margin:0;padding:8px;scroll-padding:8px;overflow-y:auto;overscroll-behavior:contain;list-style:none;scrollbar-width:thin}" +
    "li{display:flex;align-items:center;gap:12px;padding:8px 12px;border-radius:calc(var(--zeph-radius,14px) - 8px);cursor:pointer}li div{flex:1;min-width:0}" +
    "b,small{overflow:hidden}b{display:block;font-weight:600;text-overflow:ellipsis;white-space:nowrap}" +
    "small{display:-webkit-box;-webkit-box-orient:vertical;-webkit-line-clamp:2;overflow-wrap:anywhere;font-size:13px}" +
    "small,.esc,input::placeholder{color:#51617a;color:var(--zeph-dim,light-dark(#51617a,#a3b3cb));opacity:1}" +
    "kbd{display:inline-block;box-sizing:border-box;min-width:20px;padding:0 5px;border:1px solid;border-radius:calc(var(--zeph-radius,14px) - 10px);font:600 11px/18px system-ui,-apple-system,\"Segoe UI\",Roboto,sans-serif;text-align:center}li kbd{padding:0;font-size:14px;visibility:hidden}" +
    "li[aria-selected=true]{background:color-mix(in srgb,var(--zeph-ink,#0891b2) 16%,transparent)}li[aria-selected=true] small{color:inherit}li[aria-selected=true] kbd{visibility:visible}" +
    ".search{flex:none;display:flex;align-items:center;gap:8px;padding:0 20px;border-top:1px solid var(--zeph-line,light-dark(#c9d5e6,#24344e))}.search:focus-within{outline:2px solid var(--zeph-ink,#0891b2);outline-offset:-2px}.slash{color:var(--zeph-ink,#0891b2);font-weight:600}" +
    "input{flex:1;min-width:0;height:44px;padding:0;border:0;outline:0;background:transparent;color:inherit;font:inherit;caret-color:var(--zeph-ink,#0891b2)}.esc{font-size:12px;white-space:nowrap}" +
    "@media(forced-colors:active){li[aria-selected=true]{forced-color-adjust:none;background:Highlight;color:HighlightText}.search:focus-within{outline-color:Highlight}}";
  var list = [], ui = null;

  function L(word) { return WORDS[word][Math.max(0, LANGS.indexOf(window.__WR_LANG || "pt-BR"))]; }
  function el(tag, attrs, text) {
    var e = document.createElement(tag);
    Object.keys(attrs || {}).forEach(function (k) { e.setAttribute(k, attrs[k]); });
    if (text) e.textContent = text;
    return e;
  }
  function fold(s) { return s.toLowerCase().normalize("NFD").replace(/[\u0300-\u036f]/g, ""); }
  function find(items, query) {
    var q = fold(query.trim());
    var hits = items.filter(function (r) { return fold(r.title + "\n" + r.text).indexOf(q) >= 0; });
    // A name that starts with the letters typed comes first; the rest keep their order.
    return hits.filter(function (r) { return fold(r.title).indexOf(q) === 0; })
      .concat(hits.filter(function (r) { return fold(r.title).indexOf(q) !== 0; }));
  }
  // What the text adds to the name. A reply saved without a name is named after its
  // first line, cut at 60 characters: this goes on from the last whole word.
  function rest(name, text) {
    name = name.replace(/\s+/g, " ").trim();
    text = text.replace(/\s+/g, " ").trim();
    if (text.indexOf(name) !== 0) return text;
    if (/^[\s\p{P}]*$/u.test(text.slice(name.length))) return "";
    return text.slice(text.lastIndexOf(" ", name.length) + 1);
  }
  function empty(box) { return !(box.textContent || "").replace(/[\u200b\ufeff]/g, "").trim() && !box.querySelector("img"); }

  // WhatsApp's editor keeps its own copy of the text: it takes a paste, while
  // text written straight into the page is thrown away.
  function insert(box, text) {
    box.focus();
    var data = new DataTransfer();
    data.setData("text/plain", text);
    var paste = new ClipboardEvent("paste", { clipboardData: data, bubbles: true, cancelable: true });
    if (box.dispatchEvent(paste)) document.execCommand("insertText", false, text);
  }

  function refresh() {
    var t = window.__TAURI__;
    if (!t || !t.core) return;
    t.core.invoke("quick_replies").then(function (r) { if (Array.isArray(r)) list = r; }).catch(function () {});
  }

  function close() {
    if (!ui) return;
    var old = ui;
    ui = null; // first: removing the panel fires focusout
    old.host.remove();
  }
  function pick(reply) {
    var box = ui.box;
    close();
    if (box.isConnected) insert(box, reply.text);
  }
  function leave() {
    var box = ui.box, typed = "/" + ui.input.value;
    close();
    if (box.isConnected) insert(box, typed);
  }
  function select(i) {
    ui.at = i;
    Array.prototype.forEach.call(ui.ul.children, function (li, n) {
      li.setAttribute("aria-selected", String(n === i));
      if (n === i && li.scrollIntoView) li.scrollIntoView({ block: "nearest" });
    });
    ui.input.setAttribute("aria-activedescendant", "r" + i);
  }
  function render() {
    ui.hits = find(list, ui.input.value);
    if (!ui.hits.length || /^\s/.test(ui.input.value)) return leave();
    ui.ul.replaceChildren();
    ui.hits.forEach(function (r, i) {
      var li = el("li", { role: "option", id: "r" + i }), words = el("div"), more = rest(r.title, r.text);
      words.append(el("b", { dir: "auto" }, r.title));
      if (more) words.append(el("small", { dir: "auto" }, more));
      li.append(words, el("kbd", { "aria-hidden": "true" }, "↵"));
      // Not "click": pressing would take the focus from the search first.
      li.addEventListener("mousedown", function (e) { e.preventDefault(); if (!e.button) pick(r); });
      li.addEventListener("mousemove", function () { if (ui && ui.at !== i) select(i); });
      ui.ul.append(li);
    });
    select(0);
  }
  function key(e) {
    // WhatsApp's own shortcuts and "type anywhere to write" stay out of it.
    e.stopPropagation();
    if (e.type !== "keydown" || e.isComposing) return;
    var n = ui.hits.length, step = { ArrowDown: 1, ArrowUp: -1 }[e.key];
    if (step) select((ui.at + step + n) % n);
    else if (e.key === "Enter") pick(ui.hits[ui.at]);
    else if (e.key === "Escape" || e.key === "Backspace" && !ui.input.value) {
      if (e.key === "Escape") leave();
      else { var box = ui.box; close(); box.focus(); }
    } else if (e.key !== "Tab") return;
    e.preventDefault();
  }
  function open(box) {
    var host = el("div", { "data-zeph": "quick-replies" }), root = host.attachShadow({ mode: "open" });
    var rtl = window.__WR_LANG === "ar", panel = el("div", { "class": "panel", dir: rtl ? "rtl" : "ltr" });
    var input = el("input", { type: "text", role: "combobox", "aria-expanded": "true", "aria-controls": "list", "aria-autocomplete": "list", "aria-label": L("search"), "aria-describedby": "esc", placeholder: L("search"), autocomplete: "off", spellcheck: "false" });
    var ul = el("ul", { id: "list", role: "listbox", "aria-label": L("title") });
    var search = el("div", { "class": "search" }), esc = el("span", { "class": "esc", id: "esc" });
    ui = { host: host, box: box, input: input, ul: ul, hits: [], at: 0 };
    esc.append(el("kbd", {}, "Esc"), " " + L("esc"));
    search.append(el("span", { "class": "slash", "aria-hidden": "true" }, "/"), input, esc);
    panel.append(ul, search);
    root.append(el("style", {}, CSS), panel);
    ["keydown", "keyup", "keypress", "paste", "input", "beforeinput"].forEach(function (type) {
      host.addEventListener(type, type.indexOf("key") === 0 ? function (e) { if (ui) key(e); else e.stopPropagation(); } : function (e) { e.stopPropagation(); });
    });
    // Not halfway through a character that takes several keys.
    input.addEventListener("input", function (e) { if (!e.isComposing) render(); });
    input.addEventListener("compositionend", function () { if (ui) render(); });
    // A press next to the field must not take the focus from it.
    search.addEventListener("mousedown", function (e) { if (e.target !== input) e.preventDefault(); });
    host.addEventListener("focusout", close);
    var at = (box.closest("footer") || box).getBoundingClientRect(), line = box.querySelector("p") || box;
    var edge = line.getBoundingClientRect(), pad = getComputedStyle(line), wide = window.innerWidth;
    var text = rtl ? wide - edge.right + parseFloat(pad.paddingRight) : edge.left + parseFloat(pad.paddingLeft);
    // The names start 21px into the panel, right above the text of the message. In a
    // narrow window the panel gets narrower first, then moves over.
    var side = Math.max(12, Math.min(text - 21, wide - 12 - 320));
    panel.style[rtl ? "right" : "left"] = side + "px";
    panel.style.width = Math.min(480, wide - 12 - side) + "px";
    panel.style.bottom = window.innerHeight - at.top + 8 + "px";
    panel.style.maxHeight = Math.max(160, Math.min(360, at.top - 16)) + "px";
    document.documentElement.append(host);
    render();
    input.focus({ preventScroll: true });
  }

  document.addEventListener("focusin", function (e) {
    if (e.target && e.target.closest && e.target.closest(BOX)) refresh();
  });
  window.addEventListener("resize", close);
  window.addEventListener("keydown", function (e) {
    if (e.key !== "/" || e.ctrlKey || e.metaKey || e.altKey || e.isComposing || e.repeat || ui) return;
    var box = e.target && e.target.closest && e.target.closest(BOX);
    if (!box || !empty(box)) return;
    if (!list.length) return refresh(); // asked too early, or while locked: ready for the next one
    e.preventDefault();
    e.stopImmediatePropagation();
    open(box);
  }, true);

  window.__zephReplies = { find: find, rest: rest };
})();
