"use strict";
// The mode menu, in a small window of its own (src-tauri/src/mode_menu.rs).
// It is built for each opening, so it always shows the current state.
(() => {
  const { invoke } = window.__TAURI__.core;
  const { menu, items, item, line, close, show, failed } = Popup;
  const CHECK = ["M20 6 9 17l-5-5"];
  const PEOPLE = ["M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2", "M22 21v-2a4 4 0 0 0-3-3.87", "M16 3.13a4 4 0 0 1 0 7.75", "M13 7a4 4 0 1 1-8 0a4 4 0 0 1 8 0"];

  function draw(state, accounts) {
    document.getElementById("title").textContent = t("Modo");
    const about = { lock: state.lock_enabled, hasWork: accounts.some((a) => a.work) };
    for (const mode of Object.keys(ZephModes.icons)) {
      const b = item("menuitemradio", ZephModes.icons[mode], ZephModes.name(mode), ZephModes.hint(mode, about));
      const check = ZephModes.svg(CHECK);
      check.setAttribute("class", "check");
      b.appendChild(check);
      b.dataset.mode = mode;
      b.setAttribute("aria-checked", String(mode === state.app_mode));
      b.onclick = () => (mode === state.app_mode ? Promise.resolve() : invoke("set_app_mode", { mode })).catch(() => {}).then(close);
    }
    // Without a work account, Work silences everything: offer the way out.
    if (!about.hasWork) {
      line();
      const b = item("menuitem", PEOPLE, t("Escolher contas de trabalho"));
      b.classList.add("action");
      b.onclick = () => invoke("open_app_panel", { section: "contas" }).catch(close);
    }
  }

  Promise.all([invoke("shell_state"), invoke("list_accounts")])
    .then(([state, accounts]) => {
      draw(state, accounts);
      return show(menu.querySelector("[aria-checked=true]") || items()[0]);
    })
    .catch(failed);
})();
