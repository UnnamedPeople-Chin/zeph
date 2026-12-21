(function () {
  "use strict";
  if (window.location.origin !== "https://web.whatsapp.com") return;
  if (window.__zephPrivacy) return;
  // Settings saved before the rename (whatRust) move to the new key once.
  var KEY = "zeph.privacy.v2", OLD_KEY = "whatrust.privacy.v2", STYLE_ID = "__zeph_privacy_style";
  // Interface language, injected by Rust (window.__WR_LANG) before page load.
  // Non-Portuguese languages fall back to English (with Indonesian localized).
  function L(pt, en, id) {
    return window.__WR_LANG === "id" && id ? id : (!window.__WR_LANG || window.__WR_LANG === "pt-BR" ? pt : en);
  }

  // Selectors are best-effort against WhatsApp Web's current DOM; adjust here.
  // WhatsApp dropped most data-testid hooks, so each group also lists the
  // short `_akXX` class names it has kept stable since v2.3000 (the same
  // hooks the MIT-licensed "Privacy Extension for WhatsApp Web" by Lukas
  // Lenhardt maintains) and, for photos, the profile-picture CDN host.
  var GROUPS = [
    { id: "chat", label: function () { return L("Todas as mensagens da conversa", "All messages in chat", "Semua pesan dalam chat"); }, amt: true, sel: ["#main [data-id]", "div._amk4 > ._amk6", "div._amk4 ._am2s"] },
    { id: "preview", label: function () { return L("Prévia das últimas mensagens", "Last message previews", "Pratinjau pesan terakhir"); }, amt: true, sel: ["#pane-side [data-testid='cell-frame-secondary']", "#pane-side [role='listitem'] div[role='gridcell']:nth-child(2) > div:nth-child(2)", "div._ak8k"] },
    { id: "media", label: function () { return L("Prévia de mídia", "Media previews", "Pratinjau media"); }, amt: true, sel: ["#main [data-id] img", "#main [data-id] video", "#main [data-id] canvas", "#main [data-id] [style*='background-image']", "div._ahy5 > div", "div._ak4o", "div._aju3 ._agtn > div", "div.xz9dduz > div:first-child", "div._ajwt > div:first-child > div:nth-child(2) > div", "div._ak3i"] },
    { id: "gallery", label: function () { return L("Galeria de mídia", "Media gallery", "Galeri media"); }, amt: true, sel: ["[data-animate-media-viewer] img", "[data-animate-media-viewer] video", "[role='dialog'] img", "[role='dialog'] video", "div._ajuf._ajuh._ajug > div", "div.x1conndi", "div.x4t2iug", "div._ak15 > ._ahwq"] },
    { id: "input", label: function () { return L("Campo de texto", "Text input", "Kolom ketik pesan"); }, amt: false, sel: ["#main footer [contenteditable]", "div._ak1l", "div._ak1r", "div._ajwt [contenteditable]"] },
    { id: "avatars", label: function () { return L("Fotos de perfil", "Profile pictures", "Foto profil"); }, amt: true, sel: ["#pane-side img", "#main header img", "#side header img", "img[src*='pps.whatsapp.net']", "[role='listitem'] ._ak8h", "[role='dialog'] ._ak8h", "div[role='button'][class=''] ._ak8h", "header > div[role='button']:first-child > div", "div._amk4 > div[role='button']", "div._ahz2", "div._ak4m", "div.overlay ._ak8h"] },
    { id: "names", label: function () { return L("Nomes de grupos e contatos", "Group and contact names", "Nama grup dan kontak"); }, amt: true, sel: ["#pane-side [data-testid='cell-frame-title']", "#main header span[dir='auto']", "#main [data-id] [data-testid='author']", "[role='listitem'] ._ak8q", "[role='listitem'] ._am_2", "div[role='button'][class=''] ._ak8q", "[role='dialog'] ._ak8q", "[role='dialog'] div.copyable-text", "div._ahxj", "div._ahz1", "div.overlay ._ak8q", "div._ak1d > div:first-child > div:first-child > :not(:first-child)"] }
  ];
  var DEFAULTS = {
    // Off until the user turns it on: an update must never blur anyone's chats.
    on: false, noTransition: false, unblurHover: false, notif: true,
    idle: { on: false, amt: 12, secs: 60 },
    g: {
      chat: { on: false, amt: 8 }, preview: { on: true, amt: 8 }, media: { on: true, amt: 12 },
      gallery: { on: true, amt: 12 }, input: { on: true, amt: 6 },
      avatars: { on: false, amt: 8 }, names: { on: false, amt: 8 }
    }
  };
  var cfg = load(), idleTimer = 0, styleEl, panel, panelRoot, syncs = [], labelSeq = 0;

  function clone(o) { return JSON.parse(JSON.stringify(o)); }
  function merge(base, over) {
    if (!over || typeof over !== "object") return base;
    Object.keys(base).forEach(function (k) {
      if (base[k] && typeof base[k] === "object") base[k] = merge(base[k], over[k]);
      else if (typeof over[k] === typeof base[k]) base[k] = over[k];
    });
    return base;
  }
  function stored() {
    var raw = localStorage.getItem(KEY);
    if (raw === null) {
      raw = localStorage.getItem(OLD_KEY);
      if (raw !== null) { localStorage.setItem(KEY, raw); localStorage.removeItem(OLD_KEY); }
    }
    return raw;
  }
  function load() { try { return merge(clone(DEFAULTS), JSON.parse(stored())); } catch (e) { return clone(DEFAULTS); } }
  function save() { try { localStorage.setItem(KEY, JSON.stringify(cfg)); } catch (e) {} }
  function num(v, lo, hi) { v = +v; return isFinite(v) ? Math.min(hi, Math.max(lo, v)) : lo; }

  function css() {
    var R = "html[data-wr-privacy='on']", out = [], all = [];
    GROUPS.forEach(function (g) {
      var c = cfg.g[g.id]; if (!c.on) return;
      var sel = g.sel.map(function (s) { return R + " " + s; });
      all = all.concat(sel);
      out.push(sel.join(",") + "{filter:blur(" + (g.amt ? num(c.amt, 1, 40) : 6) + "px)!important;" +
        (cfg.noTransition ? "" : "transition:filter .15s ease;") + "}");
      out.push(sel.map(function (s) { return s + ":hover"; }).join(",") + "{filter:none!important}");
    });
    if (cfg.unblurHover && all.length)
      out.push(all.map(function (s) { return "html:hover:not([data-wr-idle='on']) " + s.slice(R.length + 1); }).join(",") + "{filter:none!important}");
    if (cfg.idle.on)
      out.push("html[data-wr-idle='on'] #app{filter:blur(" + num(cfg.idle.amt, 1, 40) + "px)!important}");
    return out.join("\n");
  }
  function apply() {
    var root = document.documentElement;
    if (!styleEl) { styleEl = document.createElement("style"); styleEl.id = STYLE_ID; (document.head || root).appendChild(styleEl); }
    styleEl.textContent = css();
    root.setAttribute("data-wr-privacy", cfg.on ? "on" : "off");
    armIdle(); save();
  }

  // Idle blur: any input resets the timer; after `secs` without input, blur #app.
  function armIdle() {
    clearTimeout(idleTimer);
    document.documentElement.removeAttribute("data-wr-idle");
    if (cfg.on && cfg.idle.on) idleTimer = setTimeout(function () {
      document.documentElement.setAttribute("data-wr-idle", "on");
    }, num(cfg.idle.secs, 5, 3600) * 1000);
  }
  ["mousemove", "mousedown", "keydown", "wheel", "touchstart"].forEach(function (ev) {
    window.addEventListener(ev, function () { if (cfg.on && cfg.idle.on) armIdle(); }, true);
  });
  document.addEventListener("visibilitychange", function () {
    if (document.hidden && cfg.on && cfg.idle.on) document.documentElement.setAttribute("data-wr-idle", "on");
  });

  // ---- Panel UI (Shadow DOM so WhatsApp's CSS cannot touch it) ----
  var PANEL_CSS =
    ":host{all:initial;color-scheme:light dark;font:400 13px/1.45 system-ui,-apple-system,BlinkMacSystemFont,\"Segoe UI\",Helvetica,Arial,sans-serif;-webkit-font-smoothing:antialiased}" +
    ".panel{position:fixed;inset-inline-end:10px;bottom:10px;z-index:2147483647;width:308px;max-width:calc(100vw - 20px);max-height:calc(100vh - 80px);overflow:auto;overscroll-behavior:contain;background:#232626;background:light-dark(#fff,#232626);color:#fafafa;color:light-dark(#0a0a0a,#fafafa);border:1px solid #3b4040;border-color:light-dark(#d8dada,#3b4040);border-radius:12px;box-shadow:0 4px 20px #0006;padding:6px 0}.panel[hidden]{display:none}" +
    ".head{display:flex;align-items:center;justify-content:space-between;gap:8px;padding:6px 10px 6px 14px}" +
    ".head-title{font-size:13px;font-weight:600}" +
    ".close{display:grid;place-items:center;width:28px;height:28px;border-radius:50%;border:0;background:transparent;color:inherit;cursor:pointer;padding:0}" +
    ".close svg,.gear svg{width:15px;height:15px;stroke:currentColor;fill:none;stroke-width:1.8;stroke-linecap:round;stroke-linejoin:round}" +
    "h2{font-size:11px;margin:8px 14px 4px;font-weight:600;letter-spacing:.04em;text-transform:uppercase;color:#a1a5a5;color:light-dark(#595e5e,#a1a5a5)}" +
    ".row{display:flex;align-items:center;gap:8px;padding:8px 14px;border-top:1px solid #2c3030;border-color:light-dark(#e9ebeb,#2c3030)}.row span.l{flex:1}" +
    ".gear{display:grid;place-items:center;width:26px;height:26px;border-radius:50%;border:1px solid #117a45;border-color:light-dark(#117a45,#21c063);background:transparent;color:#117a45;color:light-dark(#117a45,#21c063);cursor:pointer;padding:0}" +
    ".sw{position:relative;width:44px;height:24px;border-radius:12px;background:#686e6e;background:light-dark(#7e8585,#686e6e);border:0;cursor:pointer;flex:none}.sw::after{content:'';position:absolute;top:3px;inset-inline-start:3px;width:18px;height:18px;border-radius:50%;background:#fff;transform:translateX(0);transition:transform .15s}.sw[aria-checked=true]{background:#1daa61;background:light-dark(#1daa61,#21c063)}.sw[aria-checked=true]::after{transform:translateX(20px)}" +
    ".amt{display:flex;align-items:center;gap:8px;padding:2px 14px 10px;font-size:12px;font-variant-numeric:tabular-nums}.amt input{flex:1;accent-color:#1daa61}.amt[hidden]{display:none}" +
    ".sw:focus-visible,.gear:focus-visible,.close:focus-visible,.amt input:focus-visible{outline:2px solid #21c063;outline-offset:2px}" +
    "@media(hover:hover){.close:hover{background:light-dark(#00000012,#ffffff16)}.gear:hover{background:light-dark(#117a4518,#21c06322)}}" +
    "@media(prefers-reduced-motion:reduce){.sw::after{transition:none}}";

  function el(tag, props, kids) {
    var e = document.createElement(tag);
    Object.keys(props || {}).forEach(function (k) { if (k === "text") e.textContent = props[k]; else e.setAttribute(k, props[k]); });
    (kids || []).forEach(function (k) { e.appendChild(k); });
    return e;
  }
  function svgIcon(d) {
    var mk = document.createElementNS
      ? function (t) { return document.createElementNS("http://www.w3.org/2000/svg", t); }
      : function (t) { return document.createElement(t); };
    var s = mk("svg");
    s.setAttribute("viewBox", "0 0 24 24");
    s.setAttribute("aria-hidden", "true");
    var p = mk("path");
    p.setAttribute("d", d);
    s.appendChild(p);
    return s;
  }
  function sw(get, set, labelId) {
    var b = el("button", { "class": "sw", role: "switch", type: "button", "aria-labelledby": labelId });
    function sync() { b.setAttribute("aria-checked", String(!!get())); }
    syncs.push(sync);
    b.addEventListener("click", function () { set(!get()); sync(); apply(); });
    sync(); return b;
  }
  function slider(obj, key, lo, hi, unit, ariaLabel) {
    var out = el("span", { text: obj[key] + unit });
    var r = el("input", { type: "range", min: lo, max: hi, step: 1, "aria-label": ariaLabel }); r.value = obj[key];
    r.addEventListener("input", function () { obj[key] = +r.value; out.textContent = r.value + unit; apply(); });
    return [r, out];
  }
  function row(label, get, set, withGear, detail) {
    var lid = "wr-priv-l-" + (++labelSeq);
    var kids = [el("span", { "class": "l", id: lid, text: label })];
    var d = detail && el("div", { "class": "amt", hidden: "" }, detail);
    if (withGear) {
      var g = el("button", {
        "class": "gear", type: "button",
        title: L("Intensidade do desfoque", "Blur amount", "Tingkat buram"),
        "aria-label": L("Intensidade do desfoque: ", "Blur amount: ", "Tingkat buram: ") + label,
        "aria-expanded": "false"
      }, [svgIcon("M12 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6z M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 1 1-4 0v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 1 1 0-4h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 1 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 1 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z")]);
      g.addEventListener("click", function () { d.hidden = !d.hidden; g.setAttribute("aria-expanded", String(!d.hidden)); });
      kids.push(g);
    }
    kids.push(sw(get, set, lid));
    var r = el("div", { "class": "row" }, kids);
    return d ? [r, d] : [r];
  }
  function populate(p) {
    syncs = [];
    labelSeq = 0;
    if (p.replaceChildren) p.replaceChildren();
    else p.children = [];
    p.setAttribute("aria-label", L("Desfoque de privacidade", "Privacy blur", "Buram privasi"));
    var closeBtn = el("button", {
      "class": "close", type: "button",
      "aria-label": L("Fechar", "Close", "Tutup"),
      title: L("Fechar", "Close", "Tutup")
    }, [svgIcon("M18 6 6 18 M6 6l12 12")]);
    closeBtn.addEventListener("click", function () { p.hidden = true; });
    p.appendChild(el("div", { "class": "head" }, [
      el("span", { "class": "head-title", text: L("Desfoque de privacidade", "Privacy blur", "Buram privasi") }),
      closeBtn
    ]));
    function add(parts) { parts.forEach(function (part) { p.appendChild(part); }); }
    add(row(L("Ativar desfoque", "Enable blur", "Aktifkan buram"), function () { return cfg.on; }, function (v) { cfg.on = v; }));
    p.appendChild(el("h2", { text: L("O que desfocar", "What to blur", "Yang diburamkan") }));
    GROUPS.forEach(function (g) {
      var c = cfg.g[g.id];
      var lbl = g.label();
      add(row(lbl, function () { return c.on; }, function (v) { c.on = v; }, g.amt,
        g.amt ? [el("span", { text: L("Desfoque", "Blur", "Buram") })].concat(slider(c, "amt", 1, 30, "px", L("Intensidade do desfoque: ", "Blur amount: ", "Tingkat buram: ") + lbl)) : null));
    });
    add(row(L("Ocultar conteúdo das notificações", "Hide notification contents", "Sembunyikan isi notifikasi"), function () { return cfg.notif; }, function (v) { cfg.notif = v; }));
    add(row(L("Sem animação", "No transition delay", "Tanpa jeda animasi"), function () { return cfg.noTransition; }, function (v) { cfg.noTransition = v; }));
    add(row(L("Mostrar tudo com o mouse sobre a janela", "Unblur all on app hover", "Buka buram saat kursor di jendela"), function () { return cfg.unblurHover; }, function (v) { cfg.unblurHover = v; }));
    var idleLabel = L("Desfocar tudo quando ocioso", "Blur everything when idle", "Buramkan semua saat tidak aktif");
    add(row(idleLabel, function () { return cfg.idle.on; }, function (v) { cfg.idle.on = v; }, true,
      [el("span", { text: L("Desfoque", "Blur", "Buram") })]
        .concat(slider(cfg.idle, "amt", 1, 30, "px", L("Intensidade do desfoque: ", "Blur amount: ", "Tingkat buram: ") + idleLabel))
        .concat([el("span", { text: L("após", "after", "setelah") })])
        .concat(slider(cfg.idle, "secs", 5, 600, "s", L("Tempo de inatividade", "Idle delay", "Jeda tidak aktif")))));
  }
  function build() {
    panelRoot = el("div"); var root = panelRoot.attachShadow({ mode: "open" });
    panel = el("div", { "class": "panel", hidden: "", role: "dialog" });
    populate(panel);
    // No permanent floating button: it covered WhatsApp's send button. The
    // panel opens with Cmd/Ctrl+Shift+P (see Settings -> Shortcuts).
    root.append(el("style", { text: PANEL_CSS }), panel);
    document.documentElement.appendChild(panelRoot);
  }
  function togglePanel() { if (!panel) build(); panel.hidden = !panel.hidden; }

  var prevRelang = window.__wrRelang;
  window.__wrRelang = function () {
    if (typeof prevRelang === "function") prevRelang();
    if (panel) populate(panel);
  };

  window.__zephPrivacy = {
    toggle: function () { cfg.on = !cfg.on; apply(); syncs.forEach(function (f) { f(); }); },
    // A mode (Work, Personal) asks for the blur on or off.
    set: function (on) { if (cfg.on === !!on) return; cfg.on = !!on; apply(); syncs.forEach(function (f) { f(); }); },
    panel: togglePanel,
    // Native notifications (bridge.js) go through here first. While the blur is
    // on they must not leak what the page hides: the sender name, the message
    // and the sender's photo follow the matching groups.
    mask: function (title, options) {
      options = options || {};
      if (!cfg.on || !cfg.notif) return { title: title, options: options };
      var o = {};
      Object.keys(options).forEach(function (k) { o[k] = options[k]; });
      var hideText = cfg.g.chat.on || cfg.g.preview.on;
      // The sender's name and photo identify the chat as much as the text.
      if (hideText || cfg.g.names.on) title = "WhatsApp";
      if (hideText) o.body = L("Nova mensagem", "New message", "Pesan baru");
      if (hideText || cfg.g.names.on || cfg.g.avatars.on) { delete o.icon; delete o.image; }
      return { title: title, options: o };
    }
  };
  window.addEventListener("keydown", function (e) {
    if (e.key === "Escape" && panel && !panel.hidden) { panel.hidden = true; return; }
    if (!(e.metaKey || e.ctrlKey) || !e.shiftKey || e.altKey) return;
    if (e.code === "KeyP") { e.preventDefault(); e.stopPropagation(); togglePanel(); }
  }, true);
  function init() { build(); apply(); }
  // WebView2 runs init scripts before the parser creates <html>, so
  // documentElement can still be null here: waiting only on a non-null
  // documentElement skipped init() for good and the saved blur never applied
  // on Windows until it was toggled again.
  if (document.body) init(); else document.addEventListener("DOMContentLoaded", init, { once: true });
})();
