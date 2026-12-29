const invoke = window.__TAURI__.core.invoke;
const LANGS = ["pt-BR", "en", "es", "ar", "id"];
const BOOLS = ["close_to_tray", "start_minimized", "autostart", "notifications", "notification_sound", "suppress_web_notification_sounds", "hotkey_enabled", "blur_hotkey_enabled", "menu_bar_icon", "menubar_only", "hide_dock_icon", "notify_when_focused", "notify_active_chat", "notify_when_locked", "respect_muted", "quiet_hours", "single_window", "extract_batch_zips", "auto_update_check", "auto_update_install", "hide_app_banner", "show_unread_counts", "show_profile_picker"];
const NAV_STYLES = ["minimal", "top", "rail"];

function setNavStyleUI(style) {
  const value = NAV_STYLES.includes(style) ? style : "minimal";
  for (const key of NAV_STYLES) {
    const input = document.getElementById("nav_style_" + key);
    if (!input) continue;
    input.checked = key === value;
    const card = input.closest ? input.closest(".nav-style-card") : null;
    if (card && card.classList && typeof card.classList.toggle === "function") {
      card.classList.toggle("is-selected", key === value);
    }
  }
}

function getNavStyleUI() {
  for (const key of NAV_STYLES) {
    const input = document.getElementById("nav_style_" + key);
    if (input && input.checked) return key;
  }
  return "minimal";
}

// Accent of the settings page. Unknown values fall back to the first one, as in
// settings.rs.
const ACCENTS = ["breeze", "ember", "iris", "moss"];

function setAccentUI(accent) {
  const value = ACCENTS.includes(accent) ? accent : ACCENTS[0];
  for (const key of ACCENTS) document.getElementById("accent_" + key).checked = key === value;
  document.documentElement.dataset.accent = value;
}

const BACKDROPS = ["zeph", "abyss", "graphite", "pixel", "glass"];

function setBackdropUI(backdrop) {
  const value = BACKDROPS.includes(backdrop) ? backdrop : BACKDROPS[0];
  for (const key of BACKDROPS) document.getElementById("backdrop_" + key).checked = key === value;
  document.documentElement.dataset.backdrop = value;
  document.getElementById("glass_row").hidden = value !== "glass";
}

function setGlassUI(strength) {
  const input = document.getElementById("glass");
  const out = document.getElementById("glass_value");
  input.value = strength;
  input.setAttribute("aria-valuetext", strength + "%");
  if (out) out.textContent = strength + "%";
  document.documentElement.style.setProperty("--glass", strength / 100);
}

function getBackdropUI() {
  return BACKDROPS.find((key) => document.getElementById("backdrop_" + key).checked) || BACKDROPS[0];
}

const MOTIONS = ["system", "full", "reduced", "off"];

function setMotionUI(motion) {
  const value = MOTIONS.includes(motion) ? motion : MOTIONS[0];
  document.getElementById("motion").value = value;
  document.documentElement.dataset.motion = value;
}

function getAccentUI() {
  return ACCENTS.find((key) => document.getElementById("accent_" + key).checked) || ACCENTS[0];
}

// Controls that a change does not save through set_settings: they have their own
// command, or (proxy) wait for Apply so a half-typed address is never stored.
const OWN_SAVE = new Set(["extensions_enabled", "new_account_name", "reply_title", "reply_text", "activity-recording", "startup_account", "lock_pw1", "lock_pw2", "biometric_enabled", "ai_enabled", "ai_service", "ai_url", "ai_model", "ai_key", "ai_language", "lock_on_launch", "lock_on_hide", "auto_unlock", "idle_min", "proxy_mode", "proxy_host", "proxy_port", "logo_accent", "logo_original", "logo_custom"]);
const ZOOM_DEFAULT = 1;
const SINGLE_WINDOW_SUBTITLE = "Uma janela com um seletor de contas; as contas ocultas continuam conectadas. Requer reiniciar o Zeph.";

// The menu-bar rows are macOS-only. get_settings reports the OS this build targets
// in `platform`; the rows start hidden and appear here once it is known.
function setMacRows(visible) {
  document.querySelectorAll(".mac-only").forEach((el) => (el.hidden = !visible));
}

// The "Show menu bar icon" subtitle as authored in the markup; kept so it can
// be restored when menu-bar-only is turned back off.
const MENU_ICON_SUBTITLE = "Quando desativado, clique no ícone do Dock para abrir o Zeph";

// In menu-bar-only mode the tray icon is the app's only entry point and the
// backend keeps it visible, so the switch is locked on.
let menuBarIconChecked = true;

function syncMenuBarIconRow() {
  const only = document.getElementById("menubar_only").checked || document.getElementById("hide_dock_icon").checked;
  const icon = document.getElementById("menu_bar_icon");
  icon.disabled = only;
  icon.checked = only ? true : menuBarIconChecked;
  document.getElementById("menu_bar_icon_subtitle").textContent = only
    ? "O ícone da bandeja é o único ponto de entrada no modo somente barra de menus, por isso permanece visível"
    : MENU_ICON_SUBTITLE;
}

// settings.json holds a zoom factor, not a preset name, and the zoom shortcuts
// (Ctrl +/-/wheel) land on levels the four presets do not offer. Show an exact
// match when there is one; otherwise add a temporary "NN%" option so the control
// reflects the real value instead of pretending it is the nearest preset.
function selectNearestZoom(value) {
  const sel = document.getElementById("zoom");
  for (const o of [...sel.options]) if (o.dataset.custom) o.remove();
  const exact = [...sel.options].find((o) => Math.abs(parseFloat(o.value) - value) < 0.005);
  if (exact) {
    sel.value = exact.value;
    return;
  }
  const opt = document.createElement("option");
  opt.dataset.custom = "1";
  opt.value = String(value);
  opt.textContent = Math.round(value * 100) + "%";
  const after = [...sel.options].find((o) => parseFloat(o.value) > value);
  sel.insertBefore(opt, after || null);
  sel.value = opt.value;
}

// The chosen download folder (null = the system Downloads folder). Kept here
// because save() rebuilds the whole settings object from the page.
let downloadDir = null;

function showDownloadDir() {
  const sub = document.getElementById("download_dir_subtitle");
  sub.textContent = downloadDir || "Pasta Downloads do sistema";
  sub.title = downloadDir || "";
  document.getElementById("reset_download_dir").disabled = !downloadDir;
}

// The chosen notification sound file (null = Windows' own sound). Windows only.
let notificationSoundFile = null;

function showNotificationSound() {
  const sub = document.getElementById("notification_sound_file_subtitle");
  // The file's name: the whole path is in the tooltip.
  sub.textContent = notificationSoundFile ? notificationSoundFile.split(/[\\/]/).pop() : "Som padrão do Windows";
  sub.title = notificationSoundFile || "";
  document.getElementById("reset_notification_sound").disabled = !notificationSoundFile;
}

async function chooseNotificationSound() {
  try {
    const file = await invoke("pick_notification_sound");
    if (!file) return;
    const previous = notificationSoundFile;
    notificationSoundFile = file;
    showNotificationSound();
    if (!(await save())) {
      notificationSoundFile = previous;
      showNotificationSound();
    }
  } catch (e) { flash(String(e), 6000, "error"); }
}

async function resetNotificationSound() {
  notificationSoundFile = null;
  showNotificationSound();
  await save();
}

function setWordmarkUI(value) {
  const known = ["zeph", "custom"].includes(value) ? value : "whatsapp";
  document.getElementById("wordmark").value = known;
  document.getElementById("wordmark_text_row").hidden = known !== "custom";
}

// Logo: Zeph's own in one of two colours, or the user's PNG. Only
// choose_app_icon / reset_app_icon switch the PNG on and off.
let logo = "accent";
let customLogo = false;

function showLogo() {
  const value = customLogo ? "custom" : logo;
  for (const key of ["accent", "original", "custom"]) document.getElementById("logo_" + key).checked = key === value;
  document.getElementById("custom_logo_row").hidden = !customLogo;
}

function flash(message, ms = 4000, tone = "") {
  const note = document.getElementById("note");
  if (tone) note.dataset.tone = tone;
  else delete note.dataset.tone;
  note.setAttribute("role", tone === "error" ? "alert" : "status");
  note.textContent = message;
  const shown = note.textContent;
  setTimeout(() => {
    if (note.textContent === shown) {
      note.textContent = "";
      delete note.dataset.tone;
      note.setAttribute("role", "status");
    }
  }, ms);
}

async function chooseDownloadDir() {
  try {
    const dir = await invoke("pick_download_dir");
    if (!dir) return;
    const previous = downloadDir;
    downloadDir = dir;
    showDownloadDir();
    // save() shows a refusal in the note; then go back to what is stored.
    if (!(await save())) {
      downloadDir = previous;
      showDownloadDir();
    }
  } catch (e) { flash(String(e), 6000, "error"); }
}

async function resetDownloadDir() {
  downloadDir = null;
  showDownloadDir();
  await save();
}

async function chooseIcon() {
  try {
    if (await invoke("choose_app_icon")) { customLogo = true; flash("Alterações salvas ✓", 1500); }
  } catch (e) { flash(String(e), 6000, "error"); }
  showLogo(); // a cancelled or refused file leaves the previous logo selected
}

async function pickLogo(value) {
  try {
    if (customLogo) { await invoke("reset_app_icon"); customLogo = false; }
    logo = value;
  } catch (e) { showLogo(); flash(String(e), 6000, "error"); return; }
  showLogo();
  await save();
}

function syncQuietRow() {
  document.getElementById("quiet_times_row").hidden = !document.getElementById("quiet_hours").checked;
}

async function exportBackup() {
  try {
    if (await invoke("export_backup")) flash("Backup salvo ✓", 2500);
  } catch (e) { flash(String(e), 6000, "error"); }
}

async function sleepInactiveNow() {
  const btn = document.getElementById("sleep_now");
  if (btn) btn.disabled = true;
  try {
    const n = await invoke("sleep_inactive_accounts");
    if (n === 0) flash("Nenhuma conta em segundo plano ativa", 2500);
    else if (n === 1) flash("1 conta suspensa ✓", 2500);
    else flash(t("{0} contas suspensas ✓", [String(n)]), 2500);
  } catch (e) {
    flash(String(e), 6000, "error");
  } finally {
    if (btn) btn.disabled = false;
  }
}

async function importBackup() {
  try {
    const added = await invoke("import_backup");
    if (added === null || added === undefined) return;
    await load();
    if (added > 0 && await Dlg.confirm(t("Backup restaurado. {0} conta(s) nova(s) abrem após reiniciar e pedem o QR code.", [added]), { title: "Reiniciar agora?", okLabel: "Reiniciar" })) {
      await invoke("restart_app");
    } else {
      flash("Backup restaurado ✓", 2500);
    }
  } catch (e) { flash(String(e), 6000, "error"); }
}

// Which app Windows opens WhatsApp links in. Only Windows can change it.
async function loadLinkApp() {
  const app = await invoke("whatsapp_link_app").catch(() => null);
  document.getElementById("link_app_row").hidden = !app;
  if (!app) return;
  document.getElementById("link_app_subtitle").textContent = app.zeph
    ? t("Links de sites e e-mails abrem no Zeph.")
    : app.name
      ? t("Links de sites e e-mails abrem em {0}. Escolha o Zeph para abri-los aqui.", [app.name])
      : t("Escolha o Zeph para abrir aqui os links de sites e e-mails.");
}

// `keepProxy` leaves proxy fields that are still being edited alone.
async function load({ keepProxy = false } = {}) {
  const s = await invoke("get_settings");
  renderReplies(s.quick_replies || []);
  loadLinkApp();
  setMacRows(s.platform === "macos");
  // Title bar (Linux): auto hides it on tiling window managers like Hyprland.
  document.getElementById("theme").value = ["light", "dark"].includes(s.theme) ? s.theme : "system";
  document.getElementById("title_bar_row").hidden = s.platform !== "linux";
  document.getElementById("title_bar").value = ["show", "hide"].includes(s.title_bar) ? s.title_bar : "auto";
  document.getElementById("title_bar_subtitle").textContent = s.tiling_wm
    ? t("Detectado: {0}. No modo automático a barra fica oculta.", [s.tiling_wm])
    : "Gerenciadores de janelas lado a lado, como o Hyprland, não usam barra de título.";
  // Rendering (Linux, issue #87): software rendering for GPUs too old for
  // WebKit's GPU compositor. Read at startup, so changes apply after a restart.
  document.getElementById("rendering_row").hidden = s.platform !== "linux";
  document.getElementById("rendering").value = s.rendering === "software" ? "software" : "auto";
  document.getElementById("rendering_subtitle").textContent = s.legacy_gpu
    ? t("Placa de vídeo antiga detectada: o modo automático já renderiza sem GPU.")
    : "Use o modo compatível se a janela ficar em branco em placas de vídeo antigas. Vale ao reiniciar o Zeph.";
  if (/Win/.test(navigator.platform || navigator.userAgent)) {
    const startupRow = document.getElementById("start_minimized").closest("label");
    startupRow.querySelector(".row-title").textContent = "Iniciar minimizado com o Windows";
    startupRow.querySelector(".row-subtitle").textContent = "Vale apenas ao entrar no Windows. Ao abrir pelo atalho, a janela sempre aparece.";
  }
  for (const f of BOOLS) {
    const el = document.getElementById(f);
    if (el) el.checked = !!s[f];
  }
  const navStyle = NAV_STYLES.includes(s.nav_style) ? s.nav_style : (s.page_overlays === false ? "top" : "minimal");
  setNavStyleUI(navStyle);
  setAccentUI(s.accent);
  setBackdropUI(s.backdrop);
  setGlassUI(s.glass);
  setMotionUI(s.motion);
  document.getElementById("page_colors").value = s.page_colors === "whatsapp" ? "whatsapp" : "zeph";
  setWordmarkUI(s.wordmark);
  document.getElementById("wordmark_text").value = s.wordmark_text || "";
  const sleep = document.getElementById("sleep_idle_hours");
  sleep.value = String(s.sleep_idle_hours || 0);
  if (sleep.value === "") sleep.value = "0";
  const sleepNow = document.getElementById("sleep_now");
  if (sleepNow) sleepNow.hidden = !s.single_window_active;
  document.getElementById("quiet_start").value = s.quiet_start || "22:00";
  document.getElementById("quiet_end").value = s.quiet_end || "08:00";
  syncQuietRow();
  // Menu-bar-only needs WKWebView's inactive-scheduling policy (macOS 14+).
  // Below that the backend ignores the setting, so don't offer the switch.
  const menubarOnly = document.getElementById("menubar_only");
  menubarOnly.disabled = !s.menubar_supported;
  if (s.platform === "macos" && !s.menubar_supported) {
    menubarOnly.checked = false;
    document.getElementById("menubar_only_subtitle").textContent =
      "Requer macOS 14 (Sonoma) ou superior — este Mac não consegue manter um painel oculto conectado";
  }
  // Below macOS 14 accounts cannot be kept apart, so adding one would only fail.
  const oneAccount = s.platform === "macos" && !s.single_window_supported;
  document.getElementById("macos-note").hidden = !oneAccount;
  document.getElementById("add_account_row").hidden = oneAccount;
  // Single-window mode (Linux/macOS): applies after a restart; menu-bar-only wins.
  const swRow = document.getElementById("single_window_row");
  swRow.hidden = !s.single_window_supported;
  const swNote = document.getElementById("single_window_subtitle");
  if (s.single_window_supported && !!s.single_window !== !!s.single_window_active) {
    swNote.textContent = s.single_window && s.menubar_only
      ? "Reinicie o Zeph para aplicar. O modo somente barra de menus tem prioridade sobre esta opção."
      : "Reinicie o Zeph para aplicar a mudança.";
  } else {
    swNote.textContent = SINGLE_WINDOW_SUBTITLE;
  }
  document.getElementById("hotkey").value = window.HotkeyFmt.toDisplay(s.hotkey || "CmdOrCtrl+Shift+W");
  document.getElementById("blur_hotkey").value = window.HotkeyFmt.toDisplay(s.blur_hotkey || "CmdOrCtrl+Shift+B");
  selectNearestZoom(Number.isFinite(s.zoom) ? s.zoom : ZOOM_DEFAULT);
  const lang = LANGS.includes(s.language) ? s.language : "en";
  document.getElementById("language").value = lang;
  if (I18n.lang() !== lang) I18n.setLang(lang);
  menuBarIconChecked = document.getElementById("menu_bar_icon").checked;
  syncMenuBarIconRow();
  downloadDir = s.download_dir || null;
  showDownloadDir();
  document.getElementById("notification_sound_file_row").hidden = s.platform !== "windows";
  notificationSoundFile = s.notification_sound_file || null;
  showNotificationSound();
  logo = s.logo === "original" ? "original" : "accent";
  customLogo = !!s.custom_icon;
  showLogo();
  if (!keepProxy) loadProxy(s);
}

// --- Proxy (issue #52) ---
let proxyInUse = "";
let proxySupported = true;
let proxySaved = { proxy_mode: "off", proxy_host: "", proxy_port: 0 };

function proxyUrl(mode, host, port) {
  if (mode === "off") return "";
  const h = host.includes(":") && !host.startsWith("[") ? "[" + host + "]" : host;
  return mode + "://" + h.toLowerCase() + ":" + port;
}

function syncProxyRows() {
  const off = document.getElementById("proxy_mode").value === "off";
  document.querySelectorAll(".proxy-field").forEach((el) => (el.hidden = off));
  document.getElementById("proxy_actions").hidden = !proxyDirty();
}

// Do the proxy fields differ from what is saved? With the proxy off, the hidden
// server and port do not count.
function proxyDirty() {
  if (!proxySupported) return false;
  const mode = document.getElementById("proxy_mode").value;
  if (mode !== (proxySaved.proxy_mode || "off")) return true;
  if (mode === "off") return false;
  return document.getElementById("proxy_host").value.trim() !== (proxySaved.proxy_host || "")
    || document.getElementById("proxy_port").value.trim() !== (proxySaved.proxy_port ? String(proxySaved.proxy_port) : "");
}

// The restart hint shows while the saved proxy differs from the one the open
// webviews were created with.
function syncProxyRestart() {
  const saved = proxyUrl(proxySaved.proxy_mode, proxySaved.proxy_host || "", proxySaved.proxy_port || 0);
  const running = proxyInUse.replace(/\/$/, "");
  document.getElementById("proxy_restart").hidden = saved.replace(/\/$/, "") === running;
}

function loadProxy(s) {
  proxyInUse = s.proxy_in_use || "";
  proxySupported = s.proxy_supported !== false;
  proxySaved = { proxy_mode: s.proxy_mode || "off", proxy_host: s.proxy_host || "", proxy_port: s.proxy_port || 0 };
  const mode = document.getElementById("proxy_mode");
  mode.value = proxySaved.proxy_mode;
  if (!proxySupported) {
    mode.disabled = true;
    mode.value = "off";
  }
  document.getElementById("proxy_host").value = proxySaved.proxy_host;
  document.getElementById("proxy_port").value = proxySaved.proxy_port ? String(proxySaved.proxy_port) : "";
  syncProxyRows();
  syncProxyRestart();
}

// Every change saves at once. Saves run one after another: each one reads the
// stored settings, fills in the page's values and writes them back, so two at the
// same time could undo each other.
let saveQueue = Promise.resolve(true);
let savesPending = 0;

function save({ proxy = false } = {}) {
  savesPending += 1;
  saveQueue = saveQueue.then(() => saveNow(proxy));
  return saveQueue;
}

// Finish an edit that is still in a text field and wait for running saves.
// False means one of them failed (the note says why).
function settleSaves() {
  const before = saveQueue;
  const active = document.activeElement;
  if (active && active.blur) active.blur();
  return savesPending || saveQueue !== before ? saveQueue : Promise.resolve(true);
}

async function saveNow(proxy) {
  let ok = false;
  try {
    const s = await invoke("get_settings");
    readPage(s, proxy);
    const warn = await invoke("set_settings", { settings: s });
    const saved = await invoke("get_settings");
    document.getElementById("hotkey").value = window.HotkeyFmt.toDisplay(saved.hotkey);
    document.getElementById("blur_hotkey").value = window.HotkeyFmt.toDisplay(saved.blur_hotkey);
    if (proxy) {
      loadProxy(saved);
    }
    if (warn) {
      flash(t("Salvo com observação: {0}", [warn]), 6000, "warn");
    } else {
      flash("Alterações salvas ✓", 1500);
    }
    ok = true;
    window.dispatchEvent(new Event("zeph:settings-saved"));
  } catch (e) {
    flash(String(e), 6000, "error");
  }
  savesPending -= 1;
  // A refused change must not stay on screen as if it were on. A refused proxy
  // stays in its fields to be corrected.
  if (!ok && !proxy && savesPending === 0) {
    try { await load({ keepProxy: true }); } catch (e) { /* the note already shows the failure */ }
  }
  return ok;
}

function readPage(s, proxy) {
  for (const f of BOOLS) {
    const el = document.getElementById(f);
    if (el) s[f] = el.checked;
  }
  s.nav_style = getNavStyleUI();
  s.page_overlays = s.nav_style === "minimal";
  s.accent = getAccentUI();
  s.backdrop = getBackdropUI();
  s.glass = Number(document.getElementById("glass").value);
  s.logo = logo;
  s.motion = document.getElementById("motion").value || "system";
  s.page_colors = document.getElementById("page_colors").value || "zeph";
  s.wordmark = document.getElementById("wordmark").value || "whatsapp";
  s.wordmark_text = document.getElementById("wordmark_text").value.trim();
  s.hotkey = window.HotkeyFmt.fromDisplay(document.getElementById("hotkey").value.trim()) || "CmdOrCtrl+Shift+W";
  s.blur_hotkey = window.HotkeyFmt.fromDisplay(document.getElementById("blur_hotkey").value.trim()) || "CmdOrCtrl+Shift+B";
  s.zoom = parseFloat(document.getElementById("zoom").value) || ZOOM_DEFAULT;
  s.theme = document.getElementById("theme").value || "system";
  s.title_bar = document.getElementById("title_bar").value || "auto";
  s.rendering = document.getElementById("rendering").value || "auto";
  s.language = document.getElementById("language").value;
  s.download_dir = downloadDir;
  s.notification_sound_file = notificationSoundFile;
  s.sleep_idle_hours = parseInt(document.getElementById("sleep_idle_hours").value, 10) || 0;
  s.quiet_start = document.getElementById("quiet_start").value || "22:00";
  s.quiet_end = document.getElementById("quiet_end").value || "08:00";
  if (proxy && proxySupported) {
    s.proxy_mode = document.getElementById("proxy_mode").value;
    s.proxy_host = document.getElementById("proxy_host").value.trim();
    const port = document.getElementById("proxy_port").value.trim();
    // Anything but plain digits becomes 0, which the backend rejects.
    s.proxy_port = /^[0-9]{1,5}$/.test(port) ? parseInt(port, 10) : 0;
  }
}

// --- Quick replies ---
const REPLIES_MAX = 100; // settings.rs keeps no more
let replyEdited = null; // the reply in the form; null for a new one

function replyNote(text, tone = "") {
  const n = document.getElementById("replies-note");
  if (tone) n.dataset.tone = tone; else delete n.dataset.tone;
  n.setAttribute("role", tone === "error" ? "alert" : "status");
  n.textContent = text;
}

function openReplyForm(reply) {
  replyEdited = reply;
  replyNote("");
  document.getElementById("reply_title").value = reply ? reply.title : "";
  document.getElementById("reply_text").value = reply ? reply.text : "";
  document.getElementById("reply_form").hidden = false;
  document.getElementById("reply_new").setAttribute("aria-expanded", "true");
  document.getElementById("reply_title").focus();
}

function closeReplyForm() {
  replyNote("");
  document.getElementById("reply_form").hidden = true;
  document.getElementById("reply_new").setAttribute("aria-expanded", "false");
  document.getElementById("reply_new").focus();
}

// In the same queue as every other save, so none undoes another. `change` gets
// the stored list and returns the new one.
function storeReplies(change) {
  savesPending += 1;
  saveQueue = saveQueue.then(async () => {
    try {
      const s = await invoke("get_settings");
      s.quick_replies = change(s.quick_replies || []);
      await invoke("set_settings", { settings: s });
      renderReplies((await invoke("get_settings")).quick_replies);
      replyNote("");
      return true;
    } catch (e) {
      replyNote(String(e));
      return false;
    } finally {
      savesPending -= 1;
    }
  });
  return saveQueue;
}

const sameReply = (a) => (b) => a.title === b.title && a.text === b.text;

async function saveReply(e) {
  e.preventDefault();
  const reply = { title: document.getElementById("reply_title").value, text: document.getElementById("reply_text").value };
  if (!reply.text.trim()) {
    replyNote("Escreva o texto da resposta.", "error");
    document.getElementById("reply_text").focus();
    return;
  }
  const old = replyEdited;
  const saved = await storeReplies((list) => {
    const at = old ? list.findIndex(sameReply(old)) : -1;
    if (at >= 0) return list.with(at, reply);
    if (list.length >= REPLIES_MAX) throw t("Limite de {0} respostas atingido.", [REPLIES_MAX]);
    return [...list, reply];
  });
  if (saved) closeReplyForm();
}

async function removeReply(reply) {
  if (!await Dlg.confirm(reply.title, { title: "Remover esta resposta?", okLabel: "Remover", danger: true })) return;
  await storeReplies((list) => list.toSpliced(list.findIndex(sameReply(reply)), 1));
  document.getElementById("reply_new").focus();
}

function renderReplies(list) {
  const target = document.getElementById("replies-list"), count = document.getElementById("replies_count");
  if (count) {
    count.textContent = list.length + " / " + REPLIES_MAX;
    count.hidden = !list.length;
  }
  if (!list.length) {
    const empty = document.createElement("div"), text = document.createElement("span");
    empty.className = "row";
    text.className = "row-text";
    for (const [part, value] of [["row-title", "Nenhuma resposta rápida ainda"], ["row-subtitle", "Crie uma resposta rápida para reenviar um texto pronto em qualquer conversa."]]) {
      const line = document.createElement("span");
      line.className = part;
      line.textContent = value;
      text.append(line);
    }
    empty.append(text);
    target.replaceChildren(empty);
    return;
  }
  target.replaceChildren(...list.map((reply) => {
    const row = document.createElement("div"), text = document.createElement("span");
    row.className = "reply-row";
    text.className = "row-text";
    text.translate = false;
    for (const [part, value] of [["row-title", reply.title], ["row-subtitle", reply.text]]) {
      const line = document.createElement("span");
      line.className = part;
      line.dir = "auto";
      line.textContent = value;
      text.append(line);
    }
    row.append(text);
    for (const [label, name, action] of [["Editar", "Editar {0}", openReplyForm], ["Remover", "Remover {0}", removeReply]]) {
      const b = document.createElement("button");
      b.type = "button";
      b.className = "secondary";
      b.textContent = label;
      b.setAttribute("aria-label", t(name, [reply.title]));
      b.addEventListener("click", () => action(reply));
      row.append(b);
    }
    return row;
  }));
}

// --- Accounts ---
let accountsBusy = false;

async function accountAction(action) {
  if (accountsBusy) return;
  accountsBusy = true;
  document.querySelectorAll('#accounts-list button, .add-row input, .add-row button, #startup_account')
    .forEach(el => { el.disabled = true; });
  const note = document.getElementById('accounts-note');
  note.textContent = 'Aguarde…';
  try {
    await action();
    note.textContent = '';
  } catch (error) {
    note.textContent = String(error);
  } finally {
    accountsBusy = false;
    document.getElementById('new_account_name').disabled = false;
    document.getElementById('add_account').disabled = false;
    document.getElementById('startup_account').disabled = false;
    await loadAccounts();
  }
}

function accountMenu(a, accounts, anchor) {
  const previous=document.getElementById("account-actions");if(previous){if(previous.dataset.open==="true")previous.hidePopover();previous.remove();}
  const menu = document.createElement("div"); menu.id="account-actions";menu.className="account-actions";
  const nativePopover=typeof menu.showPopover==="function";
  if(nativePopover)menu.setAttribute("popover", "auto");
  else {menu.style.position="fixed";menu.style.zIndex="9999";menu.showPopover=()=>{menu.style.display="block";menu.dataset.open="true";};menu.hidePopover=()=>{menu.style.display="none";menu.dataset.open="false";anchor.focus({preventScroll:true});};}menu.setAttribute("role", "menu");menu.setAttribute("aria-label", t("Ações de {0}", [a.name]));
  const actions = [
    ["Abrir conta", () => accountAction(() => invoke("open_account", {id:a.id}))],
    ...( /Win/.test(navigator.platform || navigator.userAgent) ? [[a.detached ? "Reintegrar à janela" : "Abrir em janela separada", () => accountAction(() => invoke(a.detached?"attach_account":"detach_account",{id:a.id}))]] : []),
    ...(a.is_default?[]:[["Usar ao iniciar",()=>accountAction(()=>invoke("set_default_account",{id:a.id}))]]),
    [a.notifications===false?"Ativar notificações desta conta":"Desativar notificações desta conta",()=>accountAction(()=>invoke("set_account_notifications",{id:a.id,on:a.notifications===false}))],
    [a.work?"Desmarcar conta de trabalho":"Marcar como conta de trabalho",()=>accountAction(()=>invoke("set_account_work",{id:a.id,on:!a.work}))],
    ["Alterar foto",()=>pickAccountPhoto(a.id)],
    ...(a.photo?[["Remover foto",()=>accountAction(()=>invoke("remove_account_photo",{id:a.id}))]]:[]),
    ["Renomear",async()=>{const name=await Dlg.prompt("",{title:"Renomear conta",value:a.name,okLabel:"Renomear",requiredMessage:"Informe um nome."});if(name!==null&&name!==a.name)await accountAction(()=>invoke("rename_account",{id:a.id,name}));}],
  ];
  const index=accounts.findIndex(x=>x.id===a.id);
  for(const [delta,label] of [[-1,"Mover para cima"],[1,"Mover para baixo"]]) {
    if(index+delta<0||index+delta>=accounts.length)continue;
    actions.push([label,()=>accountAction(()=>{const ids=accounts.map(x=>x.id);[ids[index],ids[index+delta]]=[ids[index+delta],ids[index]];return invoke("reorder_accounts",{ids});})]);
  }
  if(accounts.length>1)actions.push(["Remover conta",async()=>{if(await Dlg.confirm("A sessão local desta conta será apagada. Para usá-la novamente, você precisará ler o QR code.",{title:t('Remover "{0}"?',[a.name]),okLabel:"Remover",danger:true}))await accountAction(()=>invoke("remove_account",{id:a.id}));}]);
  let photoEnd=null;
  for(const [label,action] of actions){const button=document.createElement("button");button.type="button";button.textContent=label;button.setAttribute("role","menuitem");if(label==="Remover conta")button.className="danger";button.onclick=()=>{menu.hidePopover();menu.dataset.open="false";action();};menu.appendChild(button);if(label==="Alterar foto"||label==="Remover foto")photoEnd=button;}
  photoEnd.after(accountColours(a,menu));
  const lifecycle=new AbortController();
  const originalHide=menu.hidePopover.bind(menu);
  function afterClose(){menu.dataset.open="false";anchor.setAttribute("aria-expanded","false");lifecycle.abort();if(menu.isConnected)menu.remove();if(anchor.isConnected&&!document.querySelector('.dlg-backdrop,.account-actions[data-open="true"]'))anchor.focus({preventScroll:true});}
  menu.hidePopover=()=>{originalHide();afterClose();};
  function place(){
    const r=anchor.getBoundingClientRect(),m=menu.getBoundingClientRect(),padding=12,gap=6;
    const pane=document.querySelector('.prefs').getBoundingClientRect();
    if(!anchor.isConnected||r.bottom<pane.top||r.top>pane.bottom){menu.hidePopover();return;}
    const below=Math.max(0,innerHeight-padding-r.bottom-gap),above=Math.max(0,r.top-gap-padding),natural=menu.scrollHeight+2;
    const down=below>=natural||below>=above;
    menu.style.maxHeight=Math.max(40,Math.min(innerHeight-24,down?below:above))+"px";
    const height=menu.getBoundingClientRect().height;
    const top=down?r.bottom+gap:r.top-height-gap;
    const edge=document.documentElement.dir==="rtl"?r.left:r.right-m.width;
    menu.style.left=Math.max(padding,Math.min(edge,innerWidth-m.width-padding))+"px";
    menu.style.top=Math.max(padding,Math.min(top,innerHeight-height-padding))+"px";
  }
  menu.addEventListener("toggle",e=>{menu.dataset.open=String(e.newState==="open");anchor.setAttribute("aria-expanded",String(e.newState==="open"));if(e.newState==="closed")afterClose();});
  menu.addEventListener("keydown",e=>{
    if(e.key==="Escape"){e.preventDefault();menu.hidePopover();return;}
    const buttons=[...menu.querySelectorAll("button")],at=buttons.indexOf(document.activeElement);
    const swatches=[...menu.querySelectorAll(".account-colours button")],on=swatches.indexOf(document.activeElement);
    if(on>=0&&(e.key==="ArrowLeft"||e.key==="ArrowRight")){e.preventDefault();const step=(e.key==="ArrowRight")===(document.documentElement.dir!=="rtl")?1:-1;swatches[(on+step+swatches.length)%swatches.length].focus();return;}
    if(["ArrowDown","ArrowUp","Home","End"].includes(e.key)){e.preventDefault();const next=e.key==="Home"?0:e.key==="End"?buttons.length-1:(at+(e.key==="ArrowDown"?1:-1)+buttons.length)%buttons.length;buttons[next].focus();}
  });
  window.addEventListener("resize",place,{signal:lifecycle.signal});
  document.addEventListener("scroll",place,{capture:true,signal:lifecycle.signal});
  if(!nativePopover)document.addEventListener("pointerdown",e=>{if(!menu.contains(e.target)&&!anchor.contains(e.target))menu.hidePopover();},{signal:lifecycle.signal});
  document.body.appendChild(menu);menu.showPopover();menu.dataset.open="true";anchor.setAttribute("aria-expanded","true");place();menu.querySelector("button").focus();

}
// One swatch per account colour, in the order of accounts::COLOURS in Rust.
function accountColours(a,menu){
  const names=[t("Verde"),t("Azul"),t("Âmbar"),t("Roxo"),t("Turquesa"),t("Vermelho")];
  const group=document.createElement("div");group.className="account-colours";group.setAttribute("role","group");group.setAttribute("aria-label",t("Cor da conta"));
  const label=document.createElement("span");label.className="account-colours-label";label.textContent=t("Cor da conta");label.setAttribute("aria-hidden","true");
  const row=document.createElement("div");row.className="account-colours-row";
  names.forEach((name,i)=>{
    const b=document.createElement("button");b.type="button";b.dataset.tint=String(i);b.title=name;
    b.setAttribute("role","menuitemradio");b.setAttribute("aria-label",name);b.setAttribute("aria-checked",String((a.color??0)===i));
    b.onclick=()=>{menu.hidePopover();if((a.color??0)!==i)accountAction(()=>invoke("set_account_color",{id:a.id,color:i}));};
    row.appendChild(b);
  });
  group.append(label,row);
  return group;
}
const PHOTO_MAX_BYTES = 5 * 1024 * 1024, PHOTO_SIZE = 96;

// Pick a PNG/JPEG, crop it to a centred square, scale it to 96x96 and hand the
// PNG bytes to the backend (which validates and stores them per account).
function pickAccountPhoto(id) {
  const input = document.createElement("input");
  input.type = "file";
  input.accept = "image/png,image/jpeg";
  input.onchange = async () => {
    const file = input.files && input.files[0];
    if (!file) return;
    const note = document.getElementById("accounts-note");
    if (file.size > PHOTO_MAX_BYTES) { note.textContent = t("A imagem tem mais de 5 MB."); return; }
    await accountAction(async () => {
      let png;
      try {
        const bmp = await createImageBitmap(file);
        const side = Math.min(bmp.width, bmp.height);
        const canvas = document.createElement("canvas");
        canvas.width = canvas.height = PHOTO_SIZE;
        canvas.getContext("2d").drawImage(bmp, (bmp.width - side) / 2, (bmp.height - side) / 2, side, side, 0, 0, PHOTO_SIZE, PHOTO_SIZE);
        const blob = await new Promise((res) => canvas.toBlob(res, "image/png"));
        png = Array.from(new Uint8Array(await blob.arrayBuffer()));
      } catch (e) {
        throw new Error(t("Não foi possível ler a imagem."));
      }
      await invoke("set_account_photo", { id, png });
    });
  };
  input.click();
}

function svgIcon(paths) {
  const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  svg.setAttribute("viewBox", "0 0 24 24");
  svg.setAttribute("aria-hidden", "true");
  for (const d of paths) {
    const p = document.createElementNS("http://www.w3.org/2000/svg", "path");
    p.setAttribute("d", d);
    svg.appendChild(p);
  }
  return svg;
}

// Pressing the button of an open menu closes it. The press itself already
// dismisses the popover, so the click that follows must not open it again.
function wireMenuButton(button, open) {
  let wasOpen = false;
  button.addEventListener("pointerdown", () => { wasOpen = button.getAttribute("aria-expanded") === "true"; });
  button.addEventListener("click", () => {
    const close = wasOpen;
    wasOpen = false;
    if (!close) return open();
    const menu = document.getElementById("account-actions");
    if (menu) menu.hidePopover();
  });
}

function renderAccounts(accounts) {
  const list=document.getElementById("accounts-list"),startup=document.getElementById("startup_account");
  if(document.getElementById("account-actions")?.dataset.open==="true")return;
  list.replaceChildren();startup.replaceChildren();
  for(const a of accounts){
    const option=document.createElement("option");option.value=a.id;option.textContent=a.name;option.selected=a.is_default;startup.appendChild(option);
    const row=document.createElement("div");row.className="account-row";
    const avatar=document.createElement("span");avatar.className="account-avatar";avatar.setAttribute("aria-hidden","true");if(a.photo){const img=document.createElement("img");img.src=a.photo;img.alt="";avatar.classList.add("has-photo");avatar.appendChild(img);}else {avatar.dataset.tint=String(a.color??0);avatar.textContent=a.name.trim().split(/\s+/).slice(0,2).map(x=>Array.from(x)[0]||"").join("").toUpperCase();}
    const open=document.createElement("button");open.type="button";open.className="account-open";open.setAttribute("aria-label",t("Abrir {0}",[a.name]));
    const name=document.createElement("span");name.className="acct-name";name.textContent=a.name;
    const info=document.createElement("span");info.className="acct-subtitle";info.textContent=(a.detached?t("Em janela separada"):a.is_default?t("Conta ao iniciar"):"WhatsApp")+(a.work?" · "+t("Trabalho"):"");open.append(name,info);open.onclick=()=>accountAction(()=>invoke("open_account",{id:a.id}));
    row.append(avatar,open);
    if(a.unread){const badge=document.createElement("span");badge.className="acct-unread";badge.textContent=a.unread;badge.title=a.unread===1?t("1 conversa não lida"):t("{0} conversas não lidas",[a.unread]);row.appendChild(badge);}
    if(a.notifications===false){const off=document.createElement("span");off.className="acct-muted";off.title=t("Notificações desativadas para esta conta");off.setAttribute("role","img");off.setAttribute("aria-label",off.title);off.appendChild(svgIcon(["M8.7 3A6 6 0 0 1 18 8a21.3 21.3 0 0 0 .6 5","M17 17H3s3-2 3-9a4.67 4.67 0 0 1 .3-1.7","M10.3 21a1.94 1.94 0 0 0 3.4 0","M2 2l20 20"]));row.appendChild(off);}
    const more=document.createElement("button");more.type="button";more.className="account-more";more.setAttribute("aria-label",t("Opções de {0}",[a.name]));more.setAttribute("aria-haspopup","menu");more.setAttribute("aria-expanded","false");more.appendChild(svgIcon(["M12 5h.01","M12 12h.01","M12 19h.01"]));wireMenuButton(more,()=>accountMenu(a,accounts,more));row.appendChild(more);list.appendChild(row);
  }
}

async function loadAccounts() {
  try {
    const accounts = await invoke("list_accounts");
    renderAccounts(accounts);
  } catch (e) {
    const note = document.getElementById('accounts-note');
    note.dataset.tone = 'error';
    note.setAttribute('role', 'alert');
    note.textContent = t('Não foi possível carregar as contas: {0}', [String(e)]);
  }
}

// --- Translation (ai.rs): its own file and commands, so the key is in no backup ---
const AI_LANGUAGES = ["en", "id", "es", "pt-BR", "ar", "zh-CN", "ja", "ko", "ru", "fr", "de", "tr", "vi", "th", "hi"];
const aiField = (name) => document.getElementById("ai_" + name);
let aiSaved = { enabled: false, url: "", has_key: false };
// How to get started with each service, for someone who never had an API key. What it
// says about prices and privacy is from the services' own pages (December 2026).
const AI_KEY_STEPS = [
  "Abra a página de chaves e entre na sua conta, ou crie uma.",
  "Crie uma chave de API. Se pedir um nome, escreva Zeph.",
  "Copie a chave, cole no campo abaixo e escolha um modelo.",
];
const AI_ABOUT = {
  "http://localhost:11434/v1": "Grátis e sem conta. O modelo ocupa alguns GB no disco e usa a memória do computador.",
  "https://generativelanguage.googleapis.com/v1beta/openai": "Tem um nível gratuito. Nele, o Google pode usar os textos enviados para melhorar seus produtos, e pessoas podem lê-los. Não use com conversas particulares.",
  "https://api.openai.com/v1": "É pago à parte: a assinatura do ChatGPT não inclui a API.",
  "https://api.groq.com/openai/v1": "Tem um plano gratuito com limite de uso.",
  "https://openrouter.ai/api/v1": "Os modelos com “:free” no nome são gratuitos, com limite diário.",
};

function aiUrl() { return aiField("service").value || aiField("url").value.trim(); }

function aiGoogle() { return aiUrl() === "https://translate.googleapis.com/translate_a/single"; }
function aiLocal() { return /^http:\/\/(localhost|127\.0\.0\.1|\[::1\])([:/]|$)/i.test(aiUrl()); }
function aiKeySaved() { return aiSaved.has_key && aiSaved.url === aiUrl(); }

function syncAi() {
  const own = !aiField("service").value;
  const local = aiLocal();
  aiField("form").hidden = !aiField("enabled").checked;
  document.querySelectorAll(".ai-url").forEach((e) => { e.hidden = !own; });
  document.querySelectorAll(".ai-key").forEach((e) => { e.hidden = local || aiGoogle(); });
  document.querySelectorAll(".ai-model").forEach((e) => { e.hidden = aiGoogle(); });
  aiField("key").placeholder = aiKeySaved() ? t("Chave salva") : "";
  aiField("where").textContent = aiGoogle()
    ? "Só traduz, sem resumos. O texto que você mandar traduzir vai para o Google. Este acesso gratuito não é oficial: às vezes o Google recusa, e ele pode parar de funcionar."
    : local
    ? "As mensagens ficam neste computador. O serviço precisa estar aberto e o modelo já baixado."
    : "As mensagens escolhidas são enviadas a esse serviço, pela sua conta e com os preços e as regras dele. Um resumo inclui os nomes de quem escreveu.";
}

function showAiGuide() {
  const service = aiField("service").value;
  const local = aiLocal();
  aiField("guide").hidden = !service || aiGoogle();
  if (aiField("guide").hidden) return;
  aiField("guide").open = !aiKeySaved() && !(local && aiSaved.enabled);
  aiField("guide_title").textContent = local ? "Como preparar o Ollama" : "Como conseguir uma chave de API";
  const steps = local
    ? ["Baixe e instale o Ollama.", "Abra o Terminal e rode este comando:", "Quando terminar, escolha o modelo abaixo."]
    : AI_KEY_STEPS;
  aiField("steps").replaceChildren(...steps.map((step, i) => {
    const li = document.createElement("li");
    li.append(step);
    if (local && i === 1) {
      const code = document.createElement("code");
      code.translate = false;
      code.append("ollama pull gemma3");
      li.append(" ", code);
    }
    return li;
  }));
  aiField("page").textContent = local ? "Baixar o Ollama" : "Abrir a página de chaves";
  aiField("about").textContent = AI_ABOUT[service];
}

// The service's own list, so nobody has to know what its models are called.
let aiListed = "";
async function listAi() {
  const url = aiUrl();
  const key = aiField("key").value.trim();
  if (!url || aiGoogle() || !(aiLocal() || key || aiKeySaved())) return;
  const asked = url + "\n" + key;
  if (asked === aiListed) return;
  aiListed = asked;
  aiField("note").textContent = "Buscando os modelos…";
  try {
    const list = await invoke("ai_models", { change: aiForm(false) });
    if (asked !== aiListed) return;
    aiField("models").replaceChildren(...list.map((name) => new Option("", name)));
    const model = aiField("model");
    if (!model.value.trim() && list.length) {
      model.value = list.find((n) => n === "gemini-flash-lite-latest") || list.find((n) => n === "gemini-flash-latest") || list.find((n) => /:free$/.test(n)) || list.find((n) => /-mini$/.test(n)) || list[0];
    }
    aiField("note").textContent = t("Modelos encontrados: {0}. Apague o campo para ver todos.", [list.length]);
  } catch (error) {
    if (asked !== aiListed) return;
    aiListed = "";
    const n = aiField("note");
    n.dataset.tone = "error";
    n.setAttribute("role", "alert");
    n.textContent = String(error);
  }
}

function changeAiService() {
  const saved = aiSaved.url === aiUrl();
  aiListed = "";
  aiField("key").value = "";
  aiField("model").value = saved ? aiSaved.model : "";
  aiField("models").replaceChildren();
  aiField("note").textContent = "";
  syncAi();
  showAiGuide();
}

async function loadAi() {
  fillAiLanguages();
  aiSaved = await invoke("get_ai");
  aiField("enabled").checked = aiSaved.enabled;
  aiField("service").value = aiSaved.url;
  // Not one of the services in the list: its own address.
  const own = aiField("service").value !== aiSaved.url;
  if (own) aiField("service").value = "";
  aiField("url").value = own ? aiSaved.url : "";
  aiField("model").value = aiSaved.model;
  aiField("key").value = "";
  aiField("language").value = aiSaved.language;
  syncAi();
  showAiGuide();
}

function fillAiLanguages() {
  const names = new Intl.DisplayNames([I18n.lang()], { type: "language" });
  const chosen = aiField("language").value;
  aiField("language").replaceChildren(...["", ...AI_LANGUAGES].map((code) => {
    const option = document.createElement("option");
    option.value = code;
    option.textContent = code ? names.of(code) : "Idioma do Zeph";
    return option;
  }));
  aiField("language").value = chosen;
}

function aiForm(enabled) {
  return {
    enabled, url: aiUrl() || aiSaved.url, model: aiField("model").value, language: aiField("language").value,
    key: aiField("key").value.trim() || null,
  };
}

async function saveAi(e) {
  e.preventDefault();
  aiField("save").disabled = true;
  aiField("note").textContent = "Testando…";
  try {
    aiListed = ""; // A list still on its way must not write over the result.
    await invoke("set_ai", { change: aiForm(true) });
    await loadAi();
    aiField("note").textContent = t("Funcionou: {0}", [await invoke("test_ai")]);
  } catch (error) {
    const n = aiField("note");
    n.dataset.tone = "error";
    n.setAttribute("role", "alert");
    n.textContent = String(error);
  }
  aiField("save").disabled = false;
}

// On only shows the form: nothing is in use until it is saved. Off is at once.
async function toggleAi() {
  aiField("note").textContent = "";
  syncAi();
  if (aiField("enabled").checked) { aiField("service").focus(); return; }
  if (!aiSaved.enabled) return;
  try {
    await invoke("set_ai", { change: { enabled: false, url: aiSaved.url, model: aiSaved.model, language: aiSaved.language, key: null } });
    await loadAi();
  } catch (error) { flash(String(error), 6000, "error"); }
}

// The maintainer, and people with five merged pull requests (CONTRIBUTING.md). Everyone is credited in the changelog,
// and whatRust's authors in the note below the list. Links open in the browser through the backend, which builds the
// github.com address itself.
const CONTRIBUTORS = ["UnnamedPeople-Chin", "Kartikey22196", "laylatechie"];
function renderContributors() {
  const list = document.getElementById("contributors");
  if (!list) return;
  for (const login of CONTRIBUTORS) {
    const li = document.createElement("li");
    const a = document.createElement("a");
    a.href = "https://github.com/" + login;
    a.textContent = login;
    a.addEventListener("click", (e) => {
      e.preventDefault();
      invoke("open_contributor", { login }).catch(() => {});
    });
    li.appendChild(a);
    list.appendChild(li);
  }
}

async function addAccount() {
  const input = document.getElementById("new_account_name");
  const name = input.value.trim();
  if (!name || accountsBusy) return;
  await accountAction(async () => {
    await invoke("add_account", { name });
    input.value = "";
  });
}

window.addEventListener("DOMContentLoaded", () => {
  // The macOS rows stay hidden until load() knows the platform.
  document.getElementById("menubar_only").addEventListener("change", syncMenuBarIconRow);
  document.getElementById("hide_dock_icon").addEventListener("change", syncMenuBarIconRow);
  load();
  loadAccounts();
  loadLock();
  wireLock();
  document.querySelector(".prefs").addEventListener("change", (e) => {
    if (!OWN_SAVE.has(e.target.id)) save();
  });
  document.getElementById("relaunch").addEventListener("click", async () => {
    try { await invoke("restart_app"); } catch (e) { flash(String(e), 6000, "error"); }
  });
  document.getElementById("proxy_mode").addEventListener("change", syncProxyRows);
  for (const id of ["proxy_host", "proxy_port"]) {
    document.getElementById(id).addEventListener("input", syncProxyRows);
  }
  document.getElementById("proxy_apply").addEventListener("click", () => save({ proxy: true }));
  document.getElementById("proxy_discard").addEventListener("click", async () => {
    try { loadProxy(await invoke("get_settings")); } catch (e) { flash(String(e), 6000, "error"); }
  });
  document.getElementById("proxy_restart_btn").addEventListener("click", async () => {
    try {
      await invoke("restart_app");
    } catch (e) {
      flash(String(e), 6000, "error");
    }
  });
  document.getElementById("add_account").addEventListener("click", addAccount);
  document.getElementById("reply_new").addEventListener("click", () => openReplyForm(null));
  document.getElementById("reply_cancel").addEventListener("click", closeReplyForm);
  document.getElementById("reply_form").addEventListener("submit", saveReply);
  document.getElementById("reply_form").addEventListener("keydown", (e) => {
    if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); closeReplyForm(); }
  });
  loadAi().catch((e) => { aiField("note").textContent = String(e); });
  aiField("enabled").addEventListener("change", toggleAi);
  aiField("service").addEventListener("change", changeAiService);
  aiField("page").addEventListener("click", () => {
    invoke("open_ai_page", { service: aiField("service").value }).catch((e) => { aiField("note").textContent = String(e); });
  });
  aiField("key").addEventListener("change", listAi);
  aiField("key").addEventListener("paste", () => setTimeout(listAi));
  aiField("model").addEventListener("focus", listAi);
  aiField("url").addEventListener("input", syncAi);
  aiField("form").addEventListener("submit", saveAi);
  renderContributors();
  document.getElementById('startup_account').addEventListener('change', event => {
    const id = event.target.value;
    accountAction(() => invoke('set_default_account', { id }));
  });
  document.getElementById("new_account_name").addEventListener("keydown", (e) => {
    if (e.key === "Enter") addAccount();
  });
  document.getElementById("record_hotkey").addEventListener("click", () => toggleRecording("hotkey", "record_hotkey"));
  document.getElementById("record_blur_hotkey").addEventListener("click", () => toggleRecording("blur_hotkey", "record_blur_hotkey"));
  document.getElementById("choose_download_dir").addEventListener("click", chooseDownloadDir);
  document.getElementById("reset_download_dir").addEventListener("click", resetDownloadDir);
  document.getElementById("choose_notification_sound").addEventListener("click", chooseNotificationSound);
  document.getElementById("reset_notification_sound").addEventListener("click", resetNotificationSound);
  document.getElementById("choose_icon").addEventListener("click", chooseIcon);
  document.getElementById("logo_custom").addEventListener("change", chooseIcon);
  for (const key of ["accent", "original"]) {
    document.getElementById("logo_" + key).addEventListener("change", () => pickLogo(key));
  }
  // These show their effect at once; the change then saves like any other.
  for (const key of NAV_STYLES) {
    document.getElementById("nav_style_" + key).addEventListener("change", () => setNavStyleUI(key));
  }
  for (const key of ACCENTS) {
    document.getElementById("accent_" + key).addEventListener("change", () => setAccentUI(key));
  }
  for (const key of BACKDROPS) {
    document.getElementById("backdrop_" + key).addEventListener("change", () => setBackdropUI(key));
  }
  document.getElementById("glass").addEventListener("input", (e) => setGlassUI(e.target.value));
  document.getElementById("motion").addEventListener("change", (e) => setMotionUI(e.target.value));
  document.getElementById("wordmark").addEventListener("change", (e) => {
    setWordmarkUI(e.target.value);
    if (e.target.value === "custom") document.getElementById("wordmark_text").focus();
  });
  document.getElementById("quiet_hours").addEventListener("change", syncQuietRow);
  document.getElementById("sleep_now").addEventListener("click", sleepInactiveNow);
  document.getElementById("export_backup").addEventListener("click", exportBackup);
  document.getElementById("import_backup").addEventListener("click", importBackup);
  document.getElementById("link_app_choose").addEventListener("click", () => {
    invoke("open_link_settings").catch((e) => {
      document.getElementById("link_app_subtitle").textContent = String(e);
    });
  });
  // The zoom shortcuts change it from the WhatsApp window, and the link app is
  // picked in Windows; catch up on return.
  window.addEventListener("focus", () => {
    loadLinkApp();
    invoke("get_settings").then((s) => {
      if (Number.isFinite(s.zoom)) selectNearestZoom(s.zoom);
    }).catch(() => {});
  });
  document.getElementById("language").addEventListener("change", () => {
    I18n.setLang(document.getElementById("language").value);
    fillAiLanguages();
    loadLinkApp();
  });
});

// --- App lock ---

async function loadLock() {
  const disabled = document.getElementById("lock-disabled");
  const enabled = document.getElementById("lock-enabled");
  let s;
  try {
    s = await invoke("get_lock_status");
  } catch (e) {
    enabled.hidden = true;
    disabled.hidden = false;
    if (disabled.querySelectorAll) for (const el of disabled.querySelectorAll("input, button")) el.disabled = true;
    const note = document.getElementById("note");
    if (note) { note.dataset.tone = "error"; note.setAttribute("role", "alert"); note.textContent = String(e); }
    return;
  }
  if (disabled.querySelectorAll) for (const el of disabled.querySelectorAll("input, button")) el.disabled = false;
  disabled.hidden = s.enabled;
  enabled.hidden = !s.enabled;

  if (s.enabled) {
    const row = document.getElementById("biometric_row");
    row.hidden = !s.biometric_available;
    document.getElementById("biometric_label").textContent = t("Usar {0}", [s.biometric_label]);
    document.getElementById("biometric_enabled").checked = s.biometric_enabled;
    document.getElementById("lock_on_launch").checked = s.lock_on_launch;
    document.getElementById("lock_on_hide").checked = s.lock_on_hide;
    document.getElementById("auto_unlock").checked = s.auto_unlock;
    document.getElementById("idle_min").value = String(Math.round(s.idle_secs / 60));
  }
}

async function saveLockOptions() {
  const idleMin = parseInt(document.getElementById("idle_min").value, 10) || 0;
  await invoke("set_app_lock_options", {
    lockOnLaunch: document.getElementById("lock_on_launch").checked,
    lockOnHide: document.getElementById("lock_on_hide").checked,
    idleSecs: Math.max(0, idleMin) * 60,
  });
}

function wireLock() {
  document.getElementById("choose_blur").addEventListener("click", () =>
    invoke("open_privacy_blur").catch((e) => Dlg.alert(String(e), { title: "Não foi possível abrir" })));
  const submitEnableLock = async () => {
    const a = document.getElementById("lock_pw1").value;
    const b = document.getElementById("lock_pw2").value;
    try {
      await invoke("set_app_lock_password", { new: a, confirm: b });
      document.getElementById("lock_pw1").value = "";
      document.getElementById("lock_pw2").value = "";
      await loadLock();
    } catch (e) { await Dlg.alert(String(e), { title: "Não foi possível ativar o bloqueio" }); }
  };
  document.getElementById("enable_lock").addEventListener("click", submitEnableLock);
  for (const id of ["lock_pw1", "lock_pw2"]) {
    document.getElementById(id).addEventListener("keydown", (e) => {
      if (e.key === "Enter") submitEnableLock();
    });
  }

  document.getElementById("lock_now").addEventListener("click", async () => {
    try { await invoke("lock_app"); } catch (e) { await Dlg.alert(String(e), { title: "Não foi possível bloquear" }); }
  });

  document.getElementById("change_pw").addEventListener("click", async () => {
    const current = await Dlg.prompt("", {
      title: "Senha atual",
      password: true,
      okLabel: "Continuar",
      requiredMessage: "Informe sua senha atual.",
    });
    if (current === null) return;
    const next = await Dlg.prompt("Pelo menos 6 caracteres.", {
      title: "Nova senha",
      password: true,
      okLabel: "Alterar",
      requiredMessage: "Informe uma nova senha.",
    });
    if (next === null) return;
    try {
      await invoke("change_app_lock_password", { current, new: next, confirm: next });
      await Dlg.alert("Sua senha de bloqueio foi alterada.", { title: "Senha alterada" });
    } catch (e) { await Dlg.alert(String(e), { title: "Não foi possível alterar a senha" }); }
  });

  document.getElementById("disable_lock").addEventListener("click", async () => {
    const current = await Dlg.prompt("Informe sua senha atual para desativar o bloqueio.", {
      title: "Desativar bloqueio",
      password: true,
      okLabel: "Desativar",
      danger: true,
      requiredMessage: "Informe sua senha atual.",
    });
    if (current === null) return;
    try {
      await invoke("disable_app_lock", { current });
      await loadLock();
    } catch (e) { await Dlg.alert(String(e), { title: "Não foi possível desativar o bloqueio" }); }
  });

  document.getElementById("biometric_enabled").addEventListener("change", async (e) => {
    try {
      await invoke("set_biometric_enabled", { enabled: e.target.checked });
    } catch (err) {
      e.target.checked = !e.target.checked; // revert on failure
      await Dlg.alert(String(err), { title: "Não foi possível alterar a biometria" });
    }
    await loadLock();
  });

  document.getElementById("auto_unlock").addEventListener("change", async (e) => {
    const on = e.target.checked;
    const password = on ? await Dlg.prompt("Informe sua senha atual. O Zeph guarda só quantos caracteres ela tem.", {
      title: "Desbloquear sem apertar Enter",
      password: true,
      okLabel: "Ativar",
      requiredMessage: "Informe sua senha atual.",
    }) : null;
    if (on && password === null) { e.target.checked = false; return; }
    try {
      await invoke("set_auto_unlock", { password });
    } catch (err) {
      await Dlg.alert(String(err), { title: "Não foi possível salvar" });
    }
    await loadLock();
  });

  const reportLockOptionFailure = (e) => Dlg.alert(String(e), { title: "Não foi possível salvar" });
  for (const id of ["lock_on_launch", "lock_on_hide"]) {
    document.getElementById(id).addEventListener("change", () => saveLockOptions().catch(reportLockOptionFailure));
  }
  document.getElementById("idle_min").addEventListener("change", () => saveLockOptions().catch(reportLockOptionFailure));
}

// --- Shortcut recorder ---

let recordingHotkey = false;
let hotkeyPrev = "";
let recordInputId = "hotkey";
let recordBtnId = "record_hotkey";
const MODIFIER_KEYS = new Set(["Control", "Shift", "Alt", "Meta"]);

function setHotkeyHint(msg) {
  const hint = document.getElementById("hotkey_hint");
  if (!msg) { hint.hidden = true; hint.textContent = ""; }
  else { hint.textContent = msg; hint.hidden = false; }
}

function stopRecording(restore) {
  if (!recordingHotkey) return;
  recordingHotkey = false;
  window.removeEventListener("keydown", onRecordKeydown, true);
  window.removeEventListener("blur", onRecordBlur, true);
  const btn = document.getElementById(recordBtnId);
  btn.textContent = "Gravar";
  btn.classList.remove("recording");
  btn.setAttribute("aria-pressed", "false");
  if (restore) document.getElementById(recordInputId).value = hotkeyPrev;
}

function onRecordBlur() { setHotkeyHint(""); stopRecording(true); }

function onRecordKeydown(e) {
  e.preventDefault();
  e.stopPropagation();
  if (MODIFIER_KEYS.has(e.key)) return;            // ignore bare modifiers
  if (e.key === "Escape") { setHotkeyHint(""); stopRecording(true); return; }
  const mods = { ctrl: e.ctrlKey, alt: e.altKey, shift: e.shiftKey, meta: e.metaKey };
  const accel = window.HotkeyFmt.comboToAccelerator(mods, e.code);
  if (accel === null) { setHotkeyHint("Tecla não suportada. Tente outra."); return; }
  if (!window.HotkeyFmt.isValidCombo(mods, e.code)) {
    setHotkeyHint("Inclua Ctrl, Alt ou Shift.");
    return;
  }
  const targetInput = document.getElementById(recordInputId);
  targetInput.value = window.HotkeyFmt.toDisplay(accel);
  targetInput.dispatchEvent(new Event("change", { bubbles: true }));
  setHotkeyHint("");
  stopRecording(false);
}

function toggleRecording(inputId, btnId) {
  const same = recordingHotkey && recordBtnId === btnId;
  if (recordingHotkey) {
    setHotkeyHint("");
    stopRecording(true);
    if (same) return;
  }
  recordingHotkey = true;
  recordInputId = inputId;
  recordBtnId = btnId;
  hotkeyPrev = document.getElementById(inputId).value;
  const btn = document.getElementById(btnId);
  btn.textContent = "Pressione as teclas… (Esc cancela)";
  btn.classList.add("recording");
  btn.setAttribute("aria-pressed", "true");
  setHotkeyHint("");
  window.addEventListener("keydown", onRecordKeydown, true);
  window.addEventListener("blur", onRecordBlur, true);
}
