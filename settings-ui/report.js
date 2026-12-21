"use strict";
// Settings -> System -> Report a problem. report.rs builds the text with
// personal details hidden; this page shows it, copies it and opens GitHub's
// form. Nothing is sent from here.
(function () {
  const invoke = window.__TAURI__.core.invoke;
  const $ = (id) => document.getElementById(id);

  function fail(e) {
    $("report_error").textContent = String(e);
    $("report_error").hidden = false;
  }

  async function load() {
    try {
      const r = await invoke("bug_report");
      $("report_text").textContent = r.text;
      $("report_crash").hidden = !r.crashed;
      $("report_error").hidden = true;
      return r;
    } catch (e) {
      fail(e);
      return null;
    }
  }

  async function act(cmd) {
    try {
      await invoke(cmd);
    } catch (e) {
      fail(e);
    }
  }

  window.addEventListener("DOMContentLoaded", async () => {
    const button = $("report_copy");
    button.addEventListener("click", async () => {
      const r = await load(); // the log moves on; copy what it says now
      if (!r) return;
      const ok = await window.ZephCopy(r.text);
      button.textContent = ok ? t("Copiado ✓") : t("Selecione e copie");
      if (!ok) $("report_preview").open = true;
      setTimeout(() => (button.textContent = t("Copiar relatório")), 2000);
    });
    $("report_github").addEventListener("click", () => act("open_bug_report_page"));
    $("report_folder").addEventListener("click", () => act("open_log_folder"));
    $("report_preview").addEventListener("toggle", (e) => e.target.open && load());
    window.addEventListener("zeph:section", () => {
      if (window.ZephNav && window.ZephNav.current() === "sec-relatorio") load();
    });
    // After the crash prompt, Settings opens here once.
    const r = await load();
    if (r && r.focus && window.ZephNav) window.ZephNav.show("sec-relatorio");
  });
})();
