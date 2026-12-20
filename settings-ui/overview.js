"use strict";
// Settings -> Overview: one card per page with its current state. Each card reads
// its own source, so one failing command leaves the other cards right.
(function () {
  const invoke = window.__TAURI__.core.invoke;
  const ACCENT_NAMES = { breeze: "Breeze", ember: "Ember", iris: "Iris", moss: "Moss" };
  let busy = false;
  let again = false;

  function card(key, title, sub) {
    document.getElementById("ov_" + key).textContent = title;
    document.getElementById("ov_" + key + "_sub").textContent = sub;
  }

  function lockNote(lock) {
    if (!lock.enabled) return t("Crie uma senha para proteger suas conversas");
    if (lock.lock_on_launch) return t("Pede a senha ao iniciar");
    if (lock.lock_on_hide) return t("Bloqueia ao ocultar");
    if (lock.idle_secs > 0) return t("Bloqueia por inatividade");
    return t("Bloqueia só quando você pedir");
  }

  function themeNote(theme) {
    if (theme === "light") return t("Tema claro");
    if (theme === "dark") return t("Tema escuro");
    return t("Tema do sistema");
  }

  async function read(cmd, show, ...keys) {
    try {
      show(await invoke(cmd));
    } catch (e) {
      for (const key of keys) document.getElementById("ov_" + key + "_sub").textContent = t("Estado indisponível");
    }
  }

  async function refresh() {
    if (busy) { again = true; return; }
    busy = true;
    let autoCheck = true;
    await read("get_settings", (s) => {
      autoCheck = s.auto_update_check;
      card("alerts", s.notifications ? t("Avisos ligados") : t("Avisos desligados"),
        s.quiet_hours ? t("Não perturbe das {0} às {1}", [s.quiet_start, s.quiet_end]) : t("Não perturbe desligado"));
      card("look", ACCENT_NAMES[s.accent] || ACCENT_NAMES.breeze, themeNote(s.theme));
      card("system", s.autostart ? t("Inicia com o sistema") : t("Início manual"),
        s.close_to_tray ? t("Continua em segundo plano ao fechar") : t("Encerra ao fechar"));
    }, "alerts", "look", "system");
    await Promise.all([
      read("list_accounts", (accounts) => {
        const first = accounts.find((a) => a.is_default);
        card("accounts", accounts.length === 1 ? t("1 conta") : t("{0} contas", [accounts.length]),
          first ? t("{0} abre primeiro", [first.name]) : "");
      }, "accounts"),
      read("get_lock_status", (lock) => {
        card("privacy", lock.enabled ? t("Bloqueio ligado") : t("Bloqueio desligado"), lockNote(lock));
      }, "privacy"),
      read("get_update_status", (s) => {
        card("update", t("Versão {0}", [s.current]),
          s.newer && s.latest ? t("A versão {0} está disponível", [s.latest.version])
            : autoCheck ? t("Verificação automática ligada") : t("Verificação automática desligada"));
      }, "update"),
    ]);
    busy = false;
    if (again) { again = false; refresh(); }
  }

  function refreshIfShown() {
    if (window.ZephNav.current() === "sec-inicio") refresh();
  }

  for (const type of ["zeph:section", "zeph:settings-saved", "focus", "i18n"]) {
    window.addEventListener(type, refreshIfShown);
  }
  const ev = window.__TAURI__.event;
  if (ev) ev.listen("zeph-update-status", refreshIfShown).catch(() => {});
  refreshIfShown();
})();
