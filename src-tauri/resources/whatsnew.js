// "What's new" after an update, over WhatsApp (whatsnew.rs). Runs inside a
// function that gets `ReleaseNotes` (settings-ui/notes.js). Rust calls it every
// second until the notes are read, so it also survives a reload of the page.
"use strict";
if (location.origin !== "https://web.whatsapp.com" || window.__zephWhatsNew) return;
var WAVES = ["M7 11c6-4 11 3 19-1", "M6 18c6-4 13 3 21-1", "M9 25c6-4 9 2 15-1"];
var CSS =
  "dialog{color-scheme:var(--zeph-scheme,light dark);box-sizing:border-box;width:520px;max-width:calc(100vw - 32px);max-height:calc(100vh - 32px);padding:24px;border:1px solid var(--zeph-line,#24344e);border-radius:var(--zeph-radius,14px);background:var(--zeph-panel,var(--zeph-card,#131e31));backdrop-filter:var(--zeph-blur,none);color:var(--zeph-fg,#e8eef8);font:400 14px/1.5 system-ui,-apple-system,\"Segoe UI\",Roboto,sans-serif;text-align:start;box-shadow:0 16px 48px #0008}" +
  "dialog[open]{display:flex;flex-direction:column}dialog::backdrop{background:#0009}" +
  ".head{display:flex;align-items:center;gap:10px;margin:0 0 6px;color:var(--zeph-ink,#22d3ee);font-size:13px;font-weight:600;font-variant-numeric:tabular-nums}" +
  "svg{width:28px;height:28px;flex:none;fill:none;stroke:var(--zeph-fill,#22d3ee);stroke-width:3;stroke-linecap:round}path{stroke-dasharray:1}" +
  "h2{margin:4px 0 8px;font-size:18px;font-weight:600;text-wrap:balance}" +
  ".notes{flex:1;min-height:0;overflow-y:auto;overscroll-behavior:contain;font-size:13px;line-height:1.55;overflow-wrap:anywhere;scrollbar-width:thin}" +
  ".notes h4{margin:14px 0 4px;font-size:14px;font-weight:600}.notes p{margin:6px 0}.notes ul{margin:6px 0;padding-inline-start:20px}.notes strong{font-weight:600}.notes a{color:var(--zeph-ink,#22d3ee)}" +
  ".notes code{padding:1px 4px;border-radius:4px;background:var(--zeph-hover,#1b2940);font:12px ui-monospace,Consolas,monospace}" +
  ".end{display:flex;justify-content:flex-end;margin-top:20px}" +
  "button{min-height:40px;padding:0 20px;border:0;border-radius:var(--zeph-pill,20px);background:var(--zeph-fill,#22d3ee);color:#0b1220;font:600 14px/1 system-ui,-apple-system,\"Segoe UI\",Roboto,sans-serif;cursor:pointer}" +
  "button:focus-visible{outline:2px solid var(--zeph-ink,#22d3ee);outline-offset:2px}" +
  "@media(hover:hover){button:hover{filter:brightness(1.08)}}" +
  "@media(prefers-reduced-motion:no-preference){dialog[open]{animation:in var(--zeph-pulse,.25s) ease-out}path{animation:draw var(--zeph-pulse,.6s) ease-out both}}" +
  "@keyframes in{from{opacity:0;transform:translateY(8px)}}@keyframes draw{from{stroke-dashoffset:1}}";
var host = null, activeBox = null;

function el(tag, className, text) {
  var e = document.createElement(tag);
  if (className) e.className = className;
  if (text) e.textContent = text;
  return e;
}
function waves() {
  var ns = "http://www.w3.org/2000/svg", svg = document.createElementNS(ns, "svg");
  svg.setAttribute("viewBox", "0 0 34 34");
  svg.setAttribute("aria-hidden", "true");
  WAVES.forEach(function (d) {
    var p = document.createElementNS(ns, "path");
    p.setAttribute("d", d);
    p.setAttribute("pathLength", "1");
    svg.appendChild(p);
  });
  return svg;
}
function read() {
  if (!host) return;
  close();
  var t = window.__TAURI__;
  if (t && t.core) t.core.invoke("whats_new_seen").catch(function () {});
}
function close() {
  if (activeBox && activeBox.open) { try { activeBox.close(); } catch (e) {} }
  activeBox = null;
  if (host) host.remove();
  host = null;
}

// Over the chats, not over WhatsApp's loading screen: once the chat list is there,
// or the QR code of a signed-out account. After a minute and a half they open
// anyway, in case WhatsApp renamed both.
function loaded() {
  return !!document.querySelector("#pane-side, canvas") || performance.now() > 90000;
}

// `info` opens the notes (once), null closes them: read in another account.
window.__zephWhatsNew = function (info) {
  if (!info) return close();
  if (host && host.isConnected || !document.body || !loaded()) return;
  host = el("div");
  host.setAttribute("data-zeph", "whats-new");
  var root = host.attachShadow({ mode: "open" });
  var box = el("dialog"), head = el("p", "head"), title = el("h2", "", info.title);
  box.dir = info.rtl ? "rtl" : "ltr";
  box.setAttribute("aria-labelledby", "title");
  title.id = "title";
  head.append(waves(), "Zeph " + info.version);
  var notes = el("div", "notes"), end = el("div", "end"), ok = el("button", "", info.ok);
  notes.lang = "en";
  notes.dir = "ltr";
  notes.tabIndex = 0;
  notes.setAttribute("role", "region");
  notes.setAttribute("aria-label", info.title || "Zeph " + info.version);
  ReleaseNotes.render(document, notes, info.notes);
  ok.type = "button";
  ok.autofocus = true;
  ok.addEventListener("click", read);
  // Esc closes the notes, and WhatsApp's own shortcuts stay out of it.
  box.addEventListener("cancel", function (e) { e.preventDefault(); read(); });
  ["keydown", "keyup", "keypress"].forEach(function (type) {
    host.addEventListener(type, function (e) { e.stopPropagation(); });
  });
  end.append(ok);
  box.append(head, title, notes, end);
  root.append(el("style", "", CSS), box);
  document.documentElement.appendChild(host);
  activeBox = box;
  box.showModal();
  ok.focus();
};
