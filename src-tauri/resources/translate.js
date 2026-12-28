// "Translate" on a message somebody sent: the translation appears under its text.
// "Summarize from here": that message and the ones after it, in a panel.
// "Translate into": the text being written, in the message box, before it is sent.
// Sending stays with the person.
// Offered only once an AI service is set up in Settings (ai.rs), and nothing
// leaves the page until one of the three is pressed.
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
    into: ["Traduzir para", "Translate into", "Traducir a", "ترجمة إلى", "Terjemahkan ke"],
    lang: ["Idioma da tradução", "Translation language", "Idioma de la traducción", "لغة الترجمة", "Bahasa terjemahan"],
    wait: ["Traduzindo…", "Translating…", "Traduciendo…", "جارٍ الترجمة…", "Menerjemahkan…"]
  };
  var CSS =
    ":host{position:fixed;z-index:2147483000}:host([hidden]){display:none}div{display:flex;gap:4px}" +
    "button{min-height:28px;padding:0 12px;border:1px solid var(--zeph-line,#71829b);border-radius:var(--zeph-pill,14px);background:#fff;background:var(--zeph-panel,var(--zeph-card,#fff));backdrop-filter:var(--zeph-blur,none);color:#0b6580;color:var(--zeph-ink,#0b6580);white-space:nowrap;font:600 12px/1 system-ui,-apple-system,\"Segoe UI\",Roboto,sans-serif;cursor:pointer;box-shadow:0 2px 8px #0003}" +
    "button:focus-visible{outline:2px solid var(--zeph-ink,#0891b2);outline-offset:2px}@media(hover:hover){button:hover{background:#e2eaf5;background:var(--zeph-hover,#e2eaf5)}}";
  var DRAFT_CSS = CSS +
    "div{align-items:center;padding:4px;border:1px solid var(--zeph-line,#d3deec);border-radius:var(--zeph-pill,18px);background:#fff;background:var(--zeph-panel,var(--zeph-card,#fff));backdrop-filter:var(--zeph-blur,none);box-shadow:0 2px 8px #0003}" +
    "button{border:0;box-shadow:none}button:disabled{opacity:.6;cursor:default}" +
    "select{min-height:28px;max-width:180px;padding:0 6px;border:0;border-radius:var(--zeph-pill,14px);background:#e2eaf5;background:var(--zeph-hover,#e2eaf5);color:#101b2d;color:var(--zeph-fg,#101b2d);font:600 12px/1 system-ui,-apple-system,\"Segoe UI\",Roboto,sans-serif;cursor:pointer}" +
    "select:focus-visible{outline:2px solid var(--zeph-ink,#0891b2);outline-offset:2px}option{background:#fff;background:var(--zeph-card,#fff)}option{color:#101b2d;color:var(--zeph-fg,#101b2d)}" +
    "p{margin:0;padding:0 8px;max-width:360px;font:400 12px/1.4 system-ui,-apple-system,\"Segoe UI\",Roboto,sans-serif;color:#101b2d;color:var(--zeph-fg,#101b2d)}p:empty{display:none}";
  // The host is the box itself, so the privacy blur can cover it like a chat.
  var PANEL_CSS =
    ":host{position:fixed;z-index:2147483000;top:72px;inset-inline-end:16px;width:380px;max-width:calc(100vw - 32px)}:host([hidden]){display:none}" +
    "section{display:flex;flex-direction:column;max-height:calc(100vh - 104px);background:#fff;background:var(--zeph-panel,var(--zeph-card,#fff));backdrop-filter:var(--zeph-blur,none);color:#101b2d;color:var(--zeph-fg,#101b2d);border:1px solid var(--zeph-line,#d3deec);border-radius:var(--zeph-radius,14px);box-shadow:0 12px 40px #0006;font:400 14px/1.5 system-ui,-apple-system,\"Segoe UI\",Roboto,sans-serif}" +
    "section:focus{outline:none}h2{margin:0;padding:14px 16px 0;font:inherit;font-weight:600;overflow-wrap:anywhere}" +
    ".note{margin:0;padding:2px 16px 0;font-size:12px;color:#51617a;color:var(--zeph-dim,#51617a)}" +
    ".text{margin:0;padding:10px 16px;overflow-y:auto;overscroll-behavior:contain;white-space:pre-wrap;overflow-wrap:anywhere;user-select:text;-webkit-user-select:text}" +
    ".end{display:flex;justify-content:flex-end;gap:8px;padding:0 12px 12px}[hidden]{display:none!important}" +
    "button{min-height:32px;padding:0 14px;border:0;border-radius:var(--zeph-pill,16px);background:#e2eaf5;background:var(--zeph-hover,#e2eaf5);color:inherit;font:inherit;font-weight:600;cursor:pointer}" +
    "button:focus-visible{outline:2px solid var(--zeph-ink,#0891b2);outline-offset:2px}";
  // ai.rs has the same limits.
  var MESSAGES = 150, CHARS = 10000;
  var INTO = ["en", "id", "es", "pt-BR", "ar", "zh-CN", "ja", "ko", "ru", "fr", "de", "tr", "vi", "th", "hi"];
  var ready = false, sums = false, sumButton = null, asked = -1e9, pointed = null, over = null, host = null, bar = null, button = null, panel = null, turn = 0, escaped = false, typed = null, again = 0;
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
      ready = !!r;
      sums = ready && r !== "translate"; // Google Translate cannot summarize
      placeDraft();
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
    old.setAttribute("role", failed ? "alert" : "status");
    old.style.fontStyle = failed ? "italic" : "";
    old.style.fontWeight = failed ? "600" : "";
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
    var from = all.indexOf(first);
    if (from < 0) return { lines: [], cut: false };
    for (var i = all.length - 1; i >= from; i--) {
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
      var copyTimer = 0;
      panel.copy.addEventListener("click", function () {
        var text = panel.text.textContent;
        var ok = function () {
          clearTimeout(copyTimer);
          panel.copy.textContent = L("copied");
          copyTimer = setTimeout(function () { panel.copy.textContent = L("copy"); }, 2000);
        };
        var fail = function () {
          try {
            var ta = document.createElement("textarea");
            ta.value = text;
            ta.style.cssText = "position:fixed;opacity:0";
            document.body.append(ta);
            ta.select();
            var copied = document.execCommand("copy");
            ta.remove();
            if (copied) { ok(); return; }
          } catch (e) {}
          panel.note.textContent = L("copy") + " — " + L("close");
        };
        if (navigator.clipboard && navigator.clipboard.writeText) {
          navigator.clipboard.writeText(text).then(ok, fail);
        } else { fail(); }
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
    var tb = textBox(over);
    var r = ((tb && tb.closest("[data-pre-plain-text]")) || over).getBoundingClientRect(), rtl = getComputedStyle(over).direction === "rtl";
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
      var isMac = /Mac/.test(navigator.platform || "");
      button = add(isMac ? "" : "Alt+T", translate);
      sumButton = add(isMac ? "" : "Alt+S", summarize);
      sumButton.textContent = L("sum");
      // Keeps the cursor in the message being written.
      bar.addEventListener("mousedown", function (e) { e.preventDefault(); });
      var style = document.createElement("style");
      style.textContent = CSS;
      host.attachShadow({ mode: "open" }).append(style, bar);
      document.documentElement.append(host);
    }
    over = bubble;
    sumButton.hidden = !sums;
    host.hidden = false;
    label();
  }

  // The message being written.
  function draftBox() { return document.querySelector("#main footer [contenteditable='true']"); }
  function draftOf(box) {
    var lines = box.querySelectorAll("p");
    var text = lines.length ? Array.prototype.map.call(lines, function (p) {
      return p.childNodes.length === 1 && p.firstChild.nodeName === "BR" ? "" : read(p);
    }).join("\n") : read(box);
    return text.replace(/[\u200b\ufeff]/g, "").trim();
  }
  function into() {
    var saved = null;
    try { saved = localStorage.getItem("zeph-translate-into"); } catch (e) {}
    return INTO.indexOf(saved) >= 0 ? saved : window.__WR_LANG === "en" ? "es" : "en";
  }
  function buildDraft() {
    var h = document.createElement("div"), root = h.attachShadow({ mode: "open" });
    h.setAttribute("data-zeph", "typed");
    h.dir = window.__WR_LANG === "ar" ? "rtl" : "ltr";
    root.innerHTML = "<style></style><div><button type=button></button><select></select><p role=status></p></div>";
    root.querySelector("style").textContent = DRAFT_CSS;
    typed = { host: h, go: root.querySelector("button"), to: root.querySelector("select"), note: root.querySelector("p"), busy: false };
    typed.go.textContent = L("into");
    if (!/Mac/.test(navigator.platform || "")) typed.go.title = "Alt+Shift+T";
    typed.to.setAttribute("aria-label", L("lang"));
    var names = new Intl.DisplayNames([window.__WR_LANG || "pt-BR"], { type: "language" });
    INTO.forEach(function (code) {
      var option = document.createElement("option");
      option.value = code;
      option.textContent = names.of(code);
      typed.to.append(option);
    });
    typed.to.value = into();
    typed.to.addEventListener("change", function () {
      try { localStorage.setItem("zeph-translate-into", typed.to.value); } catch (e) {}
      var box = draftBox();
      if (box) box.focus();
    });
    // Keeps the cursor in the message being written.
    typed.go.addEventListener("mousedown", function (e) { e.preventDefault(); });
    typed.go.addEventListener("click", translateDraft);
    document.documentElement.append(h);
  }
  // WhatsApp puts its own things above the box: bold and italic for selected text,
  // and suggestions while an "@name" or ":emoji" is typed.
  function taken(box) {
    var s = window.getSelection();
    if (!s || !s.anchorNode || !box.contains(s.anchorNode)) return false;
    if (!s.isCollapsed) return true;
    return s.anchorNode.nodeType === 3 && /(^|\s)[@:]\S*$/.test(s.anchorNode.nodeValue.slice(0, s.anchorOffset));
  }
  // Above the message box, while there is text in it and the cursor is there.
  function placeDraft() {
    clearTimeout(again);
    var box = ready && draftBox(), at = document.activeElement;
    var on = !!box && (box.contains(at) || !!typed && (at === typed.host || typed.busy)) && !!draftOf(box) && !taken(box);
    if (!on) { if (typed) typed.host.hidden = true; return; }
    if (!typed) buildDraft();
    typed.host.hidden = false;
    // Sending or deleting the text, or another chat, is not always an "input" event.
    again = setTimeout(placeDraft, 300);
    var r = box.getBoundingClientRect(), foot = box.closest("footer").getBoundingClientRect(), wide = typed.host.offsetWidth;
    var x = getComputedStyle(box).direction === "rtl" ? r.right - wide : r.left;
    typed.host.style.left = Math.max(8, Math.min(x, window.innerWidth - wide - 8)) + "px";
    typed.host.style.top = Math.max(8, foot.top - typed.host.offsetHeight - 6) + "px";
  }
  // WhatsApp's editor keeps its own copy of the text: it takes a paste, while text
  // written straight into the page is thrown away. Ctrl+Z brings the old text back.
  function replaceDraft(box, before, text) {
    box.focus();
    window.getSelection().selectAllChildren(box);
    // The editor hears about the selection a moment later.
    setTimeout(function () {
      if (!box.isConnected || draftOf(box) !== before) return;
      var data = new DataTransfer();
      data.setData("text/plain", text);
      var paste = new ClipboardEvent("paste", { clipboardData: data, bubbles: true, cancelable: true });
      if (box.dispatchEvent(paste)) document.execCommand("insertText", false, text);
    }, 50);
  }
  function translateDraft() {
    var box = draftBox(), before = box && draftOf(box);
    if (!before || !typed || typed.busy) return;
    var end = function (note) {
      typed.busy = typed.go.disabled = false;
      typed.note.textContent = note;
      placeDraft();
    };
    typed.busy = typed.go.disabled = true;
    typed.note.textContent = L("wait");
    placeDraft();
    invoke("translate_draft", { text: before, to: typed.to.value }).then(function (answer) {
      // Another chat, or a text that has moved on, keeps what it has.
      if (box.isConnected && draftBox() === box && draftOf(box) === before) replaceDraft(box, before, answer);
      end("");
    }, function (why) { end(String(why)); });
  }
  document.addEventListener("input", function (e) {
    if (!e.target || !e.target.isContentEditable) return;
    if (typed && !typed.busy) typed.note.textContent = "";
    check();
    placeDraft();
  }, true);
  document.addEventListener("selectionchange", placeDraft);
  ["focusin", "focusout"].forEach(function (type) {
    document.addEventListener(type, function () { check(); setTimeout(placeDraft); });
  });

  document.addEventListener("mouseover", function (e) {
    if (e.target === host) return;
    var bubble = pointed = bubbleOf(e.target);
    if (bubble) check();
    if (ready && bubble) { if (bubble !== over) show(bubble); } else hide();
  });
  function away() { pointed = null; hide(); }
  document.addEventListener("scroll", away, true);
  document.addEventListener("mouseleave", away);
  window.addEventListener("resize", function () { away(); placeDraft(); });
  // WhatsApp must not type or act on keys meant for the panel; on `window`, this
  // comes before its own listeners.
  ["keydown", "keypress", "keyup"].forEach(function (type) {
    window.addEventListener(type, function (e) {
      // Esc has moved the focus back to WhatsApp by the time it is let go.
      var rest = escaped && type === "keyup" && e.key === "Escape";
      if (typed && e.target === typed.host) {
        if (type === "keydown" && e.code === "KeyT" && e.altKey && e.shiftKey && !e.ctrlKey && !e.metaKey) return;
        e.stopImmediatePropagation();
        if (type === "keydown" && e.key === "Escape") {
          e.preventDefault();
          var box = draftBox();
          if (box) { escaped = true; box.focus(); }
        }
        return;
      }
      if (!rest && (!panel || e.target !== panel.host)) return;
      e.stopImmediatePropagation();
      if (rest) escaped = false;
      if (type === "keydown" && e.key === "Escape") { e.preventDefault(); escaped = true; closePanel(); }
    }, true);
  });
  // The message in focus or under the pointer, else: Alt+T takes the last one
  // received, Alt+S everything on the page.
  window.addEventListener("keydown", function (e) {
    if (e.code === "KeyT" && e.altKey && e.shiftKey && !e.ctrlKey && !e.metaKey && !e.repeat && !e.isComposing &&
      !/Mac/.test(navigator.platform) && typed && !typed.host.hidden) {
      e.preventDefault();
      e.stopImmediatePropagation();
      return translateDraft();
    }
    if ((e.code !== "KeyT" && e.code !== "KeyS") || !e.altKey || e.ctrlKey || e.metaKey || e.shiftKey || e.repeat || e.isComposing) return;
    // On a Mac Option+T and Option+S type a character.
    if (/Mac/.test(navigator.platform) && e.target && e.target.isContentEditable) return;
    check();
    if (!ready) return;
    var all = document.querySelectorAll("#main .message-in");
    var some = Array.prototype.filter.call(all, textOf), sum = e.code === "KeyS";
    if (sum && !sums) return;
    var bubble = bubbleOf(document.activeElement) || over || some[sum ? 0 : some.length - 1];
    if (!bubble) return;
    e.preventDefault();
    e.stopImmediatePropagation();
    if (sum) summarize(bubble); else translate(bubble);
  }, true);

  window.__zephTranslate = { textOf: textOf, linesFrom: linesFrom, draftOf: draftOf };
})();
