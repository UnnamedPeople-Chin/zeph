"use strict";
// The extensions button's menu: Zeph has no toolbar as Chrome has, so this is
// where an extension's own page opens (src-tauri/src/mode_menu.rs).
(() => {
  const { invoke } = window.__TAURI__.core;
  const { menu, items, item, line, close, show, failed } = Popup;
  const PUZZLE = ["M15.39 4.39a1 1 0 0 0 1.68-.474 2.5 2.5 0 1 1 3.014 3.015 1 1 0 0 0-.474 1.68l1.683 1.682a2.414 2.414 0 0 1 0 3.414L19.61 15.39a1 1 0 0 1-1.68-.474 2.5 2.5 0 1 0-3.014 3.015 1 1 0 0 1 .474 1.68l-1.683 1.682a2.414 2.414 0 0 1-3.414 0L8.61 19.61a1 1 0 0 0-1.68.474 2.5 2.5 0 1 1-3.014-3.015 1 1 0 0 0 .474-1.68l-1.683-1.682a2.414 2.414 0 0 1 0-3.414L4.39 8.61a1 1 0 0 1 1.68.474 2.5 2.5 0 1 0 3.014-3.015 1 1 0 0 1-.474-1.68l1.683-1.682a2.414 2.414 0 0 1 3.414 0z"];
  const GEAR = ["M20 7h-9", "M14 17H5", "M20 17a3 3 0 1 1-6 0a3 3 0 0 1 6 0", "M10 7a3 3 0 1 1-6 0a3 3 0 0 1 6 0"];

  function hint(x) {
    if (x.state === "restart") return t("Começa após reiniciar");
    if (x.state === "failed") return t("O navegador recusou esta extensão");
    if (x.state === "off") return t("Desativada");
    return x.options ? t("Abrir a página dela") : t("Sem página própria. Se tiver um botão, ele fica dentro do WhatsApp.");
  }

  function picture(x) {
    if (!x.icon) return PUZZLE;
    const img = document.createElement("img");
    img.src = x.icon;
    img.alt = "";
    return img;
  }

  function draw(view) {
    const list = document.createElement("div");
    list.id = "extensions";
    list.setAttribute("role", "presentation");
    menu.append(list);
    for (const x of view.items) {
      const b = item("menuitem", picture(x), x.name, hint(x), list);
      // The extension's own name: shown as it is, never translated.
      b.querySelector(".name").translate = false;
      if (!x.options) b.setAttribute("aria-disabled", "true");
      else b.onclick = () => invoke("open_extension_options", { slot: x.slot }).then(close, (e) => {
        b.querySelector(".hint").textContent = String(e);
      });
    }
    if (!view.items.length) {
      const empty = document.createElement("p");
      empty.textContent = t("Nenhuma extensão adicionada.");
      list.append(empty);
    }
    line();
    const b = item("menuitem", GEAR, t("Gerenciar extensões"));
    b.classList.add("action");
    b.onclick = () => invoke("open_app_panel", { section: "extensoes" }).catch(close);
  }

  invoke("extensions_overview")
    .then((view) => {
      draw(view);
      return show(items()[0]);
    })
    .catch(failed);
})();
