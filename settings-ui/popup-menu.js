"use strict";
// What Zeph's own menus share (mode-menu.js, tray-menu.js): a row, the keyboard,
// and telling src-tauri/src/mode_menu.rs how big the menu came out.
const Popup = (() => {
  const { invoke } = window.__TAURI__.core;
  const menu = document.getElementById("menu");
  const items = () => [...menu.querySelectorAll("button")];
  const close = () => invoke("close_mode_menu").catch(() => {});

  // An icon as a list of paths, or an element of its own.
  function item(role, icon, name, hint, parent = menu) {
    const b = document.createElement("button");
    b.type = "button";
    b.tabIndex = -1;
    b.setAttribute("role", role);
    const text = document.createElement("span");
    text.style.minWidth = 0;
    for (const [className, value] of [["name", name], ["hint", hint]]) {
      if (!value) continue;
      const span = document.createElement("span");
      span.className = className;
      span.textContent = value;
      text.appendChild(span);
    }
    b.append(Array.isArray(icon) ? ZephModes.svg(icon) : icon, text);
    parent.appendChild(b);
    return b;
  }

  function line() {
    const el = document.createElement("div");
    el.className = "sep";
    el.setAttribute("role", "separator");
    menu.appendChild(el);
  }

  const colour = (value) => {
    // color-mix() and light-dark() come back as "rgb()" or "color(srgb 0-1 …)".
    const n = value.match(/[\d.]+/g).slice(0, 3).map(Number);
    return n.map((v) => Math.round(value.startsWith("color(") ? v * 255 : v));
  };

  document.addEventListener("keydown", (e) => {
    document.documentElement.toggleAttribute("data-keys", true);
    // A row of choices side by side is one stop; left and right move inside it.
    const here = document.activeElement, row = here && here.closest("[data-row]");
    const side = row && { ArrowRight: 1, ArrowLeft: -1 }[e.key];
    if (side) {
      const all = [...row.children], step = document.dir === "rtl" ? -side : side;
      e.preventDefault();
      all.at((all.indexOf(here) + step) % all.length).focus();
      return;
    }
    const all = items().filter((b) => {
      const its = b.closest("[data-row]");
      return !its || (its === row ? b === here : b === (its.querySelector("[aria-checked=true]") || its.firstElementChild));
    });
    const at = all.indexOf(here);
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

  // Everything is drawn: Zeph sizes the window to it, places it and shows it.
  function show(first) {
    if (first && first.dataset && first.dataset.keys) document.documentElement.toggleAttribute("data-keys", true);
    if (first) first.focus();
    return invoke("mode_menu_ready", {
      page: {
        height: menu.getBoundingClientRect().height,
        background: colour(getComputedStyle(document.body).backgroundColor),
        border: colour(getComputedStyle(menu).borderTopColor),
      },
    });
  }

  function failed(e) {
    console.error("menu:", e);
    close();
  }

  return { menu, items, item, line, close, show, failed };
})();
