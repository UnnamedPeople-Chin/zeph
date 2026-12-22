"use strict";
// The mode menu, in a small window of its own (src-tauri/src/mode_menu.rs).
// It is built for each opening, so it always shows the current state.
(() => {
  const { invoke } = window.__TAURI__.core;
  const menu = document.getElementById("menu");
  const CHECK = ["M20 6 9 17l-5-5"];
  const PEOPLE = ["M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2", "M22 21v-2a4 4 0 0 0-3-3.87", "M16 3.13a4 4 0 0 1 0 7.75", "M13 7a4 4 0 1 1-8 0a4 4 0 0 1 8 0"];
  const items = () => [...menu.querySelectorAll("button")];
  const close = () => invoke("close_mode_menu").catch(() => {});

  function item(role, icon, name, hint) {
    const b = document.createElement("button");
    b.type = "button";
    b.tabIndex = -1;
    b.setAttribute("role", role);
    const text = document.createElement("span");
    for (const [className, value] of [["name", name], ["hint", hint]]) {
      if (!value) continue;
      const span = document.createElement("span");
      span.className = className;
      span.textContent = value;
      text.appendChild(span);
    }
    b.append(ZephModes.svg(icon), text);
    menu.appendChild(b);
    return b;
  }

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
      const line = document.createElement("div");
      line.className = "sep";
      line.setAttribute("role", "separator");
      menu.appendChild(line);
      const b = item("menuitem", PEOPLE, t("Escolher contas de trabalho"));
      b.classList.add("action");
      b.onclick = () => invoke("open_app_panel", { section: "contas" }).catch(close);
    }
  }

  const colour = (value) => {
    // color-mix() and light-dark() come back as "rgb()" or "color(srgb 0-1 …)".
    const n = value.match(/[\d.]+/g).slice(0, 3).map(Number);
    return n.map((v) => Math.round(value.startsWith("color(") ? v * 255 : v));
  };

  document.addEventListener("keydown", (e) => {
    document.documentElement.toggleAttribute("data-keys", true);
    const all = items(), at = all.indexOf(document.activeElement);
    const to = { ArrowDown: at + 1, ArrowUp: at < 0 ? -1 : at - 1, Home: 0, End: -1 }[e.key];
    if (to !== undefined) {
      e.preventDefault();
      all.at(to % all.length).focus();
    } else if (e.key === "Escape" || e.key === "Tab") {
      e.preventDefault();
      close();
    }
  });
  // As in any menu, the pointer and the arrow keys move the same highlight.
  menu.addEventListener("pointermove", (e) => {
    const b = e.target.closest("button");
    if (!b || b === document.activeElement) return;
    document.documentElement.removeAttribute("data-keys");
    b.focus();
  });
  document.addEventListener("contextmenu", (e) => e.preventDefault());

  Promise.all([invoke("shell_state"), invoke("list_accounts")])
    .then(([state, accounts]) => {
      draw(state, accounts);
      (menu.querySelector("[aria-checked=true]") || items()[0]).focus();
      return invoke("mode_menu_ready", {
        page: {
          height: menu.getBoundingClientRect().height,
          background: colour(getComputedStyle(document.body).backgroundColor),
          border: colour(getComputedStyle(menu).borderTopColor),
        },
      });
    })
    .catch((e) => {
      console.error("mode menu:", e);
      close();
    });
})();
