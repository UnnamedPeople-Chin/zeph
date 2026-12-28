"use strict";
// Settings → System → Extensions (Windows). Nothing here takes effect before a
// restart, see extensions.rs, so each row says what it is waiting for.
(function () {
  const invoke = window.__TAURI__.core.invoke;
  const $ = (id) => document.getElementById(id);
  const toggle = $("extensions_enabled");
  const list = $("extensions-list");
  const note = $("extensions-note");
  let busy = false;

  function el(tag, className, text) {
    const e = document.createElement(tag);
    if (className) e.className = className;
    if (text) e.textContent = text;
    return e;
  }

  function button(label, name, action) {
    const b = el("button", "secondary", label);
    b.type = "button";
    b.setAttribute("aria-label", label + ": " + name);
    b.onclick = action;
    return b;
  }

  function stateText(state) {
    if (state === "on") return t("Ativa");
    if (state === "restart") return t("Começa após reiniciar");
    if (state === "failed") return t("O navegador recusou esta extensão");
    return t("Desativada");
  }

  function draw(view) {
    $("extensions-link").hidden = !view.supported;
    $("extensions-body").hidden = !view.supported;
    toggle.checked = view.enabled;
    $("extension_add").disabled = !view.enabled;
    $("extensions_restart").hidden = !view.restart;
    list.hidden = !view.supported;
    if (!view.items.length) {
      const empty = el("div", "row"), text = el("span", "row-text");
      text.append(el("span", "row-title", t("Nenhuma extensão adicionada")),
        el("span", "row-subtitle", t("Adicione a pasta de uma extensão já extraída para usá-la nas contas.")));
      empty.append(window.ZephIcons.icon("extensao"), text);
      list.replaceChildren(empty);
      return;
    }
    list.replaceChildren(...view.items.map((x) => {
      const row = el("div", "row");
      row.append(window.ZephIcons.icon("extensao"));
      const text = el("span", "row-text");
      // The extension's own name: shown as it is, never translated.
      const title = el("span", "row-title", x.name);
      title.translate = false;
      const sub = el("span", "row-subtitle", x.version + " · " + stateText(x.state));
      text.append(title, sub);
      row.append(text);
      if (x.options) row.append(button(t("Opções"), x.name, () => run(() => invoke("open_extension_options", { slot: x.slot }))));
      row.append(button(t("Remover"), x.name, () => remove(x)));
      return row;
    }));
  }

  async function run(action) {
    if (busy) return;
    busy = true;
    note.textContent = "";
    delete note.dataset.tone;
    try {
      const said = await action();
      draw(await invoke("extensions_overview"));
      if (typeof said === "string") note.textContent = said;
    } catch (e) {
      note.dataset.tone = "error";
      note.textContent = String(e);
      try { draw(await invoke("extensions_overview")); } catch { /* the first error says it */ }
    } finally {
      busy = false;
    }
  }

  async function remove(x) {
    const sure = await Dlg.confirm(t("Ela para de funcionar em todas as contas depois que o Zeph reiniciar."),
      { title: t('Remover "{0}"?', [x.name]), okLabel: t("Remover"), danger: true });
    if (sure) await run(async () => { await invoke("remove_extension", { slot: x.slot }); });
    $("extension_add").focus();
  }

  toggle.addEventListener("change", async () => {
    const on = toggle.checked;
    if (on) {
      // Not on until the warning was accepted.
      toggle.checked = false;
      const warning = [
        t("Uma extensão pode ler todas as suas conversas, enviá-las a outros e agir no seu lugar. Adicione só extensões em que você confia."),
        t("Extensões que enviam mensagens em massa ou respondem sozinhas podem fazer o WhatsApp banir sua conta."),
      ].join("\n\n");
      if (!await Dlg.confirm(warning, { title: t("Ativar extensões?"), okLabel: t("Ativar"), danger: true })) return;
    }
    await run(async () => { await invoke("set_extensions_enabled", { enabled: on }); });
  });
  $("extension_add").onclick = () => run(async () => {
    const added = await invoke("add_extension");
    return added ? t("{0} adicionada. Reinicie o Zeph para usá-la.", [added[0] + " " + added[1]]) : null;
  });
  $("extensions_restart_btn").onclick = () => run(async () => { await invoke("restart_app"); });

  window.addEventListener("i18n", () => run(async () => {}));
  window.addEventListener("zeph:section", () => {
    if (window.ZephNav.current() === "sec-extensoes") run(async () => {});
  });
  run(async () => {});
})();
