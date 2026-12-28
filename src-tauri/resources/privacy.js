(function () {
  "use strict";
  if (window.location.origin !== "https://web.whatsapp.com") return;
  if (window.__zephPrivacy) return;
  // Settings saved before the rename (whatRust) move to the new key once.
  var KEY = "zeph.privacy.v2", OLD_KEY = "whatrust.privacy.v2", STYLE_ID = "__zeph_privacy_style";
  // Interface language, injected by Rust (window.__WR_LANG) before page load:
  // Portuguese is the source, an unknown language reads English.
  var LANGS = ["pt-BR", "en", "es", "ar", "id"];
  var WORDS = {
    title: ["Desfoque de privacidade", "Privacy blur", "Desenfoque de privacidad", "تمويه الخصوصية", "Buram privasi"],
    close: ["Fechar", "Close", "Cerrar", "إغلاق", "Tutup"],
    fold: ["Recolher", "Collapse", "Contraer", "طي", "Ciutkan"],
    unfold: ["Expandir", "Expand", "Expandir", "توسيع", "Perluas"],
    move: ["Arraste para mover", "Drag to move", "Arrastra para mover", "اسحب للتحريك", "Seret untuk memindahkan"],
    on: ["Ativar desfoque", "Enable blur", "Activar desenfoque", "تفعيل التمويه", "Aktifkan buram"],
    isOff: ["Desligado: nada está desfocado.", "Off: nothing is blurred.", "Desactivado: nada está desenfocado.", "متوقف: لا شيء مموّه.", "Mati: tidak ada yang diburamkan."],
    isOn: ["Passe o mouse sobre algo para ler.", "Point at something to read it.", "Pasa el ratón sobre algo para leerlo.", "مرّر المؤشر فوق أي شيء لقراءته.", "Arahkan kursor ke sesuatu untuk membacanya."],
    what: ["O que desfocar nesta conta", "What to blur in this account", "Qué desenfocar en esta cuenta", "ما الذي يُموَّه في هذا الحساب", "Yang diburamkan di akun ini"],
    more: ["Quando e como", "When and how", "Cuándo y cómo", "متى وكيف", "Kapan dan bagaimana"],
    chat: ["Todas as mensagens da conversa", "All messages in chat", "Todos los mensajes del chat", "كل الرسائل في الدردشة", "Semua pesan dalam chat"],
    preview: ["Prévia das últimas mensagens", "Last message previews", "Vista previa de los últimos mensajes", "معاينة آخر الرسائل", "Pratinjau pesan terakhir"],
    media: ["Prévia de mídia", "Media previews", "Vista previa de archivos", "معاينة الوسائط", "Pratinjau media"],
    gallery: ["Galeria de mídia", "Media gallery", "Galería de archivos", "معرض الوسائط", "Galeri media"],
    input: ["Campo de texto", "Text input", "Campo de texto", "حقل الكتابة", "Kolom ketik pesan"],
    avatars: ["Fotos de perfil", "Profile pictures", "Fotos de perfil", "صور الملفات الشخصية", "Foto profil"],
    names: ["Nomes de grupos e contatos", "Group and contact names", "Nombres de grupos y contactos", "أسماء المجموعات وجهات الاتصال", "Nama grup dan kontak"],
    notif: ["Ocultar conteúdo das notificações", "Hide notification contents", "Ocultar el contenido de las notificaciones", "إخفاء محتوى الإشعارات", "Sembunyikan isi notifikasi"],
    hover: ["Mostrar tudo com o mouse sobre a janela", "Show everything while the mouse is over the window", "Mostrar todo con el ratón sobre la ventana", "إظهار كل شيء عندما يكون المؤشر فوق النافذة", "Tampilkan semua saat kursor di atas jendela"],
    idle: ["Desfocar tudo quando ocioso", "Blur everything when idle", "Desenfocar todo sin actividad", "تمويه كل شيء عند الخمول", "Buramkan semua saat tidak aktif"],
    still: ["Desfocar sem animação", "Blur without animation", "Desenfocar sin animación", "التمويه بلا حركة", "Buramkan tanpa animasi"],
    amount: ["Intensidade", "Strength", "Intensidad", "الشدة", "Tingkat buram"],
    wait: ["Esperar", "Wait", "Esperar", "الانتظار", "Tunggu"],
    message: ["Nova mensagem", "New message", "Mensaje nuevo", "رسالة جديدة", "Pesan baru"]
  };
  function L(word) {
    var at = LANGS.indexOf(window.__WR_LANG || "pt-BR");
    return WORDS[word][at < 0 ? 1 : at];
  }

  // Selectors are best-effort against WhatsApp Web's current DOM; adjust here.
  // WhatsApp dropped most data-testid hooks, so each group also lists the
  // short `_akXX` class names it has kept stable since v2.3000 (the same
  // hooks the MIT-licensed "Privacy Extension for WhatsApp Web" by Lukas
  // Lenhardt maintains) and, for photos, the profile-picture CDN host. Chat rows
  // are role=row now, no longer listitem, and the test ids are back on many of
  // them; a new hook skips what an older one already blurs, or it blurs twice.
  var GROUPS = [
    { id: "chat", amt: true, sel: ["#main [data-id]", "#main [data-testid='msg-container']:not([data-id] *)", "div._amk4 > ._amk6", "div._amk4 ._am2s", "[data-zeph='summary']"] },
    { id: "preview", amt: true, sel: ["#pane-side [data-testid='cell-frame-secondary']", "#pane-side ._ak8k:not([data-testid='cell-frame-secondary'] *)", "#pane-side :is([data-testid='last-msg-status'], [data-testid='cell-frame-sub-title']):not(:is([data-testid='cell-frame-secondary'], ._ak8k, [data-testid='last-msg-status'], [data-testid='cell-frame-sub-title']) *)", "#pane-side [role='listitem'] div[role='gridcell']:nth-child(2) > div:nth-child(2)", "div._ak8k"] },
    { id: "media", amt: true, sel: ["#main [data-id] img", "#main [data-id] video", "#main [data-id] canvas", "#main [data-id] [style*='background-image']", "div._ahy5 > div", "div._ak4o", "div._aju3 ._agtn > div", "div.xz9dduz > div:first-child", "div._ajwt > div:first-child > div:nth-child(2) > div", "div._ak3i"] },
    { id: "gallery", amt: true, sel: ["[data-animate-media-viewer] img", "[data-animate-media-viewer] video", "[role='dialog'] img", "[role='dialog'] video", "div._ajuf._ajuh._ajug > div", "div.x1conndi", "div.x4t2iug", "div._ak15 > ._ahwq"] },
    { id: "input", amt: false, sel: ["#main footer [contenteditable]", "#main footer [role='textbox']:not([contenteditable], [contenteditable] *)", "div._ak1l", "div._ak1r", "div._ajwt [contenteditable]"] },
    { id: "avatars", amt: true, sel: ["#pane-side img", "#pane-side [data-testid='cell-frame-icon'] :is(image, canvas, [data-testid^='default-'])", "#main header img", "#side header img", "img[src*='pps.whatsapp.net']", "[role='listitem'] ._ak8h", "[role='dialog'] ._ak8h", "div[role='button'][class=''] ._ak8h", "header > div[role='button']:first-child > div", "div._amk4 > div[role='button']", "div._ahz2", "div._ak4m", "div.overlay ._ak8h"] },
    { id: "names", amt: true, sel: ["#pane-side [data-testid='cell-frame-title']", "#pane-side ._ak8q:not([data-testid='cell-frame-title'] *, :has([data-testid='cell-frame-title']))", "#main header span[dir='auto']", "#main [data-id] [data-testid='author']", "[role='listitem'] ._ak8q:not(#pane-side *)", "[role='listitem'] ._am_2", "div[role='button'][class=''] ._ak8q", "[role='dialog'] ._ak8q", "[role='dialog'] div.copyable-text", "div._ahxj", "div._ahz1", "div.overlay ._ak8q", "div._ak1d > div:first-child > div:first-child > :not(:first-child)"] }
  ];
  var DEFAULTS = {
    // Off until the user turns it on: an update must never blur anyone's chats.
    on: false, noTransition: false, unblurHover: false, notif: true,
    idle: { on: false, amt: 12, secs: 60 },
    g: {
      chat: { on: false, amt: 8 }, preview: { on: true, amt: 8 }, media: { on: true, amt: 12 },
      gallery: { on: true, amt: 12 }, input: { on: true, amt: 6 },
      avatars: { on: false, amt: 8 }, names: { on: false, amt: 8 }
    },
    pos: { x: -1, y: -1 } // -1: where the panel first opens
  };
  var cfg = load(), idleTimer = 0, styleEl, panel, panelRoot, first, back, folded = false, syncs = [];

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
      out.push("html[data-wr-idle='on'] :is(#app, [data-zeph='summary']){filter:blur(" + num(cfg.idle.amt, 1, 40) + "px)!important}");
    return out.join("\n");
  }
  function apply() {
    var root = document.documentElement;
    if (!styleEl) { styleEl = document.createElement("style"); styleEl.id = STYLE_ID; (document.head || root).appendChild(styleEl); }
    styleEl.textContent = css();
    root.setAttribute("data-wr-privacy", cfg.on ? "on" : "off");
    armIdle(); save(); sync(); survey();
  }

  // Idle blur: any input resets the timer; after `secs` without input, blur #app.
  function armIdle() {
    clearTimeout(idleTimer);
    document.documentElement.removeAttribute("data-wr-idle");
    if (cfg.on && cfg.idle.on) idleTimer = setTimeout(function () {
      document.documentElement.setAttribute("data-wr-idle", "on");
    }, num(cfg.idle.secs, 5, 3600) * 1000);
  }
  // A mouse crossing the window fires thousands of these; one rearm every
  // ARM_EVERY_MS is plenty to keep the idle timer from running out.
  var ARM_EVERY_MS = 250, lastArm = 0;
  ["mousemove", "mousedown", "keydown", "wheel", "touchstart"].forEach(function (ev) {
    window.addEventListener(ev, function () {
      if (!cfg.on || !cfg.idle.on) return;
      if (ev === "mousemove") {
        var now = Date.now();
        if (now - lastArm < ARM_EVERY_MS) return;
        lastArm = now;
      }
      armIdle();
    }, true);
  });
  document.addEventListener("visibilitychange", function () {
    if (document.hidden && cfg.on && cfg.idle.on) document.documentElement.setAttribute("data-wr-idle", "on");
  });

  // ---- Panel UI (Shadow DOM so WhatsApp's CSS cannot touch it) ----
  // The font sits on .panel: WhatsApp's reset gives every div `font: inherit`,
  // which beats :host and left the panel in the browser's serif. The colours come
  // from look.js.
  var ICONS = {
    title: "M9.88 9.88a3 3 0 1 0 4.24 4.24 M10.73 5.08A10.43 10.43 0 0 1 12 5c7 0 10 7 10 7a13.16 13.16 0 0 1-1.67 2.68 M6.61 6.61A13.53 13.53 0 0 0 2 12s3 7 10 7a9.74 9.74 0 0 0 5.39-1.61 M2 2l20 20",
    close: "M18 6 6 18 M6 6l12 12",
    fold: "M18 15l-6-6-6 6",
    chat: "M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z",
    preview: "M4 6h16 M4 12h10 M4 18h13",
    media: "M5 3h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z M21 15l-5-5L5 21 M8.5 10a1.5 1.5 0 1 0 0-3 1.5 1.5 0 0 0 0 3z",
    gallery: "M3 3h7v7H3z M14 3h7v7h-7z M14 14h7v7h-7z M3 14h7v7H3z",
    input: "M12 20h9 M16.5 3.5a2.12 2.12 0 0 1 3 3L7 19l-4 1 1-4z",
    avatars: "M20 21v-2a4 4 0 0 0-4-4H8a4 4 0 0 0-4 4v2 M12 11a4 4 0 1 0 0-8 4 4 0 0 0 0 8z",
    names: "M17 21v-2a4 4 0 0 0-4-4H5a4 4 0 0 0-4 4v2 M9 11a4 4 0 1 0 0-8 4 4 0 0 0 0 8z M23 21v-2a4 4 0 0 0-3-3.87 M16 3.13a4 4 0 0 1 0 7.75",
    notif: "M18 8a6 6 0 0 0-12 0c0 7-3 9-3 9h18s-3-2-3-9 M13.73 21a2 2 0 0 1-3.46 0",
    hover: "M3 3l7.07 16.97 2.51-7.39 7.39-2.51L3 3z",
    idle: "M12 22a10 10 0 1 0 0-20 10 10 0 0 0 0 20z M12 6v6l4 2",
    still: "M13 2 3 14h9l-1 8 10-12h-9l1-8z"
  };
  var PANEL_CSS =
    "*{box-sizing:border-box}[hidden]{display:none!important}" +
    ".panel{position:fixed;inset-inline-end:12px;top:12px;z-index:2147483647;display:flex;flex-direction:column;width:360px;max-width:calc(100vw - 24px);max-height:calc(100vh - 24px);overflow:hidden;color-scheme:var(--zeph-scheme,light dark);background:var(--zeph-panel,var(--zeph-card,light-dark(#fff,#131e31)));backdrop-filter:var(--zeph-blur,none);color:var(--zeph-fg,light-dark(#101b2d,#e8eef8));border:1px solid var(--zeph-line,light-dark(#d3deec,#24344e));border-radius:var(--zeph-radius,14px);box-shadow:0 12px 40px #0006;font:400 14px/1.4 system-ui,-apple-system,BlinkMacSystemFont,\"Segoe UI\",Roboto,sans-serif;text-align:start;-webkit-font-smoothing:antialiased}" +
    ".head{display:flex;align-items:center;gap:4px;flex:none;padding-block:10px;padding-inline:16px 10px;font-weight:600;cursor:grab;touch-action:none;-webkit-user-select:none;user-select:none}.head:active{cursor:grabbing}.head>span{margin-inline-start:6px}.head span{flex:1}.head:focus-visible{outline:2px solid var(--zeph-ink,light-dark(#0b6580,#22d3ee));outline-offset:-2px}" +
    "svg{width:18px;height:18px;flex:none;stroke:currentColor;fill:none;stroke-width:1.8;stroke-linecap:round;stroke-linejoin:round}" +
    ".head svg,.row>svg{color:var(--zeph-dim,light-dark(#51617a,#a3b3cb))}" +
    "button{font:inherit;color:inherit;border:0;cursor:pointer}" +
    ".close{display:grid;place-items:center;width:32px;height:32px;padding:0;border-radius:var(--zeph-pill,20px);background:transparent}" +
    ".fold svg{transition:transform .15s ease-out}[data-folded=true] .fold svg{transform:rotate(180deg)}[data-folded=true] .body{display:none}" +
    ".top{flex:none;padding:0 8px 8px}.body{min-height:0;padding:0 8px 8px;overflow-y:auto;overscroll-behavior:contain;scrollbar-width:thin}" +
    "h2{margin:14px 8px 6px;font-size:12px;line-height:1.4;font-weight:600;color:var(--zeph-dim,light-dark(#51617a,#a3b3cb))}" +
    "h2:first-child{margin-top:6px}.row{display:flex;align-items:center;gap:12px;min-height:44px;padding:6px 8px;border-radius:calc(var(--zeph-radius,14px) - 8px)}.row+.row,.amt+.row{border-top:0}" +
    ".l{flex:1;min-width:0;text-wrap:pretty}.l small{display:block;margin-top:1px;font-size:12px;color:var(--zeph-dim,light-dark(#51617a,#a3b3cb))}" +
    ".main{padding:10px 12px;border-radius:calc(var(--zeph-radius,14px) - 4px);background:var(--zeph-hover,light-dark(#e2eaf5,#1b2940))}.main .l b{font-weight:600}" +
    ".value{direction:ltr;flex:none;min-width:52px;height:28px;padding:0 8px;border-radius:var(--zeph-pill,20px);background:transparent;color:var(--zeph-ink,light-dark(#0b6580,#22d3ee));font-size:12px;font-weight:600;font-variant-numeric:tabular-nums}" +
    ".value[aria-expanded=true]{background:color-mix(in srgb,var(--zeph-fill,#22d3ee) 16%,transparent)}" +
    ".sw{position:relative;flex:none;width:42px;height:24px;padding:0;border-radius:12px;background:var(--zeph-off,#71829b);transition:background-color .12s}" +
    ".sw::after{content:'';position:absolute;top:3px;inset-inline-start:3px;width:18px;height:18px;border-radius:50%;background:#fff;transition:transform .15s ease-out}" +
    ".sw[aria-checked=true]{background:var(--zeph-fill,light-dark(#0891b2,#22d3ee))}.sw[aria-checked=true]::after{background:#0b1220;transform:translateX(18px)}[dir=rtl] .sw[aria-checked=true]::after{transform:translateX(-18px)}" +
    ".amt{display:grid;grid-template-columns:auto 1fr;gap:6px 12px;align-items:center;padding-block:2px 12px;padding-inline:38px 12px;font-size:12px;color:var(--zeph-dim,light-dark(#51617a,#a3b3cb))}.amt input{width:100%;margin:0;accent-color:var(--zeph-fill,#0891b2)}" +
    "button:focus-visible,input:focus-visible{outline:2px solid var(--zeph-ink,light-dark(#0b6580,#22d3ee));outline-offset:2px}" +
    "@media(hover:hover){.close:hover,.row:not(.main):hover{background:var(--zeph-hover,light-dark(#e2eaf5,#1b2940))}.value:hover{background:color-mix(in srgb,var(--zeph-fill,#22d3ee) 16%,transparent)}}" +
    "@media(forced-colors:active){.sw{border:1px solid ButtonText}.sw::after{background:ButtonText}.sw[aria-checked=true]{background:Highlight}}" +
    "@media(prefers-reduced-motion:reduce){.sw,.sw::after,.fold svg{transition:none}}";

  function el(tag, props, kids) {
    var e = document.createElement(tag);
    Object.keys(props || {}).forEach(function (k) { if (k === "text") e.textContent = props[k]; else e.setAttribute(k, props[k]); });
    (kids || []).forEach(function (k) { e.appendChild(k); });
    return e;
  }
  function icon(name) {
    var mk = document.createElementNS
      ? function (t) { return document.createElementNS("http://www.w3.org/2000/svg", t); }
      : function (t) { return document.createElement(t); };
    var s = mk("svg"), p = mk("path");
    s.setAttribute("viewBox", "0 0 24 24");
    s.setAttribute("aria-hidden", "true");
    p.setAttribute("d", ICONS[name]);
    s.appendChild(p);
    return s;
  }
  function sw(obj, key, labelId) {
    var b = el("button", { "class": "sw", role: "switch", type: "button", "aria-labelledby": labelId });
    syncs.push(function () { b.setAttribute("aria-checked", String(!!obj[key])); });
    b.addEventListener("click", function () { obj[key] = !obj[key]; apply(); });
    return b;
  }
  function slider(obj, key, lo, hi, word, name) {
    var r = el("input", { type: "range", min: lo, max: hi, step: 1, "aria-label": name + ": " + L(word) });
    r.value = obj[key];
    r.addEventListener("input", function () { obj[key] = +r.value; apply(); });
    return [el("span", { text: L(word) }), r];
  }
  // One setting: icon, name and switch. `value` gives it a button with the
  // current amount, which opens the sliders under the row.
  function row(name, obj, key, value, sliders) {
    var id = "zeph-blur-" + name, kids = [icon(name), el("span", { "class": "l", id: id, text: L(name) })];
    var more = sliders && el("div", { "class": "amt", hidden: "" }, sliders);
    if (more) {
      var v = el("button", { "class": "value", type: "button", "aria-expanded": "false" });
      syncs.push(function () {
        v.textContent = value();
        v.setAttribute("aria-label", L(name) + ", " + L("amount") + ": " + value());
        v.hidden = !obj[key];
        if (!obj[key]) { more.hidden = true; v.setAttribute("aria-expanded", "false"); }
      });
      v.addEventListener("click", function () { more.hidden = !more.hidden; v.setAttribute("aria-expanded", String(!more.hidden)); });
      kids.push(v);
    }
    kids.push(sw(obj, key, id));
    var r = el("div", { "class": "row" }, kids);
    return more ? [r, more] : [r];
  }
  function sync() { syncs.forEach(function (f) { f(); }); }
  function populate(p) {
    syncs = [];
    if (p.replaceChildren) p.replaceChildren();
    else p.children = [];
    p.setAttribute("aria-label", L("title"));
    p.setAttribute("dir", window.__WR_LANG === "ar" ? "rtl" : "ltr");
    var x = el("button", { "class": "close", type: "button", "aria-label": L("close"), title: L("close") }, [icon("close")]);
    x.addEventListener("click", function () { show(false); });
    var fold = el("button", { "class": "close fold", type: "button" }, [icon("fold")]);
    fold.addEventListener("click", function () { folded = !folded; sync(); place(); });
    syncs.push(function () {
      p.setAttribute("data-folded", String(folded));
      ["aria-label", "title"].forEach(function (k) { fold.setAttribute(k, L(folded ? "unfold" : "fold")); });
    });
    var head = el("div", { "class": "head", title: L("move"), tabindex: "0", "aria-label": L("move") }, [icon("title"), el("span", { text: L("title") }), fold, x]);
    head.addEventListener("pointerdown", function (e) { if (!e.button && !e.target.closest("button")) drag(head, e); });
    head.addEventListener("keydown", nudge);
    p.appendChild(head);

    var body = el("div", { "class": "body" }), hint = el("small");
    function add(parts) { parts.forEach(function (part) { body.appendChild(part); }); }
    var main = sw(cfg, "on", "zeph-blur-on");
    main.setAttribute("aria-describedby", "zeph-blur-hint");
    hint.setAttribute("id", "zeph-blur-hint");
    syncs.push(function () { hint.textContent = L(cfg.on ? "isOn" : "isOff"); });
    p.appendChild(el("div", { "class": "top" }, [
      el("div", { "class": "row main" }, [el("span", { "class": "l" }, [el("b", { id: "zeph-blur-on", text: L("on") }), hint]), main])
    ]));
    first = main;

    add([el("h2", { text: L("what") })]);
    GROUPS.forEach(function (g) {
      var c = cfg.g[g.id];
      add(row(g.id, c, "on", g.amt && function () { return c.amt + " px"; }, g.amt && slider(c, "amt", 1, 30, "amount", L(g.id))));
    });
    add([el("h2", { text: L("more") })]);
    add(row("notif", cfg, "notif"));
    add(row("hover", cfg, "unblurHover"));
    add(row("idle", cfg.idle, "on", function () { return cfg.idle.secs + " s"; },
      slider(cfg.idle, "secs", 5, 600, "wait", L("idle")).concat(slider(cfg.idle, "amt", 1, 30, "amount", L("idle")))));
    add(row("still", cfg, "noTransition"));
    p.appendChild(body);
    sync();
  }
  function build() {
    panelRoot = el("div", { "data-zeph": "privacy" }); var root = panelRoot.attachShadow({ mode: "open" });
    panel = el("div", { "class": "panel", hidden: "", role: "dialog" });
    populate(panel);
    // WhatsApp's own shortcuts and "type anywhere to write" stay out of the panel.
    ["keydown", "keyup", "keypress"].forEach(function (type) {
      panelRoot.addEventListener(type, function (e) { e.stopPropagation(); });
    });
    // No permanent floating button: it covered WhatsApp's send button. The
    // panel opens with Cmd/Ctrl+Shift+P, or from Settings -> Privacy.
    root.append(el("style", { text: PANEL_CSS }), panel);
    document.documentElement.appendChild(panelRoot);
  }
  // The panel covers part of the chat: its title moves it, and it folds down to
  // the main switch. It always stays whole inside the window.
  function inside(p) {
    return {
      x: num(p.x, 12, Math.max(12, window.innerWidth - panel.offsetWidth - 12)),
      y: num(p.y, 12, Math.max(12, window.innerHeight - panel.offsetHeight - 12))
    };
  }
  function place() {
    if (cfg.pos.x < 0) return;
    var p = inside(cfg.pos);
    panel.style.inset = p.y + "px auto auto " + p.x + "px";
  }
  // The pointer drag needs a mouse; the arrow keys move the same panel for
  // anyone on a keyboard. Shift takes bigger steps.
  var NUDGE_STEP = 16;
  function nudge(e) {
    var dx = 0, dy = 0, step = e.shiftKey ? NUDGE_STEP * 4 : NUDGE_STEP;
    if (e.key === "ArrowLeft") dx = -step;
    else if (e.key === "ArrowRight") dx = step;
    else if (e.key === "ArrowUp") dy = -step;
    else if (e.key === "ArrowDown") dy = step;
    else return false;
    e.preventDefault();
    var base = inside(cfg.pos.x < 0 ? { x: 12, y: 12 } : cfg.pos);
    cfg.pos = inside({ x: base.x + dx, y: base.y + dy });
    place(); save();
    return true;
  }
  function drag(head, e) {
    var r = panel.getBoundingClientRect(), dx = e.clientX - r.left, dy = e.clientY - r.top;
    head.setPointerCapture(e.pointerId);
    head.onpointermove = function (m) { cfg.pos = inside({ x: m.clientX - dx, y: m.clientY - dy }); place(); };
    head.onlostpointercapture = function () { head.onpointermove = null; save(); };
  }
  window.addEventListener("resize", function () { if (panel && !panel.hidden) place(); });
  function show(open) {
    if (!panel) build();
    if (panel.hidden === !open) return;
    panel.hidden = !open;
    if (open) {
      folded = false; sync(); place();
      back = document.activeElement;
      if (first && first.focus) first.focus({ preventScroll: true });
    } else {
      // Not when the person already went on to write in a chat.
      if (back && back.focus && document.activeElement === panelRoot) back.focus({ preventScroll: true });
      back = null;
    }
  }

  // WhatsApp renames its hooks now and then, and a target that is gone blurs
  // nothing without a word. The log gets how many elements each group finds:
  // numbers only, and for a chat row with no preview its tags, roles and classes.
  var surveyTimer = 0, lastSurvey = "";
  function survey() {
    clearTimeout(surveyTimer);
    if (!cfg.on || !document.querySelectorAll) return;
    surveyTimer = setTimeout(function () {
      var row = document.querySelector("#pane-side [role='row'], #pane-side [role='listitem']"), t = window.__TAURI__;
      if (!row || !t || !t.core) return;
      var found = GROUPS.map(function (g) { return g.id + "=" + document.querySelectorAll(g.sel.join(",")).length; });
      var text = "privacy: rows=" + document.querySelectorAll("#pane-side [role='row'], #pane-side [role='listitem']").length + " " + found.join(" ");
      if (found.indexOf("preview=0") >= 0) text += " row: " + Array.prototype.slice.call(row.querySelectorAll("*"), 0, 40).map(function (e) {
        var id = e.getAttribute("data-testid"), role = e.getAttribute("role"), known = (e.getAttribute("class") || "").match(/\b_a[a-z0-9]{3}\b/g);
        return e.tagName.toLowerCase() + (role ? "[" + role + "]" : "") + (id ? "#" + id.replace(/[^a-z-]/gi, "").slice(0, 24) : "") + (known ? "." + known.join(".") : "");
      }).join(" ");
      if (text === lastSurvey) return;
      lastSurvey = text;
      t.core.invoke("dlog", { msg: text.slice(0, 900) }).catch(function () {});
    }, 4000);
  }

  var prevRelang = window.__wrRelang;
  window.__wrRelang = function () {
    if (typeof prevRelang === "function") prevRelang();
    if (panel) populate(panel);
  };

  window.__zephPrivacy = {
    // Returns the new state: Rust gives it to the other accounts.
    toggle: function () { cfg.on = !cfg.on; apply(); return cfg.on; },
    // A mode (Work, Personal) asks for the blur on or off.
    set: function (on) { if (cfg.on === !!on) return; cfg.on = !!on; apply(); },
    // The shortcut flips the panel, Settings asks for it open.
    panel: function (open) { show(open === undefined ? !panel || panel.hidden : open); },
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
      if (hideText) o.body = L("message");
      if (hideText || cfg.g.names.on || cfg.g.avatars.on) { delete o.icon; delete o.image; }
      return { title: title, options: o };
    }
  };
  window.addEventListener("keydown", function (e) {
    // Only the panel closes: the same Esc would also close the chat behind it.
    if (e.key === "Escape" && panel && !panel.hidden) { e.preventDefault(); e.stopImmediatePropagation(); show(false); return; }
    if (!(e.metaKey || e.ctrlKey) || !e.shiftKey || e.altKey) return;
    if (e.code === "KeyP") { e.preventDefault(); e.stopPropagation(); if (!e.repeat) window.__zephPrivacy.panel(); }
  }, true);
  function init() { build(); apply(); }
  // WebView2 runs init scripts before the parser creates <html>, so
  // documentElement can still be null here: waiting only on a non-null
  // documentElement skipped init() for good and the saved blur never applied
  // on Windows until it was toggled again.
  if (document.body) init(); else document.addEventListener("DOMContentLoaded", init, { once: true });
})();
