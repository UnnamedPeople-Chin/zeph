"use strict";
// Settings search. It reads the rows already on the page, in the language they are
// shown in, so a new setting is found without being registered anywhere.
(function () {
  const input = document.getElementById("settings_search");
  const list = document.getElementById("search-list");
  const status = document.getElementById("search-status");
  let found = [];

  // Lower case without accents: "notificacao" finds "Notificação".
  function fold(s) {
    return s.normalize("NFD").replace(/[\u0300-\u036f]/g, "").toLowerCase();
  }

  function hiddenInside(row, group) {
    for (let el = row; el && el !== group; el = el.parentElement) if (el.hidden) return true;
    return false;
  }

  // Where a setting lives, as the user gets there: "System › Network".
  function place(row, group) {
    const page = window.ZephNav.pageOf(group.id);
    const label = (nav, id) => {
      const link = document.querySelector(nav + ' a[href="#' + id + '"]');
      return link ? link.textContent.trim() : "";
    };
    let part = label(".sub-nav", group.id);
    if (!part) {
      // A page with one section: name the heading above the row.
      for (const h of group.querySelectorAll("h3")) {
        if (h.compareDocumentPosition(row) & Node.DOCUMENT_POSITION_FOLLOWING) part = h.textContent.trim();
      }
    }
    return [label(".settings-nav", page), part].filter(Boolean).join(" \u203a ");
  }

  // A row that belongs to the one above it (class "sub") shows that row's icon.
  function iconOf(row) {
    let el = row;
    while (el && !el.dataset.icon) el = el.previousElementSibling;
    return el ? el.dataset.icon : "sistema";
  }

  function settings() {
    const out = [];
    for (const group of document.querySelectorAll('.prefs>.group[id^="sec-"]')) {
      for (const row of group.querySelectorAll(".row")) {
        const title = row.querySelector(".row-title");
        // The diagnostics lists hold log lines, not settings.
        if (!title || hiddenInside(row, group) || row.closest("#route-status, #notification-history")) continue;
        const sub = row.querySelector(".row-subtitle");
        out.push({ row, group: group.id, title: title.textContent.trim(), page: place(row, group), icon: iconOf(row), sub: sub ? sub.textContent : "" });
      }
    }
    return out;
  }

  function open(item) {
    input.value = "";
    window.ZephNav.show(item.group);
    item.row.scrollIntoView({ block: "center" });
    const control = item.row.querySelector("input:checked, input:not([type=radio]), select, button");
    if (control) control.focus({ preventScroll: true });
    item.row.classList.add("found");
    setTimeout(() => item.row.classList.remove("found"), 1800);
  }

  function render() {
    const words = fold(input.value).split(/\s+/).filter(Boolean);
    list.replaceChildren();
    found = [];
    window.ZephNav.search(words.length > 0);
    if (!words.length) { status.textContent = ""; return; }
    found = settings().filter((s) => {
      const text = fold(s.title + " " + s.sub + " " + s.page);
      return words.every((w) => text.includes(w));
    });
    // Titles that start with the search come first, then titles that contain it.
    const rank = (s) => {
      const at = fold(s.title).indexOf(words.join(" "));
      return at === 0 ? 0 : at > 0 ? 1 : 2;
    };
    found.sort((a, b) => rank(a) - rank(b));
    status.textContent = found.length
      ? t("Resultados: {0}", [found.length])
      : t("Nenhuma configuração encontrada. Tente outra palavra.");
    for (const item of found) {
      const button = document.createElement("button");
      button.type = "button";
      button.className = "row result";
      const title = document.createElement("span");
      title.className = "row-title";
      title.textContent = item.title;
      const page = document.createElement("span");
      page.className = "row-subtitle";
      page.textContent = item.page;
      const text = document.createElement("span");
      text.className = "row-text";
      text.append(title, page);
      button.append(window.ZephIcons.icon(item.icon), text);
      button.onclick = () => open(item);
      list.appendChild(button);
    }
  }

  input.addEventListener("input", render);
  input.addEventListener("keydown", (e) => {
    if (e.key === "Enter" && found.length) { e.preventDefault(); open(found[0]); }
    // Escape first leaves the search; a second one goes back to the chats.
    if (e.key === "Escape" && input.value) { e.preventDefault(); input.value = ""; render(); }
  });
  document.addEventListener("keydown", (e) => {
    if ((e.ctrlKey || e.metaKey) && !e.shiftKey && !e.altKey && e.key.toLowerCase() === "f") {
      e.preventDefault();
      input.focus();
      input.select();
    }
  });
  window.addEventListener("zeph:section", () => {
    if (input.value) { input.value = ""; list.replaceChildren(); found = []; }
  });
  window.addEventListener("i18n", () => { if (input.value) render(); });
})();
