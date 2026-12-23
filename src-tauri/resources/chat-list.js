// Drag the line between WhatsApp's chat list and the open chat to make the list
// wider or narrower. WhatsApp has this only in its own Windows app; the limits are
// the ones it uses there. look.js passes the width in, 0 being WhatsApp's own.
(function () {
  "use strict";
  if (location.origin !== "https://web.whatsapp.com" || window.__zephList) return;
  var MIN = 265, CHAT = 600, STEP = 16;
  var LABEL = ["Largura da lista de conversas", "Chat list width", "Ancho de la lista de chats", "عرض قائمة الدردشات", "Lebar daftar chat"];
  var HINT = [
    "Arraste para mudar a largura. Clique duas vezes para voltar ao padrão.",
    "Drag to change the width. Double-click to reset.",
    "Arrastra para cambiar el ancho. Haz doble clic para restablecerlo.",
    "اسحب لتغيير العرض. انقر مرتين لإعادة الضبط.",
    "Geser untuk mengubah lebar. Klik dua kali untuk mengembalikannya."
  ];
  var width = 0, column = null, grip = null, sheet = null, drag = null;

  function word(list) { return list[Math.max(0, ["pt-BR", "en", "es", "ar", "id"].indexOf(window.__WR_LANG))]; }
  function most() { return Math.round(Math.max(MIN, Math.min(innerWidth / 2, innerWidth - CHAT))); }
  function fit(px) { return Math.round(Math.max(MIN, Math.min(most(), px))); }
  function rtl() { return getComputedStyle(column).direction === "rtl"; }

  function paint() {
    if (!sheet) {
      sheet = new CSSStyleSheet();
      document.adoptedStyleSheets = document.adoptedStyleSheets.concat(sheet);
    }
    var text = "[data-zeph-grip]{position:absolute;inset-block:0;inset-inline-end:-7px;width:9px;z-index:9;cursor:col-resize;touch-action:none;outline:0}" +
      "[data-zeph-grip]::after{content:'';position:absolute;inset-block:0;inset-inline-start:2px;width:3px;background:var(--zeph-accent,#22d3ee);opacity:0;transition:opacity .12s}" +
      "[data-zeph-grip]:focus-visible::after,[data-zeph-grip][data-drag]::after{opacity:1}@media (hover:hover){[data-zeph-grip]:hover::after{opacity:1}}" +
      "@media (forced-colors:active){[data-zeph-grip]::after{background:Highlight}}";
    // The left drawers (new chat, profile, settings) lie over the list, so they follow it.
    if (width) {
      var to = "max(" + MIN + "px,min(" + width + "px,50vw,100vw - " + CHAT + "px))!important";
      text += "[data-zeph-list],:root:has([data-zeph-list]) [data-testid=drawer-left]{flex:0 0 " + to + ";width:" + to + ";max-width:" + to + "}";
    }
    sheet.replaceSync(text);
    describe();
  }
  function describe() {
    if (!grip) return;
    grip.setAttribute("aria-valuemin", MIN);
    grip.setAttribute("aria-valuemax", most());
    grip.setAttribute("aria-valuenow", Math.round(column.getBoundingClientRect().width));
  }
  function save(px) {
    width = px;
    paint();
    var t = window.__TAURI__;
    if (t && t.core) Promise.resolve(t.core.invoke("set_chat_list_width", { width: px })).catch(function () {});
  }

  function build() {
    var e = document.createElement("div");
    e.dataset.zephGrip = "";
    e.tabIndex = 0;
    e.title = word(HINT);
    e.setAttribute("role", "separator");
    e.setAttribute("aria-orientation", "vertical");
    e.setAttribute("aria-label", word(LABEL));
    e.addEventListener("pointerdown", function (event) {
      if (event.button) return;
      event.preventDefault();
      e.setPointerCapture(event.pointerId);
      drag = { x: event.clientX, from: column.getBoundingClientRect().width, before: width };
      e.dataset.drag = "";
    });
    e.addEventListener("pointermove", function (event) {
      if (!drag || event.clientX === drag.x && width === drag.before) return;
      width = fit(drag.from + (event.clientX - drag.x) * (rtl() ? -1 : 1));
      paint();
    });
    function end(keep) {
      if (!drag) return;
      var before = drag.before;
      drag = null;
      delete e.dataset.drag;
      if (width === before) return;
      if (keep) save(width); else { width = before; paint(); }
    }
    e.addEventListener("pointerup", function () { end(true); });
    e.addEventListener("pointercancel", function () { end(false); });
    e.addEventListener("dblclick", function () { save(0); });
    e.addEventListener("keydown", function (event) {
      var way = { ArrowLeft: -1, ArrowRight: 1 }[event.key];
      if (event.ctrlKey || event.altKey || event.metaKey || !way && event.key !== "Home" && event.key !== "End") return;
      event.preventDefault();
      event.stopPropagation();
      save(way ? fit(column.getBoundingClientRect().width + STEP * way * (rtl() ? -1 : 1)) : event.key === "Home" ? MIN : most());
    });
    return e;
  }

  // The column is the widest box around the list before the one that also holds the chat.
  function find() {
    var e = document.getElementById("side");
    while (e && e.parentElement && e.parentElement !== document.body &&
      e.parentElement.getBoundingClientRect().width <= e.getBoundingClientRect().width + 1) e = e.parentElement;
    return e && e.parentElement && e.parentElement !== document.body ? e : null;
  }
  function mount() {
    if (column && column.isConnected && grip.parentElement === column) return;
    // If WhatsApp ever switches its own handle on here, there must not be two.
    if (document.querySelector("[data-testid=chatlist-resize-handle]")) return;
    var next = find();
    if (!next || !next.getBoundingClientRect().width) return;
    if (column) column.removeAttribute("data-zeph-list");
    column = next;
    column.dataset.zephList = "";
    grip = grip || build();
    column.appendChild(grip);
    paint();
  }

  window.__zephList = function (px) {
    if (drag) return;
    width = px > 0 ? px : 0;
    if (column) paint();
  };
  window.__zephList((window.__zephLookFirst || {}).chat_list);
  setInterval(mount, 1000);
  addEventListener("resize", describe);
})();
