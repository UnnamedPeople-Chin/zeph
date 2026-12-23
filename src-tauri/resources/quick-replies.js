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
    hint: ["Enter preenche a mensagem, Esc deixa só o texto digitado.", "Enter fills in the message, Esc keeps just what you typed.", "Enter rellena el mensaje, Esc deja solo lo que escribiste.", "يملأ Enter الرسالة، ويُبقي Esc ما كتبته فقط.", "Enter mengisi pesan, Esc memakai yang Anda ketik saja."]
  };
  var CSS =
    ":host{color-scheme:var(--zeph-scheme,light dark)}" +
    ".panel{position:fixed;z-index:2147483646;box-sizing:border-box;display:flex;flex-direction:column;padding:8px;border:1px solid var(--zeph-line,light-dark(#c9d5e6,#24344e));border-radius:var(--zeph-radius,14px);background:#fff;background:var(--zeph-panel,var(--zeph-card,light-dark(#fff,#131e31)));backdrop-filter:var(--zeph-blur,none);color:#0f1b2d;color:var(--zeph-fg,light-dark(#0f1b2d,#e8eef8));font:400 14px/1.4 system-ui,-apple-system,\"Segoe UI\",Roboto,sans-serif;text-align:start;box-shadow:0 8px 28px #0005}" +
    "input{box-sizing:border-box;width:100%;min-height:36px;padding:6px 12px;border:1px solid var(--zeph-dim,#71829b);border-radius:calc(var(--zeph-radius,14px) - 8px);background:transparent;color:inherit;font:inherit}" +
    "input:focus-visible{outline:2px solid var(--zeph-ink,#0891b2);outline-offset:1px}" +
    "ul{flex:1;min-height:0;margin:6px 0 0;padding:0;overflow-y:auto;overscroll-behavior:contain;list-style:none;scrollbar-width:thin}" +
    "li{padding:8px 12px;border-radius:calc(var(--zeph-radius,14px) - 8px);cursor:pointer}" +
    "li[aria-selected=true]{background:#e2eaf5;background:var(--zeph-hover,light-dark(#e2eaf5,#1b2940));box-shadow:inset 3px 0 var(--zeph-ink,#0891b2)}[dir=rtl] li[aria-selected=true]{box-shadow:inset -3px 0 var(--zeph-ink,#0891b2)}" +
    "b,small{display:block;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}b{font-weight:600}small,p{color:#51617a;color:var(--zeph-dim,light-dark(#51617a,#a3b3cb));font-size:12px}" +
    "p{margin:0;padding:8px 12px 4px}";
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
      var li = el("li", { role: "option", id: "r" + i });
      li.append(el("b", { dir: "auto" }, r.title), el("small", { dir: "auto" }, r.text.replace(/\s+/g, " ")));
      // Not "click": pressing would take the focus from the search first.
      li.addEventListener("mousedown", function (e) { e.preventDefault(); if (!e.button) pick(r); });
      li.addEventListener("mousemove", function () { if (ui && ui.at !== i) select(i); });
      ui.ul.append(li);
    });
    ui.hint.textContent = L("hint");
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
    var panel = el("div", { "class": "panel", dir: window.__WR_LANG === "ar" ? "rtl" : "ltr" });
    var input = el("input", { type: "text", role: "combobox", "aria-expanded": "true", "aria-controls": "list", "aria-autocomplete": "list", "aria-label": L("title"), placeholder: L("title"), autocomplete: "off", spellcheck: "false" });
    var ul = el("ul", { id: "list", role: "listbox", "aria-label": L("title") }), hint = el("p", { role: "status" });
    ui = { host: host, box: box, input: input, ul: ul, hint: hint, hits: [], at: 0 };
    panel.append(input, ul, hint);
    root.append(el("style", {}, CSS), panel);
    ["keydown", "keyup", "keypress", "paste", "input", "beforeinput"].forEach(function (type) {
      host.addEventListener(type, type.indexOf("key") === 0 ? function (e) { if (ui) key(e); else e.stopPropagation(); } : function (e) { e.stopPropagation(); });
    });
    // Not halfway through a character that takes several keys.
    input.addEventListener("input", function (e) { if (!e.isComposing) render(); });
    input.addEventListener("compositionend", function () { if (ui) render(); });
    host.addEventListener("focusout", close);
    var at = (box.closest("footer") || box).getBoundingClientRect(), width = Math.min(420, at.width - 24);
    panel.style.width = width + "px";
    panel.style.left = Math.max(12, Math.min(box.getBoundingClientRect().left, window.innerWidth - width - 12)) + "px";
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

  window.__zephReplies = { find: find };
})();
