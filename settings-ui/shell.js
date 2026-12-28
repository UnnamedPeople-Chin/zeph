"use strict";
const invoke = window.__TAURI__.core.invoke;
const select = document.getElementById("accounts");
const measure = document.getElementById("account-size");
const cards = document.getElementById("cards");
const topTabs = document.getElementById("top-tabs");
const railAccounts = document.getElementById("rail-accounts");
let busy = false;
let activeId = null;

function el(tag, cls, text) {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
}

function plusIcon() {
  const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  const path = document.createElementNS("http://www.w3.org/2000/svg", "path");
  svg.setAttribute("viewBox", "0 0 24 24");
  svg.setAttribute("aria-hidden", "true");
  path.setAttribute("d", "M12 5v14 M5 12h14");
  svg.appendChild(path);
  return svg;
}

function buildAvatar(a, cls) {
  const box = el("span", cls);
  box.setAttribute("aria-hidden", "true");
  if (a.photo) {
    box.classList.add("has-photo");
    const img = el("img");
    img.src = a.photo;
    img.alt = "";
    box.appendChild(img);
  } else {
    box.dataset.tint = String(a.color ?? 0);
    box.textContent = Profiles.initial(a.name);
  }
  return box;
}

function accountAriaLabel(a, badgeText) {
  return a.name + (badgeText ? " · " + (a.unread === 1 ? t("1 conversa não lida") : a.unread + " " + t("conversas não lidas")) : "");
}

function fitSelectedName() {
  const text = select.selectedOptions[0]?.textContent || "Contas";
  measure.textContent = text;
  select.title = text;
}

function openAccount(id) {
  activeId = id;
  invoke("open_account", { id }).catch(() => refresh());
}

function drawCards(list, current) {
  cards.replaceChildren();
  for (const a of list) {
    const li = el("li");
    const b = el("button", "card");
    b.type = "button";
    b.dataset.id = a.id;
    if (a.id === current) b.setAttribute("aria-current", "true");
    const avatar = buildAvatar(a, "avatar");
    b.append(avatar, el("span", "card-name", a.name));
    if (a.is_default) b.appendChild(el("span", "card-sub", "Conta inicial"));
    const count = Profiles.badgeText(a.unread);
    if (count) {
      const badge = el("span", "count", count);
      badge.setAttribute("aria-hidden", "true");
      b.appendChild(badge);
    }
    b.setAttribute("aria-label", accountAriaLabel(a, count));
    b.onclick = () => openAccount(a.id);
    li.appendChild(b);
    cards.appendChild(li);
  }
  const li = el("li");
  const add = el("button", "card add");
  add.type = "button";
  const avatar = el("span", "avatar");
  avatar.appendChild(plusIcon());
  add.append(avatar, el("span", "card-name", "Adicionar conta"));
  add.onclick = () => invoke("open_app_panel", { section: "contas" });
  li.appendChild(add);
  cards.appendChild(li);
}

function syncRoving(container, selector) {
  const items = Array.from(container.querySelectorAll(selector)).filter((b) => !b.hidden);
  if (!items.length) return;
  const active =
    items.find((b) => b.getAttribute("aria-current") === "page" || b === document.activeElement) || items[0];
  for (const item of items) item.tabIndex = item === active ? 0 : -1;
}

function wireRoving(container, selector, vertical) {
  container.addEventListener("focusin", (e) => {
    const items = Array.from(container.querySelectorAll(selector)).filter((b) => !b.hidden);
    if (items.includes(e.target)) {
      for (const b of items) b.tabIndex = b === e.target ? 0 : -1;
    }
  });
  container.addEventListener("keydown", (e) => {
    const items = Array.from(container.querySelectorAll(selector)).filter((b) => !b.hidden);
    if (!items.length) return;
    const at = items.indexOf(document.activeElement);
    if (at < 0) return;
    const rtl = !vertical && getComputedStyle(container).direction === "rtl";
    const step = vertical
      ? e.key === "ArrowDown" ? 1 : e.key === "ArrowUp" ? -1 : 0
      : e.key === "ArrowRight" ? (rtl ? -1 : 1) : e.key === "ArrowLeft" ? (rtl ? 1 : -1) : 0;
    let next = -1;
    if (step) next = (at + step + items.length) % items.length;
    else if (e.key === "Home") next = 0;
    else if (e.key === "End") next = items.length - 1;
    if (next < 0) return;
    e.preventDefault();
    for (const b of items) b.tabIndex = b === items[next] ? 0 : -1;
    items[next].focus();
  });
}

// The line under the open account (beside it in the rail) travels from where the
// previous one was seen, also when that one was still on its way. The tabs are
// rebuilt on every refresh, so a CSS transition would never run.
function slideInk(ink, from) {
  if (!ink || !from || !from.width || !ink.animate) return;
  const root = getComputedStyle(document.documentElement);
  const duration = parseFloat(root.getPropertyValue("--motion-move"));
  const to = ink.getBoundingClientRect();
  const dx = from.left - to.left;
  const dy = from.top - to.top;
  if (!duration || !to.width || (Math.abs(dx) < 1 && Math.abs(dy) < 1)) return;
  ink.animate(
    [{ transform: `translate(${dx}px, ${dy}px) scaleX(${from.width / to.width})` }, { transform: "none" }],
    { duration, easing: root.getPropertyValue("--motion-ease").trim() || "ease-out" }
  );
}

// Also runs when the strip gets narrower: a smaller window, or the lock button
// appearing beside it.
function showActiveTab() {
  const tab = topTabs.querySelector('.tab-btn[aria-current="page"]');
  if (tab && typeof tab.scrollIntoView === "function") {
    tab.scrollIntoView({ block: "nearest", inline: "nearest" });
  }
}
if (typeof ResizeObserver === "function") new ResizeObserver(showActiveTab).observe(topTabs);

function focusedAccountId(container) {
  const active = document.activeElement;
  if (!active || !container.contains(active)) return null;
  const hit = active.closest("[data-id]");
  return hit ? hit.dataset.id : null;
}

function restoreFocusedAccount(container, selector, id) {
  if (!id) return;
  const items = Array.from(container.querySelectorAll(selector)).filter((b) => !b.hidden);
  const target = items.find((b) => b.dataset.id === id);
  if (!target) return;
  for (const b of items) b.tabIndex = b === target ? 0 : -1;
  target.focus({ preventScroll: true });
}

function drawTopTabs(list, current) {
  const focusedId = focusedAccountId(topTabs);
  const from = topTabs.querySelector(".tab-ink")?.getBoundingClientRect();
  topTabs.replaceChildren();
  let activeBtn = null;
  for (const a of list) {
    const b = el("button", "tab-btn");
    b.type = "button";
    b.dataset.id = a.id;
    const count = Profiles.badgeText(a.unread);
    const label = accountAriaLabel(a, count);
    b.setAttribute("aria-label", label);
    b.title = label;
    if (a.id === current) {
      b.setAttribute("aria-current", "page");
      activeBtn = b;
    }
    b.append(buildAvatar(a, "tab-avatar"), el("span", "tab-name", a.name));
    if (count) {
      const badge = el("span", "tab-badge", count);
      badge.setAttribute("aria-hidden", "true");
      b.appendChild(badge);
    }
    if (b === activeBtn) b.appendChild(el("span", "tab-ink"));
    b.onclick = () => openAccount(a.id);
    topTabs.appendChild(b);
  }
  syncRoving(topTabs, ".tab-btn");
  restoreFocusedAccount(topTabs, ".tab-btn", focusedId);
  showActiveTab();
  slideInk(topTabs.querySelector(".tab-ink"), from);
}

function drawRail(list, current) {
  const focusedId = focusedAccountId(railAccounts);
  const from = railAccounts.querySelector(".rail-ink")?.getBoundingClientRect();
  railAccounts.replaceChildren();
  for (const a of list) {
    const b = el("button", "rail-item");
    b.type = "button";
    b.dataset.id = a.id;
    const count = Profiles.badgeText(a.unread);
    const label = accountAriaLabel(a, count);
    b.setAttribute("aria-label", label);
    b.title = label;
    if (a.id === current) b.setAttribute("aria-current", "page");
    b.appendChild(buildAvatar(a, "rail-avatar"));
    if (a.id === current) b.appendChild(el("span", "rail-ink"));
    if (count) {
      const badge = el("span", "rail-badge", count);
      badge.setAttribute("aria-hidden", "true");
      b.appendChild(badge);
    }
    b.onclick = () => openAccount(a.id);
    railAccounts.appendChild(b);
  }
  syncRoving(railAccounts, ".rail-item");
  restoreFocusedAccount(railAccounts, ".rail-item", focusedId);
  slideInk(railAccounts.querySelector(".rail-ink"), from);
}

// Drag an account to another place, in the tabs or the rail. With the keyboard, or
// on a touch screen: "Move up" and "Move down" in Settings → Accounts.
let dragging = false;
let missed = false;
function wireDrag(container, selector, vertical) {
  let drag = null;
  // Where the pointer is within the strip, scrolled or not, like offsetLeft.
  const place = (e) => {
    const r = container.getBoundingClientRect();
    return vertical ? e.clientY - r.top + container.scrollTop : e.clientX - r.left + container.scrollLeft;
  };
  const start = (b) => (vertical ? b.offsetTop - container.offsetTop : b.offsetLeft - container.offsetLeft);
  const size = (b) => (vertical ? b.offsetHeight : b.offsetWidth);
  const middle = (b) => start(b) + size(b) / 2;
  const items = () => Array.from(container.querySelectorAll(selector));

  function end(keep) {
    if (!drag) return;
    const { item, moved, before } = drag;
    drag = null;
    if (!moved) return;
    dragging = false;
    delete item.dataset.drag;
    item.style.translate = "";
    // Letting go over a tab must not open an account.
    const swallow = (e) => { e.stopPropagation(); e.preventDefault(); };
    window.addEventListener("click", swallow, { capture: true, once: true });
    setTimeout(() => window.removeEventListener("click", swallow, { capture: true }));
    const ids = items().map((b) => b.dataset.id);
    const redraw = !keep || missed;
    missed = false;
    if (keep && ids.join() !== before.join()) invoke("reorder_accounts", { ids }).catch(() => {}).then(() => refresh());
    else if (redraw) refresh();
  }
  container.addEventListener("pointerdown", (e) => {
    const item = e.target.closest(selector);
    if (!item || e.button || e.pointerType === "touch" || items().length < 2) return;
    drag = { item, from: place(e), grab: place(e) - start(item), before: items().map((b) => b.dataset.id) };
  });
  window.addEventListener("pointermove", (e) => {
    if (!drag) return;
    const { item } = drag;
    const at = place(e);
    if (!drag.moved) {
      if (Math.abs(at - drag.from) < 6) return;
      drag.moved = dragging = true;
      item.dataset.drag = "";
      try { container.setPointerCapture(e.pointerId); } catch {}
    }
    const flip = !vertical && getComputedStyle(container).direction === "rtl" ? -1 : 1;
    const centre = at - drag.grab + size(item) / 2;
    const next = items().find((b) => b !== item && middle(b) * flip > centre * flip) || null;
    if (next !== item.nextElementSibling) {
      container.insertBefore(item, next);
      item.scrollIntoView({ block: "nearest", inline: "nearest" });
    }
    // It follows the pointer, but not out of the strip (in LTR or RTL).
    const all = items();
    const starts = all.map(start);
    const lo = Math.min(0, ...starts);
    const hi = Math.max((vertical ? container.scrollHeight : container.scrollWidth) - size(item), ...starts);
    const clamped = Math.max(lo, Math.min(hi, at - drag.grab));
    const by = clamped - start(item);
    item.style.translate = vertical ? `0 ${by}px` : `${by}px 0`;
  });
  window.addEventListener("pointerup", () => end(true));
  window.addEventListener("pointercancel", () => end(false));
  window.addEventListener("blur", () => end(false));
  window.addEventListener("keydown", (e) => {
    if (e.key === "Escape" && drag?.moved) { e.preventDefault(); end(false); }
  });
}

// Mode button (Normal, Focus, Work, Personal): the icon tells which one is on.
function syncMode(appMode) {
  const mode = ZephModes.icons[appMode] ? appMode : "normal";
  const name = ZephModes.name(mode);
  const label = t("Modo: {0}", [name]);
  for (const id of ["mode", "top-mode", "rail-mode"]) {
    const b = document.getElementById(id);
    b.setAttribute("aria-label", label);
    b.title = label;
    b.toggleAttribute("data-active", mode !== "normal");
    b.querySelector("svg").replaceChildren(...ZephModes.svg(ZephModes.icons[mode]).childNodes);
    const span = b.querySelector(".mode-name");
    if (span) {
      span.textContent = name;
      span.hidden = mode === "normal";
    }
  }
}

function syncQuickActions(lockEnabled, extensions) {
  const showLock = !!lockEnabled;
  document.getElementById("top-extensions").hidden = !extensions;
  document.getElementById("rail-extensions").hidden = !extensions;
  document.getElementById("top-lock").hidden = !showLock;
  document.getElementById("rail-lock").hidden = !showLock;
  syncRoving(document.querySelector(".top-actions"), "button");
  syncRoving(document.querySelector(".rail-actions"), "button");
}

window.refresh = async (currentId) => {
  if (currentId !== undefined) activeId = currentId;
  // The strips are rebuilt below, which would drop the account being dragged.
  if (dragging) missed = true;
  if (busy || dragging) return;
  busy = true;
  try {
    const [rawList, state] = await Promise.all([
      invoke("list_accounts"),
      invoke("shell_state").catch(() => null),
    ]);
    if (state) {
      if (state.mode) document.documentElement.dataset.mode = state.mode;
      if (currentId === undefined && state.active_id !== undefined) activeId = state.active_id;
    }
    if (dragging) return void (missed = true);
    const list = Profiles.sorted(rawList);
    const previous = select.value;
    select.replaceChildren();
    for (const a of list) {
      const option = document.createElement("option");
      option.value = a.id;
      option.textContent = a.name + (a.unread ? " · " + a.unread : "");
      select.appendChild(option);
    }
    const chosen = activeId || previous || list.find((a) => a.is_default)?.id;
    if (list.some((a) => a.id === chosen)) select.value = chosen;
    fitSelectedName();
    drawCards(list, activeId);
    drawTopTabs(list, activeId);
    drawRail(list, activeId);
    syncMode(state ? state.app_mode : "normal");
    syncQuickActions(state ? state.lock_enabled : false, state ? state.extensions : false);
  } catch {
  } finally {
    busy = false;
  }
};

document.getElementById("settings").onclick = () => invoke("open_app_panel");
document.getElementById("top-settings").onclick = () => invoke("open_app_panel");
document.getElementById("rail-settings").onclick = () => invoke("open_app_panel");
document.getElementById("top-add").onclick = () => invoke("open_app_panel", { section: "contas" });
document.getElementById("rail-add").onclick = () => invoke("open_app_panel", { section: "contas" });
for (const id of ["mode", "top-mode", "rail-mode", "top-extensions", "rail-extensions"]) {
  document.getElementById(id).onclick = async (e) => {
    const b = e.currentTarget, { x, y, width, height } = b.getBoundingClientRect();
    const anchor = { x, y, width, height, beside: id.startsWith("rail-"), keyboard: e.detail === 0, extensions: id.endsWith("extensions") };
    // True: Zeph's own menu is open (Windows). mode_menu.rs says when it closes.
    if (await invoke("open_mode_menu", { anchor }).catch(() => false)) b.setAttribute("aria-expanded", "true");
  };
}
window.modeMenuClosed = () => {
  for (const b of document.querySelectorAll(".mode-btn")) b.removeAttribute("aria-expanded");
};
document.getElementById("top-blur").onclick = () => invoke("toggle_privacy_blur");
document.getElementById("rail-blur").onclick = () => invoke("toggle_privacy_blur");
document.getElementById("top-lock").onclick = () => invoke("lock_app");
document.getElementById("rail-lock").onclick = () => invoke("lock_app");

// The logo opens the same account menu as the switcher next to it (issue #128).
document.getElementById("logo").onclick = () => {
  select.focus();
  try {
    select.showPicker();
  } catch {}
};
document.addEventListener("keydown", (e) => {
  if ((e.ctrlKey || e.metaKey) && !e.altKey && e.key === ",") {
    e.preventDefault();
    invoke("open_app_panel");
  }
  // Ctrl+1..9 here too, as in the WhatsApp page (bridge.js), so the shortcut
  // works whichever part of the window has the focus.
  const n = /^(?:Digit|Numpad)([1-9])$/.exec(e.code || "");
  if (n && (e.ctrlKey || e.metaKey) && !e.altKey && !e.shiftKey && select.options.length > 1) {
    const option = select.options[Number(n[1]) - 1];
    if (!option) return;
    e.preventDefault();
    select.value = option.value;
    select.onchange();
  }
});
select.onchange = () => {
  fitSelectedName();
  openAccount(select.value);
};
wireRoving(topTabs, ".tab-btn", false);
wireRoving(railAccounts, ".rail-item", true);
wireDrag(topTabs, ".tab-btn", false);
wireDrag(railAccounts, ".rail-item", true);
wireRoving(document.querySelector(".top-actions"), "button", false);
wireRoving(document.querySelector(".rail-actions"), "button", true);
window.addEventListener("i18n", () => refresh());
refresh();
