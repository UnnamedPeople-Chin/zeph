const invoke = window.__TAURI__?.core?.invoke;
const form = document.getElementById("unlock-form");
const pwField = document.getElementById("pw-field");
const pwd = document.getElementById("password");
const togglePw = document.getElementById("toggle-pw");
const boxes = document.getElementById("boxes");
const capsHint = document.getElementById("caps-hint");
const unlockBtn = document.getElementById("unlock");
const bioBtn = document.getElementById("biometric");
const bioText = document.getElementById("biometric-text");
const errEl = document.getElementById("error");
const chrome = document.getElementById("lock-chrome");
const hideBtn = document.getElementById("hide-lock");
const resetBtn = document.getElementById("reset");

const translate = (msg, args) => (typeof window.t === "function" ? window.t(msg, args) : msg);

function focusPassword(force = false) {
  if (document.querySelector(".dlg-backdrop")) return;
  const active = document.activeElement;
  if (active === pwd) return;
  if (!force) {
    if (active && active !== document.body && active !== document.documentElement) {
      return;
    }
  }
  pwd.focus({ preventScroll: true });
}

window.__zephFocusLock = focusPassword;

let busy = false;
let throttleTimer = null;
let throttleUntil = 0;
// Settings -> Privacy -> Unlock without pressing Enter: the length at which the
// password is tried. 0 waits for Enter.
let completeAt = 0;

// The boxes say nothing about the real password: always six while it is shorter,
// then as many as were typed, up to what fits (the last ones, after that).
const FEW = 6, MANY = 12;
let settling = null;

function drawBoxes() {
  clearTimeout(settling);
  settling = null;
  pwField.classList.remove("wrong");
  const typed = Array.from(pwd.value);
  const at = (n) => Array.from(pwd.value.slice(0, n)).length;
  const from = at(pwd.selectionStart ?? pwd.value.length);
  const to = at(pwd.selectionEnd ?? pwd.value.length);
  const count = Math.min(MANY, Math.max(FEW, typed.length));
  const skip = Math.max(0, typed.length - count);
  while (boxes.children.length > count) boxes.lastElementChild.remove();
  while (boxes.children.length < count) boxes.append(document.createElement("span"));
  boxes.classList.toggle("more", skip > 0);
  Array.from(boxes.children).forEach((box, i) => {
    const n = i + skip;
    box.style.setProperty("--i", i);
    box.classList.toggle("on", n < typed.length);
    box.classList.toggle("sel", n >= from && n < to);
    box.classList.toggle("here", from === to && n === Math.min(to, count + skip - 1));
    const shown = pwd.type === "text" && n < typed.length ? typed[n] : "";
    if (box.textContent !== shown) box.textContent = shown;
  });
}

// The characters stay for a moment, in red, before the boxes are empty again.
function showWrong() {
  pwd.value = "";
  pwField.classList.add("wrong");
  clearTimeout(settling);
  settling = setTimeout(drawBoxes, 420);
}

// Zeph opens a moment later, so this can be seen (commands.rs).
function showOpen() {
  document.body.classList.add("open");
}

function isThrottled() {
  return throttleUntil > Date.now();
}

function stopThrottle() {
  if (throttleTimer !== null) {
    clearInterval(throttleTimer);
    throttleTimer = null;
  }
  throttleUntil = 0;
}

function startThrottle(seconds) {
  stopThrottle();
  const secs = Math.max(1, Math.round(seconds));
  throttleUntil = Date.now() + secs * 1000;
  unlockBtn.disabled = true;

  const render = () => {
    const remaining = Math.ceil((throttleUntil - Date.now()) / 1000);
    if (remaining <= 0) {
      stopThrottle();
      errEl.textContent = "";
      pwField.classList.remove("invalid");
      if (!busy) {
        unlockBtn.disabled = false;
        pwd.focus();
      }
      return;
    }
    errEl.textContent = translate("Muitas tentativas. Tente de novo em {0}s.", [String(remaining)]);
  };

  render();
  throttleTimer = setInterval(render, 1000);
}

function setPwVisible(visible) {
  pwd.type = visible ? "text" : "password";
  togglePw.setAttribute("aria-pressed", visible ? "true" : "false");
  const label = translate(visible ? "Ocultar senha" : "Mostrar senha");
  togglePw.title = label;
  togglePw.setAttribute("aria-label", label);
  const openIcon = togglePw.querySelector(".icon-eye-open");
  const closedIcon = togglePw.querySelector(".icon-eye-closed");
  openIcon?.toggleAttribute("hidden", visible);
  closedIcon?.toggleAttribute("hidden", !visible);
  drawBoxes();
}

function triggerShake() {
  pwField.classList.remove("shake");
  void pwField.offsetWidth;
  pwField.classList.add("shake");
}

function markInvalid(message) {
  pwField.classList.add("invalid");
  pwd.setAttribute("aria-invalid", "true");
  triggerShake();
  if (message !== undefined) errEl.textContent = message;
}

function clearInvalid() {
  pwField.classList.remove("invalid", "shake");
  pwd.removeAttribute("aria-invalid");
  if (!isThrottled()) errEl.textContent = "";
}

function updateCapsLock(e) {
  if (typeof e.getModifierState === "function") {
    capsHint.hidden = !e.getModifierState("CapsLock");
  }
}

async function tryPassword() {
  if (busy || isThrottled() || !invoke) return;
  const password = pwd.value;
  if (!password) {
    markInvalid(translate("Informe sua senha."));
    pwd.focus();
    return;
  }

  busy = true;
  unlockBtn.disabled = true;
  unlockBtn.textContent = translate("Verificando…");
  bioBtn.disabled = true;
  if (!isThrottled()) errEl.textContent = "";
  pwField.classList.remove("invalid", "shake");

  try {
    const ok = await invoke("unlock_password", { password });
    if (ok) {
      showOpen();
    } else {
      setPwVisible(false);
      showWrong();
      markInvalid(translate("Senha incorreta. Tente novamente."));
      pwd.focus();
    }
  } catch (e) {
    const wait = /^throttled:(\d+)$/.exec(String(e));
    if (wait) {
      markInvalid();
      startThrottle(Number(wait[1]));
    } else {
      markInvalid(translate("Não foi possível desbloquear. Tente novamente."));
    }
  } finally {
    busy = false;
    unlockBtn.textContent = translate("Desbloquear");
    unlockBtn.disabled = isThrottled();
    bioBtn.disabled = false;
  }
}

async function tryBiometric() {
  if (busy || !invoke) return;
  busy = true;
  unlockBtn.disabled = true;
  bioBtn.disabled = true;
  if (!isThrottled()) errEl.textContent = "";
  pwField.classList.remove("invalid", "shake");

  try {
    const ok = await invoke("unlock_biometric");
    if (ok) showOpen();
    else if (!isThrottled()) {
      errEl.textContent = translate("Não foi possível confirmar a biometria. Digite sua senha.");
    }
  } catch {
    if (!isThrottled()) {
      errEl.textContent = translate("Não foi possível confirmar a biometria. Digite sua senha.");
    }
  } finally {
    busy = false;
    unlockBtn.disabled = isThrottled();
    bioBtn.disabled = false;
  }
}

async function init() {
  chrome?.addEventListener("mousedown", (e) => {
    if (e.button !== 0 || e.target.closest("button, a, input") || !invoke) return;
    invoke("start_lock_drag").catch(() => {});
  });

  hideBtn?.addEventListener("click", () => {
    invoke?.("hide_lock_window").catch(() => {});
  });

  document.addEventListener("keydown", (e) => {
    if (e.key === "Escape" && !document.querySelector(".dlg-backdrop")) {
      invoke?.("hide_lock_window").catch(() => {});
    }
  });

  togglePw.addEventListener("click", () => {
    setPwVisible(pwd.type === "password");
    pwd.focus();
  });

  pwd.addEventListener("input", (e) => {
    clearInvalid();
    drawBoxes();
    const added = !e.isComposing && !(e.inputType || "").startsWith("delete");
    if (completeAt && added && pwd.value.length === completeAt) void tryPassword();
  });
  document.addEventListener("selectionchange", () => settling || drawBoxes());
  pwd.addEventListener("select", () => settling || drawBoxes());
  pwd.addEventListener("keydown", updateCapsLock);
  pwd.addEventListener("keyup", updateCapsLock);
  pwd.addEventListener("focus", updateCapsLock);
  pwd.addEventListener("blur", (e) => {
    if (e.relatedTarget !== togglePw) capsHint.hidden = true;
  });

  form.addEventListener("submit", (e) => {
    e.preventDefault();
    void tryPassword();
  });

  bioBtn.addEventListener("click", () => {
    void tryBiometric();
  });

  resetBtn.addEventListener("click", async (e) => {
    e.preventDefault();
    if (!invoke) return;
    const ok = await Dlg.confirm(
      "Isso desconecta todas as contas deste aplicativo e remove o bloqueio. Você precisará vincular o WhatsApp novamente pelo QR Code. Suas conversas continuam no celular.",
      { title: "Redefinir o Zeph?", okLabel: "Redefinir", danger: true }
    );
    if (!ok) return;
    try {
      await invoke("reset_app_lock", { confirmed: true });
    } catch (err) {
      errEl.textContent = String(err);
    }
  });

  window.addEventListener("pagehide", stopThrottle);
  window.addEventListener("focus", () => focusPassword(false));
  document.addEventListener("visibilitychange", () => {
    if (!document.hidden) focusPassword(true);
  });

  drawBoxes();
  focusPassword(true);

  try {
    if (invoke) {
      const s = await invoke("get_lock_status");
      completeAt = s.auto_unlock ? s.password_len : 0;
      if (s.biometric_enabled) {
        bioText.textContent = s.biometric_label
          ? translate("Usar {0}", [s.biometric_label])
          : translate("Usar biometria");
        bioBtn.hidden = false;
      }
    }
  } catch {
    /* ignore */
  }
  focusPassword(false);
}

init();
