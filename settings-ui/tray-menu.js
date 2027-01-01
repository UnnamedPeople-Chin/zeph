"use strict";
// The menu of the tray icon on Windows. macOS and Linux keep the system's (tray.rs),
// with the same choices.
(() => {
  const { invoke } = window.__TAURI__.core;
  const { menu, items, item, line, show, failed } = Popup;
  const ICONS = {
    accounts: ["M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2", "M22 21v-2a4 4 0 0 0-3-3.87", "M16 3.13a4 4 0 0 1 0 7.75", "M13 7a4 4 0 1 1-8 0a4 4 0 0 1 8 0"],
    settings: ["M4 7h9", "M17 7h3", "M4 17h3", "M11 17h9", "M17 7a2 2 0 1 1-4 0a2 2 0 0 1 4 0", "M11 17a2 2 0 1 1-4 0a2 2 0 0 1 4 0"],
    reload: ["M21 12a9 9 0 1 1-2.64-6.36L21 8", "M21 3v5h-5"],
    update: ["M12 4v11", "M7 10l5 5 5-5", "M5 20h14"],
    lock: ["M6 11h12a1 1 0 0 1 1 1v8a1 1 0 0 1-1 1H6a1 1 0 0 1-1-1v-8a1 1 0 0 1 1-1z", "M8 11V7a4 4 0 0 1 8 0v4"],
    unlock: ["M6 11h12a1 1 0 0 1 1 1v8a1 1 0 0 1-1 1H6a1 1 0 0 1-1-1v-8a1 1 0 0 1 1-1z", "M8 11V7a4 4 0 0 1 7.6-1.7"],
    relaunch: ["M3 12a9 9 0 0 1 15-6.7L21 8", "M21 3v5h-5", "M21 12a9 9 0 0 1-15 6.7L3 16", "M3 21v-5h5"],
    quit: ["M9 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h4", "M16 17l5-5-5-5", "M21 12H9"],
  };
  // tray.rs does it, as for the system's menu, and closes this one.
  const pick = (id) => () => invoke("tray_menu_pick", { id }).catch(failed);
  const choice = (id, name) => {
    const b = item("menuitem", ICONS[id], name);
    b.onclick = pick(id);
    return b;
  };

  function group(id, label) {
    const g = document.createElement("div");
    g.id = id;
    g.setAttribute("role", "group");
    g.setAttribute("aria-label", label);
    menu.appendChild(g);
    return g;
  }

  function face(a) {
    const box = document.createElement("span");
    box.className = "face";
    box.setAttribute("aria-hidden", "true");
    if (a.photo) {
      const img = document.createElement("img");
      img.src = a.photo;
      img.alt = "";
      box.appendChild(img);
    } else {
      box.dataset.tint = String(a.color ?? 0);
      box.textContent = Profiles.initial(a.name);
    }
    return box;
  }

  function draw(s) {
    if (s.locked) {
      // No names and no counts while Zeph is locked.
      const title = document.createElement("h1");
      title.setAttribute("role", "presentation");
      title.textContent = t("Aplicativo bloqueado");
      menu.appendChild(title);
      choice("unlock", t("Desbloquear"));
    } else {
      const list = group("accounts", t("Contas"));
      for (const a of s.accounts) {
        const b = item("menuitem", face(a), a.name, "", list);
        const count = Profiles.badgeText(a.unread);
        b.title = a.name;
        if (a.id === s.active) b.setAttribute("aria-current", "true");
        if (count) {
          const badge = document.createElement("span");
          badge.className = "badge";
          badge.textContent = count;
          b.appendChild(badge);
          b.setAttribute("aria-label", a.unread === 1 ? `${a.name} · ${t("1 conversa não lida")}` : `${a.name} · ${a.unread} ${t("conversas não lidas")}`);
        }
        b.onclick = pick("acct:" + a.id);
      }
      line();
      const modes = group("modes", t("Modo"));
      modes.dataset.row = "";
      for (const mode of Object.keys(ZephModes.icons)) {
        const b = item("menuitemradio", ZephModes.icons[mode], ZephModes.name(mode), "", modes);
        b.setAttribute("aria-checked", String(mode === s.mode));
        b.title = ZephModes.hint(mode, { lock: s.lock, hasWork: s.accounts.some((a) => a.work) });
        b.onclick = pick("mode:" + mode);
      }
      line();
      if (s.update) choice("update", t("Atualizar para {0}", [s.update])).classList.add("action");
      choice("accounts", t("Contas"));
      choice("settings", t("Configurações"));
      choice("reload", t("Recarregar conta"));
    }
    line();
    if (!s.locked && s.lock) choice("lock", t("Bloquear agora"));
    choice("relaunch", t("Reiniciar o app"));
    choice("quit", t("Sair"));
  }

  invoke("tray_menu_state").then((s) => {
    draw(s);
    return show(menu.querySelector("[aria-current]") || items()[0]);
  }).catch(failed);
})();
