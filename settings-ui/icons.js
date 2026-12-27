"use strict";
// Icons of the settings page: line drawings on a 24x24 grid, one path each, in
// the text colour. An element asks for one with data-icon="name".
(function (root) {
  const PATHS = {
    // Pages
    inicio: "M4 4h7v7H4z M14 4h6v5h-6z M14 12h6v8h-6z M4 14h7v6H4z",
    contas: "M9 11a4 4 0 1 0 0-8 4 4 0 0 0 0 8z M2 21c0-4 3-7 7-7s7 3 7 7 M16 4a4 4 0 0 1 0 7 M18 14c2.5 1 4 3.5 4 7",
    avisos: "M6 16V10a6 6 0 0 1 12 0v6l2 2H4z M10 21h4",
    visual: "M12 3a9 9 0 1 0 0 18c1.5 0 2.2-1 2.2-2 0-1.2-1.2-1.6-1.2-2.7 0-1 .8-1.8 2-1.8h2a4 4 0 0 0 4-4C21 6.2 17 3 12 3z M7.5 12h.01 M10 7.5h.01 M15 7.5h.01",
    privacidade: "M5 11h14v10H5z M8 11V7a4 4 0 0 1 8 0v4 M12 15v2",
    sistema: "M4 7h9 M17 7h3 M4 17h3 M11 17h9 M15 5v4 M9 15v4",
    // Sections
    atividade: "M3 12h4l3 7 4-14 3 7h4",
    rede: "M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18z M3 12h18 M12 3c2.7 2.7 4 5.7 4 9s-1.3 6.3-4 9c-2.7-2.7-4-5.7-4-9s1.3-6.3 4-9z",
    extensao: "M5 8h4.5V6.5a2.5 2.5 0 0 1 5 0V8H19v4.5h-1.5a2.5 2.5 0 0 0 0 5H19V21H5z",
    teclado: "M3 6h18v12H3z M7 10h.01 M10.3 10h.01 M13.7 10h.01 M17 10h.01 M8 14h8",
    info: "M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18z M12 11v5 M12 8h.01",
    problema: "M8 10a4 4 0 0 1 8 0v5a4 4 0 0 1-8 0z M12 11v8 M9 6.5 7.5 4 M15 6.5 16.5 4 M8 11 4 9 M16 11l4-2 M8 14H3 M16 14h5 M8.5 17 5 20 M15.5 17l3.5 3",
    atualizacoes: "M12 4v11 M7 10l5 5 5-5 M4 20h16",
    // Accounts and startup
    casa: "M4 11l8-7 8 7 M6 9.5V20h12V9.5 M10 20v-5h4v5",
    perfis: "M3 6h8v12H3z M13 6h8v12h-8z M7 10.5h.01 M17 10.5h.01 M5.5 15h3 M15.5 15h3",
    janela: "M4 5h16v14H4z M4 9h16",
    energia: "M12 3v8 M7 6.5a8 8 0 1 0 10 0",
    minimizar: "M4 5h16v14H4z M8 15h8",
    segundoplano: "M8 8h12v12H8z M4 16V4h12",
    elo: "M10 14a4 4 0 0 0 5.7 0l3.1-3.1a4 4 0 0 0-5.7-5.7L11.7 6.6 M14 10a4 4 0 0 0-5.7 0l-3.1 3.1a4 4 0 0 0 5.7 5.7l1.4-1.4",
    dormir: "M4 8h7l-7 9h7 M15 4h5l-5 6h5",
    // Alerts
    som: "M4 10v4h4l5 4V6l-5 4z M16 9.5a3.5 3.5 0 0 1 0 5 M18.5 7a7 7 0 0 1 0 10",
    mudo: "M4 10v4h4l5 4V6l-5 4z M17 10l4 4 M21 10l-4 4",
    conversa: "M4 5h16v11H9l-5 4z M8 9h8 M8 12h5",
    sinomudo: "M8.5 5.2A6 6 0 0 1 18 10v4 M6 9.5V16l-2 2h14 M10 21h4 M3 3l18 18",
    naoperturbe: "M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18z M8 12h8",
    // Look
    tema: "M20 14.5A8.5 8.5 0 1 1 9.5 4a7 7 0 0 0 10.5 10.5z",
    gota: "M12 3c3.5 4 6 7 6 10.5a6 6 0 0 1-12 0C6 10 8.5 7 12 3z",
    camadas: "M12 4l9 5-9 5-9-5z M3 14l9 5 9-5",
    ondas: "M3 8c4-3 7 3 11 0s5-1 7-2 M3 13c4-3 7 3 11 0s5-1 7-2 M3 18c4-3 7 3 11 0s5-1 7-2",
    texto: "M5 7V5h14v2 M12 5v14 M9 19h6",
    painel: "M4 5h16v14H4z M4 9.5h16 M10 9.5V19",
    zoom: "M10.5 4a6.5 6.5 0 1 0 0 13 6.5 6.5 0 0 0 0-13z M15.5 15.5 20 20 M10.5 8v5 M8 10.5h5",
    contador: "M20 12v7H4V5h8 M18 3.5a2.5 2.5 0 1 0 0 5 2.5 2.5 0 0 0 0-5z",
    ocultar: "M10 6.2c.6-.1 1.3-.2 2-.2 5 0 8.5 4 9.5 6-.5 1-1.5 2.4-3 3.6 M6.5 7.6C4.5 8.9 3 10.8 2.5 12c1 2 4.5 6 9.5 6 1.5 0 2.9-.4 4-.9 M3 3l18 18",
    movimento: "M3 9h11a3 3 0 1 0-3-3 M3 13h15a3 3 0 1 1-3 3 M3 17h7",
    chip: "M7 7h10v10H7z M10 3v4 M14 3v4 M10 17v4 M14 17v4 M3 10h4 M3 14h4 M17 10h4 M17 14h4",
    idioma: "M3 6h10 M8 4v2 M11 6c-1 4-4 7-8 8.5 M5.5 9c1.2 2.5 3.5 4.5 6 5.5 M12 20l4-9 4 9 M13.5 17h5",
    // Privacy
    chave: "M8 11a4 4 0 1 0 0 8 4 4 0 0 0 0-8z M11 12l8-8 M16 7l3 3",
    digital: "M7 19c1-2 1.5-4 1.5-7a3.5 3.5 0 0 1 7 0c0 3-.3 5.5-1 8 M12 12c0 3.5-.6 6-1.8 8.5 M4.5 15.5c.4-1.1.5-2.3.5-3.5a7 7 0 0 1 12-5 M18.8 10c.3 2.5.2 5-.3 7.5",
    traduzir: "M4 6h9 M8.5 4v2 M11 6c-1 4-3.5 6.5-6.5 8 M6 9.5c1.2 2 3 3.5 5 4.5 M12.5 20l4-9.5 4 9.5 M14 17h5",
    relogio: "M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18z M12 7v5l3 2",
    olho: "M2.5 12c1-2 4.5-6 9.5-6s8.5 4 9.5 6c-1 2-4.5 6-9.5 6s-8.5-4-9.5-6z M12 9.5a2.5 2.5 0 1 0 0 5 2.5 2.5 0 0 0 0-5z",
    resposta: "M4 5h16v11H11l-4 4v-4H4z M13.5 7.5l-3 6",
    // Files, updates and reports
    pasta: "M3 6h6l2 2.5h10V19H3z",
    zip: "M5 3h9l5 5v13H5z M14 3v5h5 M9 12h6 M9 16h6",
    backup: "M4 4h13l3 3v13H4z M8 4v5h7V4 M8 20v-6h8v6",
    servidor: "M4 5h16v6H4z M4 13h16v6H4z M7.5 8h.01 M7.5 16h.01",
    procurar: "M20 12a8 8 0 1 1-2.5-5.8 M20 3.5V8h-4.5",
    pacote: "M12 3l8 4.5v9L12 21l-8-4.5v-9z M4 7.5l8 4.5 8-4.5 M12 12v9",
    etiqueta: "M4 4h8l8 8-8 8-8-8z M8.5 8.5h.01",
    copiar: "M9 9h11v11H9z M5 15H4V4h11v1",
    externo: "M14 4h6v6 M20 4l-9 9 M18 14v6H4V6h6",
    lixeira: "M4 7h16 M9 7V4h6v3 M6 7l1 13h10l1-13",
  };

  function icon(name) {
    const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
    const path = document.createElementNS("http://www.w3.org/2000/svg", "path");
    svg.setAttribute("viewBox", "0 0 24 24");
    svg.setAttribute("aria-hidden", "true");
    svg.setAttribute("class", "icon");
    path.setAttribute("d", PATHS[name]);
    svg.appendChild(path);
    return svg;
  }

  if (typeof module !== "undefined") module.exports = { PATHS };
  else root.ZephIcons = { icon };
})(typeof window !== "undefined" ? window : globalThis);
