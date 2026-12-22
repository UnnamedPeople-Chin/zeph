"use strict";
// The modes of the account bar (shell.js) and of its menu (mode-menu.js).
window.ZephModes = {
  icons: {
    normal: ["M6 8a6 6 0 0 1 12 0c0 7 3 9 3 9H3s3-2 3-9", "M10.3 21a1.94 1.94 0 0 0 3.4 0"],
    focus: ["M12 3a6 6 0 0 0 9 9 9 9 0 1 1-9-9Z"],
    work: ["M16 20V4a2 2 0 0 0-2-2h-4a2 2 0 0 0-2 2v16", "M4 6h16a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2z"],
    personal: ["M3 10l9-7 9 7v10a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z", "M9 22V12h6v10"],
  },
  name(mode) {
    return { normal: t("Normal"), focus: t("Foco"), work: t("Trabalho"), personal: t("Pessoal") }[mode];
  },
  // What the mode does here: with this app lock and these accounts.
  hint(mode, { lock, hasWork }) {
    if (mode === "work" && !hasWork) return t("Nenhuma conta é de trabalho ainda, então nada avisaria.");
    return {
      normal: t("Usa as suas configurações."),
      focus: t("Sem notificações nem sons."),
      work: lock
        ? t("Só contas de trabalho avisam. Desfoca as conversas e bloqueia o Zeph ao ocultar.")
        : t("Só contas de trabalho avisam. Desfoca as conversas."),
      personal: t("Contas de trabalho ficam em silêncio. Conversas sem desfoque."),
    }[mode];
  },
  svg(paths) {
    const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
    svg.setAttribute("viewBox", "0 0 24 24");
    svg.setAttribute("aria-hidden", "true");
    for (const d of paths) {
      const p = document.createElementNS("http://www.w3.org/2000/svg", "path");
      p.setAttribute("d", d);
      svg.appendChild(p);
    }
    return svg;
  },
};
