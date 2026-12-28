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
  var width = 0, column = null, grip = null, sheet = null, drag = null, refused = null;

  function word(list) { return list[Math.max(0, ["pt-BR", "en", "es", "ar", "id"].indexOf(window.__WR_LANG))]; }
  function most() { return Math.round(Math.max(MIN, Math.min(innerWidth / 2, innerWidth - CHAT))); }
  function fit(px) { return Math.round(Math.max(MIN, Math.min(most(), px))); }
  function rtl() { return getComputedStyle(column).direction === "rtl"; }

  function paint() {
    if (!sheet) {
      sheet = new CSSStyleSheet();
      document.adoptedStyleSheets = document.adoptedStyleSheets.concat(sheet);
    }
    var text = "[data-zeph-grip]{position:absolute;inset-block:0;inset-inline-end:-10px;width:16px;z-index:9;cursor:col-resize;touch-action:none;outline:0}" +
      "[data-zeph-grip]::after{content:'';position:absolute;inset-block:0;inset-inline-start:6px;width:3px;background:var(--zeph-accent,#22d3ee);opacity:0;transition:opacity var(--zeph-quick,.12s)}" +
      "[data-zeph-grip]:focus-visible::after,[data-zeph-grip][data-drag]::after{opacity:1}@media (hover:hover){[data-zeph-grip]:hover::after{opacity:1}}" +
      "@media (prefers-reduced-motion:reduce){[data-zeph-grip]::after{transition:none}}" +
      "@media (forced-colors:active){[data-zeph-grip]::after{background:Highlight}}";
    // The left drawers (new chat, profile, settings) lie over the list, so they follow it.
    if (width) {
      var to = "max(" + MIN + "px,min(" + width + "px,50vw,100vw - " + CHAT + "px))!important";
      text += "[data-zeph-list],:root:has([data-zeph-list]) [data-testid=drawer-left]{flex:0 0 " + to + ";width:" + to + ";max-width:" + to + ";box-sizing:border-box}";
    }
    sheet.replaceSync(text);
    if (width && !fits()) return give_up();
    describe();
  }
  // If WhatsApp ever lays its page out another way, its own width is better than a
  // broken page.
  function fits() {
    var box = column.getBoundingClientRect();
    // A page that is not on screen may have no size at all.
    return !box.width || Math.abs(box.width - fit(width)) <= 2 && box.height >= innerHeight / 2 && beside(column);
  }
  function give_up() {
    var box = column.getBoundingClientRect(), t = window.__TAURI__;
    refused = column;
    column.removeAttribute("data-zeph-list");
    delete grip.dataset.drag;
    grip.remove();
    column = grip = drag = null;
    sheet.replaceSync("");
    if (t && t.core) Promise.resolve(t.core.invoke("dlog", { msg: "chat list: width not applied, got " + Math.round(box.width) + "x" + Math.round(box.height) + " for " + width })).catch(function () {});
  }
  function describe() {
    if (!grip || !column) return;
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
      if (!drag || !column || event.clientX === drag.x && width === drag.before) return;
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
      if (event.key === "Escape" && drag) {
        event.preventDefault();
        event.stopPropagation();
        end(false);
        return;
      }
      var way = { ArrowLeft: -1, ArrowRight: 1 }[event.key];
      if (event.ctrlKey || event.altKey || event.metaKey || !way && event.key !== "Home" && event.key !== "End") return;
      event.preventDefault();
      event.stopPropagation();
      if (column) save(way ? fit(column.getBoundingClientRect().width + STEP * way * (rtl() ? -1 : 1)) : event.key === "Home" ? MIN : most());
    });
    return e;
  }

  // The column holds the list and the header above it, and has the chat beside it. The
  // boxes inside it only have each other, one above the other.
  function beside(e) {
    var own = e.getBoundingClientRect(), left = getComputedStyle(e).direction === "rtl";
    return Array.prototype.some.call(e.parentElement.children, function (other) {
      var box = other.getBoundingClientRect();
      return other !== e && box.width >= 200 && box.height >= innerHeight / 2 &&
        (left ? box.right <= own.left + 2 : box.left >= own.right - 2);
    });
  }
  function find() {
    var e = document.getElementById("side");
    while (e && e.parentElement && e !== document.body) {
      if (beside(e)) return e;
      e = e.parentElement;
    }
    return null;
  }
  function mount() {
    if (column && column.isConnected && grip.parentElement === column) return;
    // If WhatsApp ever switches its own handle on here, there must not be two.
    if (document.querySelector("[data-testid=chatlist-resize-handle]")) return;
    var next = find();
    if (!next || next === refused || !next.getBoundingClientRect().width) return;
    if (column) column.removeAttribute("data-zeph-list");
    column = next;
    column.dataset.zephList = "";
    grip = grip || build();
    column.appendChild(grip);
    paint();
  }

  var prevRelang = window.__wrRelang;
  window.__wrRelang = function () {
    if (typeof prevRelang === "function") prevRelang();
    if (grip) { grip.title = word(HINT); grip.setAttribute("aria-label", word(LABEL)); }
  };
  window.__zephList = function (px) {
    if (drag) return;
    width = px > 0 ? px : 0;
    if (column) paint();
  };
  window.__zephList((window.__zephLookFirst || {}).chat_list);
  var mountTimer = setInterval(function () { if (!document.hidden) mount(); }, 1000);
  addEventListener("resize", describe);
  addEventListener("pagehide", function () { clearInterval(mountTimer); removeEventListener("resize", describe); });
})();
