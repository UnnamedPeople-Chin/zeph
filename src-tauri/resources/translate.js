// "Translate" on a message somebody sent: the translation appears under its text.
// "Summarize from here": that message and the ones after it, in a panel.
// Offered only once an AI service is set up in Settings (ai.rs), and nothing
// leaves the page until one of the two is pressed.
(function () {
  "use strict";
  if (location.origin !== "https://web.whatsapp.com" || window.__zephTranslate) return;
  var LANGS = ["pt-BR", "en", "es", "ar", "id"];
  var WORDS = {
    go: ["Traduzir", "Translate", "Traducir", "ترجمة", "Terjemahkan"],
    hide: ["Ocultar tradução", "Hide translation", "Ocultar traducción", "إخفاء الترجمة", "Sembunyikan terjemahan"],
    sum: ["Resumir daqui", "Summarize from here", "Resumir desde aquí", "التلخيص من هنا", "Ringkas dari sini"],
    title: ["Resumo da conversa", "Chat summary", "Resumen del chat", "ملخص الدردشة", "Ringkasan chat"],
    reading: ["Resumindo… Mensagens: {0}", "Summarizing… Messages: {0}", "Resumiendo… Mensajes: {0}", "جارٍ التلخيص… الرسائل: {0}", "Meringkas… Pesan: {0}"],
    count: ["Mensagens: {0}. A IA pode errar.", "Messages: {0}. AI can be wrong.", "Mensajes: {0}. La IA puede equivocarse.", "الرسائل: {0}. قد يخطئ الذكاء الاصطناعي.", "Pesan: {0}. AI bisa salah."],
    newest: ["Só as {0} mensagens mais recentes couberam. A IA pode errar.", "Only the newest {0} messages fit. AI can be wrong.", "Solo cupieron los {0} mensajes más recientes. La IA puede equivocarse.", "اتسع المجال لأحدث {0} رسالة فقط. قد يخطئ الذكاء الاصطناعي.", "Hanya {0} pesan terbaru yang muat. AI bisa salah."],
    copy: ["Copiar", "Copy", "Copiar", "نسخ", "Salin"],
    copied: ["Copiado", "Copied", "Copiado", "تم النسخ", "Tersalin"],
    close: ["Fechar", "Close", "Cerrar", "إغلاق", "Tutup"],
    wait: ["Traduzindo…", "Translating…", "Traduciendo…", "جارٍ الترجمة…", "Menerjemahkan…"]
  };
  var CSS =
    ":host{position:fixed;z-index:2147483000}:host([hidden]){display:none}div{display:flex;gap:4px}" +
    "button{min-height:28px;padding:0 12px;border:1px solid var(--zeph-line,#71829b);border-radius:var(--zeph-pill,14px);background:#fff;background:var(--zeph-card,#fff);color:#0b6580;color:var(--zeph-ink,#0b6580);white-space:nowrap;font:600 12px/1 system-ui,-apple-system,\"Segoe UI\",Roboto,sans-serif;cursor:pointer;box-shadow:0 2px 8px #0003}" +
    "button:focus-visible{outline:2px solid var(--zeph-ink,#0891b2);outline-offset:2px}@media(hover:hover){button:hover{background:#e2eaf5;background:var(--zeph-hover,#e2eaf5)}}";
  // The host is the box itself, so the privacy blur can cover it like a chat.
  var PANEL_CSS =
    ":host{position:fixed;z-index:2147483000;top:72px;inset-inline-end:16px;width:380px;max-width:calc(100vw - 32px)}:host([hidden]){display:none}" +
    "section{display:flex;flex-direction:column;max-height:calc(100vh - 104px);background:#fff;background:var(--zeph-card,#fff);color:#101b2d;color:var(--zeph-fg,#101b2d);border:1px solid var(--zeph-line,#d3deec);border-radius:var(--zeph-radius,14px);box-shadow:0 12px 40px #0006;font:400 14px/1.5 system-ui,-apple-system,\"Segoe UI\",Roboto,sans-serif}" +
    "section:focus{outline:none}h2{margin:0;padding:14px 16px 0;font:inherit;font-weight:600;overflow-wrap:anywhere}" +
    ".note{margin:0;padding:2px 16px 0;font-size:12px;color:#51617a;color:var(--zeph-dim,#51617a)}" +
    ".text{margin:0;padding:10px 16px;overflow-y:auto;overscroll-behavior:contain;white-space:pre-wrap;overflow-wrap:anywhere;user-select:text;-webkit-user-select:text}" +
    ".end{display:flex;justify-content:flex-end;gap:8px;padding:0 12px 12px}[hidden]{display:none!important}" +
    "button{min-height:32px;padding:0 14px;border:0;border-radius:var(--zeph-pill,16px);background:#e2eaf5;background:var(--zeph-hover,#e2eaf5);color:inherit;font:inherit;font-weight:600;cursor:pointer}" +
    "button:focus-visible{outline:2px solid var(--zeph-ink,#0891b2);outline-offset:2px}";
  // ai.rs has the same limits.
  var MESSAGES = 150, CHARS = 10000;
  var ready = false, asked = -1e9, pointed = null, over = null, host = null, bar = null, button = null, panel = null, turn = 0, escaped = false;
  var done = new Map(); // text -> translation, for messages WhatsApp takes out of the page and puts back

  function L(word) { return WORDS[word][Math.max(0, LANGS.indexOf(window.__WR_LANG || "pt-BR"))]; }
  function invoke(name, args) {
    var t = window.__TAURI__;
    return t && t.core ? t.core.invoke(name, args) : Promise.reject("no bridge");
  }
  // Setting it up, or turning it off, takes effect without a reload.
  function check() {
    if (performance.now() - asked < 5000) return;
    asked = performance.now();
    invoke("translate_ready").then(function (r) {
      ready = r === true;
      if (!ready) hide();
      else if (!over && pointed && pointed.isConnected) show(pointed); // the pointer was there first
    }).catch(function () {});
  }

  function bubbleOf(e) {
    if (!e || !e.closest) return null;
    var row = e.closest("#main .message-in") || e.closest("#main [data-id]");
    if (row && !row.matches(".message-in")) row = row.querySelector(".message-in");
    return row && textOf(row) ? row : null;
  }
  // The message's own text, not the one it quotes.
  function textBox(bubble) {
    return Array.prototype.find.call(bubble.querySelectorAll(".copyable-text .selectable-text, .selectable-text.copyable-text"), function (e) {
      return !e.closest("[data-testid='quoted-message'], .quoted-mention, [contenteditable='true'], [data-zeph]");
    }) || null;
  }
  // Emoji are pictures here; their `alt` is the character.
  function read(node) {
    if (node.nodeType === 3) return node.nodeValue;
    if (node.nodeType !== 1 || node.hasAttribute("data-zeph")) return "";
    if (node.nodeName === "IMG") return node.getAttribute("alt") || "";
    if (node.nodeName === "BR") return "\n";
    return Array.prototype.map.call(node.childNodes, read).join("");
  }
  function textOf(bubble) {
    var box = textBox(bubble);
    return box ? read(box).trim() : "";
  }
  function shown(bubble) { return bubble.querySelector("[data-zeph='translation']"); }

  function put(bubble, text, failed) {
    var box = textBox(bubble), old = shown(bubble);
    if (!box) return;
    if (!old) {
      old = document.createElement("div");
      old.setAttribute("data-zeph", "translation");
      old.setAttribute("role", "status");
      old.dir = "auto";
      old.style.cssText = "margin:6px 0 4px;padding-top:6px;border-top:1px solid color-mix(in srgb,currentColor 25%,transparent);white-space:pre-wrap;overflow-wrap:anywhere;user-select:text";
      box.after(old);
    }
    old.style.fontStyle = failed ? "italic" : "";
    old.textContent = text;
  }
  function translate(bubble) {
    var old = shown(bubble), text = textOf(bubble);
    if (old) { old.remove(); return label(); }
    if (!text) return;
    if (done.has(text)) { put(bubble, done.get(text)); return label(); }
    put(bubble, L("wait"));
    label();
    invoke("translate_message", { text: text }).then(function (answer) {
      if (done.size >= 200) done.delete(done.keys().next().value);
      done.set(text, answer);
      if (bubble.isConnected && shown(bubble) && textOf(bubble) === text) { put(bubble, answer); label(); }
    }, function (why) {
      if (bubble.isConnected && shown(bubble)) { put(bubble, String(why), true); label(); }
    });
  }

  // "Name: text", oldest first, from `first` to the newest message on the page. When
  // they don't all fit, the oldest go.
  function linesFrom(first) {
    var all = Array.prototype.slice.call(document.querySelectorAll("#main .message-in, #main .message-out"));
    var lines = [], size = 0, cut = false;
    for (var i = all.length - 1; i >= Math.max(0, all.indexOf(first)); i--) {
      var text = textOf(all[i]).replace(/\s+/g, " ");
      if (!text) continue;
      var info = all[i].querySelector("[data-pre-plain-text]");
      var name = info && /^\[[^\]]*\]\s*(.*?):\s*$/.exec(info.getAttribute("data-pre-plain-text"));
      var line = (name ? name[1] + ": " : "") + text;
      if (lines.length === MESSAGES || size + line.length > CHARS) {
        cut = true;
        if (!lines.length) lines.push(line.slice(0, CHARS));
        break;
      }
      size += line.length;
      lines.push(line);
    }
    return { lines: lines.reverse(), cut: cut };
  }
  function closePanel() {
    turn++; // an answer still on its way is no longer wanted
    if (!panel || panel.host.hidden) return;
    panel.host.hidden = true;
    if (panel.back && panel.back.isConnected) panel.back.focus();
  }
  function openPanel() {
    if (!panel) {
      var h = document.createElement("div"), root = h.attachShadow({ mode: "open" });
      h.setAttribute("data-zeph", "summary");
      root.innerHTML = "<style></style><section role=dialog tabindex=-1 aria-labelledby=t><h2 id=t></h2><p class=note role=status></p><p class=text dir=auto tabindex=0></p><div class=end><button type=button class=copy></button><button type=button class=close></button></div></section>";
      root.querySelector("style").textContent = PANEL_CSS;
      var q = function (s) { return root.querySelector(s); };
      panel = { host: h, box: q("section"), title: q("h2"), note: q(".note"), text: q(".text"), copy: q(".copy"), close: q(".close") };
      panel.close.addEventListener("click", closePanel);
      panel.copy.addEventListener("click", function () {
        navigator.clipboard.writeText(panel.text.textContent).then(function () { panel.copy.textContent = L("copied"); }, function () {});
      });
      document.documentElement.append(h);
    }
    var chat = document.querySelector("#main header span[dir='auto']");
    panel.host.dir = window.__WR_LANG === "ar" ? "rtl" : "ltr";
    panel.title.textContent = L("title") + (chat && chat.textContent ? " · " + chat.textContent : "");
    panel.close.textContent = L("close");
    panel.copy.textContent = L("copy");
    if (panel.host.hidden || !panel.back) panel.back = document.activeElement;
    panel.host.hidden = false;
    panel.box.focus({ preventScroll: true });
  }
  function summarize(bubble) {
    var part = linesFrom(bubble), mine = ++turn;
    if (!part.lines.length) return;
    openPanel();
    panel.text.hidden = panel.copy.hidden = true;
    panel.note.textContent = L("reading").replace("{0}", part.lines.length);
    invoke("summarize_chat", { lines: part.lines }).then(function (answer) {
      if (mine !== turn) return;
      panel.text.textContent = answer;
      panel.text.hidden = panel.copy.hidden = false;
      panel.note.textContent = L(part.cut ? "newest" : "count").replace("{0}", part.lines.length);
    }, function (why) { if (mine === turn) panel.note.textContent = String(why); });
  }

  // Its words and place follow the bubble, which grows with the translation.
  function label() {
    if (!button || !over) return;
    button.textContent = L(shown(over) ? "hide" : "go");
    var r = (textBox(over).closest("[data-pre-plain-text]") || over).getBoundingClientRect(), rtl = getComputedStyle(over).direction === "rtl";
    var x = rtl ? r.right - host.offsetWidth : r.left;
    host.style.left = Math.max(8, Math.min(x, window.innerWidth - host.offsetWidth - 8)) + "px";
    // Touches the bubble's lower edge, so the pointer gets there without leaving it.
    host.style.top = Math.max(8, Math.min(r.bottom - 4, window.innerHeight - 36)) + "px";
  }
  function hide() { over = null; if (host) host.hidden = true; }
  function show(bubble) {
    if (!host) {
      host = document.createElement("div");
      host.setAttribute("data-zeph", "translate");
      bar = document.createElement("div");
      var add = function (key, action) {
        var b = document.createElement("button");
        b.type = "button";
        b.title = key;
        b.addEventListener("click", function () { if (over) action(over); });
        bar.append(b);
        return b;
      };
      button = add("Alt+T", translate);
      add("Alt+S", summarize).textContent = L("sum");
      // Keeps the cursor in the message being written.
      bar.addEventListener("mousedown", function (e) { e.preventDefault(); });
      var style = document.createElement("style");
      style.textContent = CSS;
      host.attachShadow({ mode: "open" }).append(style, bar);
      document.documentElement.append(host);
    }
    over = bubble;
    host.hidden = false;
    label();
  }

  document.addEventListener("mouseover", function (e) {
    if (e.target === host) return;
    var bubble = pointed = bubbleOf(e.target);
    if (bubble) check();
    if (ready && bubble) { if (bubble !== over) show(bubble); } else hide();
  });
  function away() { pointed = null; hide(); }
  document.addEventListener("scroll", away, true);
  document.documentElement && document.documentElement.addEventListener("mouseleave", away);
  window.addEventListener("resize", away);
  // WhatsApp must not type or act on keys meant for the panel; on `window`, this
  // comes before its own listeners.
  ["keydown", "keypress", "keyup"].forEach(function (type) {
    window.addEventListener(type, function (e) {
      // Esc has moved the focus back to WhatsApp by the time it is let go.
      var rest = escaped && type === "keyup" && e.key === "Escape";
      if (!rest && (!panel || e.target !== panel.host)) return;
      e.stopImmediatePropagation();
      if (rest) escaped = false;
      if (type === "keydown" && e.key === "Escape") { e.preventDefault(); escaped = true; closePanel(); }
    }, true);
  });
  // The message in focus or under the pointer, else: Alt+T takes the last one
  // received, Alt+S everything on the page.
  window.addEventListener("keydown", function (e) {
    if ((e.code !== "KeyT" && e.code !== "KeyS") || !e.altKey || e.ctrlKey || e.metaKey || e.shiftKey || e.repeat || e.isComposing) return;
    // On a Mac Option+T and Option+S type a character.
    if (/Mac/.test(navigator.platform) && e.target && e.target.isContentEditable) return;
    check();
    if (!ready) return;
    var all = document.querySelectorAll("#main .message-in");
    var some = Array.prototype.filter.call(all, textOf), sum = e.code === "KeyS";
    var bubble = bubbleOf(document.activeElement) || over || some[sum ? 0 : some.length - 1];
    if (!bubble) return;
    e.preventDefault();
    e.stopImmediatePropagation();
    if (sum) summarize(bubble); else translate(bubble);
  }, true);

  window.__zephTranslate = { textOf: textOf, linesFrom: linesFrom };
})();
