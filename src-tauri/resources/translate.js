// "Translate" on a message somebody sent: the translation appears under its text.
// Offered only once an AI service is set up in Settings (ai.rs), and only the
// message whose button was pressed leaves the page.
(function () {
  "use strict";
  if (location.origin !== "https://web.whatsapp.com" || window.__zephTranslate) return;
  var LANGS = ["pt-BR", "en", "es", "ar", "id"];
  var WORDS = {
    go: ["Traduzir", "Translate", "Traducir", "ترجمة", "Terjemahkan"],
    hide: ["Ocultar tradução", "Hide translation", "Ocultar traducción", "إخفاء الترجمة", "Sembunyikan terjemahan"],
    wait: ["Traduzindo…", "Translating…", "Traduciendo…", "جارٍ الترجمة…", "Menerjemahkan…"]
  };
  var CSS =
    "button{position:fixed;z-index:2147483000;min-height:28px;padding:0 12px;border:1px solid var(--zeph-line,#71829b);border-radius:var(--zeph-pill,14px);background:#fff;background:var(--zeph-card,#fff);color:#0b6580;color:var(--zeph-ink,#0b6580);font:600 12px/1 system-ui,-apple-system,\"Segoe UI\",Roboto,sans-serif;cursor:pointer;box-shadow:0 2px 8px #0003}" +
    "button:focus-visible{outline:2px solid var(--zeph-ink,#0891b2);outline-offset:2px}@media(hover:hover){button:hover{background:#e2eaf5;background:var(--zeph-hover,#e2eaf5)}}";
  var ready = false, asked = -1e9, pointed = null, over = null, host = null, button = null;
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

  // Its words and place follow the bubble, which grows with the translation.
  function label() {
    if (!button || !over) return;
    button.textContent = L(shown(over) ? "hide" : "go");
    var r = (textBox(over).closest("[data-pre-plain-text]") || over).getBoundingClientRect(), rtl = getComputedStyle(over).direction === "rtl";
    var x = rtl ? r.right - button.offsetWidth : r.left;
    button.style.left = Math.max(8, Math.min(x, window.innerWidth - button.offsetWidth - 8)) + "px";
    // Touches the bubble's lower edge, so the pointer gets there without leaving it.
    button.style.top = Math.max(8, Math.min(r.bottom - 4, window.innerHeight - 36)) + "px";
  }
  function hide() { over = null; if (host) host.hidden = true; }
  function show(bubble) {
    if (!host) {
      host = document.createElement("div");
      host.setAttribute("data-zeph", "translate");
      button = document.createElement("button");
      button.type = "button";
      button.title = "Alt+T";
      // Keeps the cursor in the message being written.
      button.addEventListener("mousedown", function (e) { e.preventDefault(); });
      button.addEventListener("click", function () { if (over) translate(over); });
      var style = document.createElement("style");
      style.textContent = CSS;
      host.attachShadow({ mode: "open" }).append(style, button);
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
  // Alt+T: the message in focus or under the pointer, else the last one received.
  window.addEventListener("keydown", function (e) {
    if (e.code !== "KeyT" || !e.altKey || e.ctrlKey || e.metaKey || e.shiftKey || e.repeat || e.isComposing) return;
    // On a Mac Option+T types a character.
    if (/Mac/.test(navigator.platform) && e.target && e.target.isContentEditable) return;
    check();
    if (!ready) return;
    var all = document.querySelectorAll("#main .message-in");
    var bubble = bubbleOf(document.activeElement) || over || Array.prototype.filter.call(all, textOf).pop();
    if (!bubble) return;
    e.preventDefault();
    e.stopImmediatePropagation();
    translate(bubble);
  }, true);

  window.__zephTranslate = { textOf: textOf, bubbleOf: bubbleOf };
})();
