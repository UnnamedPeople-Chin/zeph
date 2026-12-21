"use strict";
// "What's new" after an update (whatsnew.rs): this version's changelog in a
// dialog, once. Closing it marks it read and, where Settings covers the chat,
// goes back to WhatsApp.
(function () {
  const invoke = window.__TAURI__.core.invoke;
  const WAVES = ["M7 11c6-4 11 3 19-1", "M6 18c6-4 13 3 21-1", "M9 25c6-4 9 2 15-1"];

  function el(tag, className, text) {
    const e = document.createElement(tag);
    if (className) e.className = className;
    if (text) e.textContent = text;
    return e;
  }

  // The logo's three waves, drawn in one after the other (style.css).
  function waveMark(className) {
    const ns = "http://www.w3.org/2000/svg";
    const svg = document.createElementNS(ns, "svg");
    svg.setAttribute("viewBox", "0 0 34 34");
    svg.setAttribute("aria-hidden", "true");
    svg.setAttribute("class", "wave-mark " + (className || ""));
    for (const d of WAVES) {
      const p = document.createElementNS(ns, "path");
      p.setAttribute("d", d);
      p.setAttribute("pathLength", "1");
      svg.appendChild(p);
    }
    return svg;
  }
  window.ZephWave = waveMark;
  window.ZephWhatsNew = (info) => show(info); // also for checking the dialog by hand

  function show(info) {
    const backdrop = el("div", "dlg-backdrop");
    const box = el("div", "dlg whats-new");
    box.setAttribute("role", "dialog");
    box.setAttribute("aria-modal", "true");
    box.setAttribute("aria-labelledby", "wn-title");
    const head = el("div", "wn-head");
    head.append(waveMark("is-drawing"), el("p", "wn-kicker", "Zeph " + info.version));
    const title = el("h2", null, t("Novidades desta versão"));
    title.id = "wn-title";
    const notes = el("div", "notes wn-notes");
    ReleaseNotes.render(document, notes, info.notes);
    const actions = el("div", "dlg-actions");
    const ok = el("button", null, t("Entendi"));
    ok.type = "button";
    actions.append(ok);
    box.append(head, title, notes, actions);
    backdrop.append(box);

    let done = false;
    async function close() {
      if (done) return;
      done = true;
      document.removeEventListener("keydown", onKey, true);
      backdrop.remove();
      try { await invoke("whats_new_seen"); } catch (e) {}
      const back = document.getElementById("back-to-chat");
      if (back && !back.hidden) back.click();
    }
    function onKey(e) {
      if (e.key === "Escape") { e.preventDefault(); close(); }
      else if (e.key === "Tab") { e.preventDefault(); ok.focus(); } // the only control
    }
    ok.addEventListener("click", close);
    document.addEventListener("keydown", onKey, true);
    document.body.append(backdrop);
    ok.focus();
  }

  window.addEventListener("DOMContentLoaded", async () => {
    try {
      const info = await invoke("whats_new");
      if (info) show(info);
    } catch (e) {} // locked or not pending: nothing to show
  });
})();
