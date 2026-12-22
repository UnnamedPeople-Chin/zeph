const invoke = window.__TAURI__?.core?.invoke;
const form = document.getElementById("unlock-form");
const pwField = document.getElementById("pw-field");
const pwd = document.getElementById("password");
const togglePw = document.getElementById("toggle-pw");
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
}

function triggerShake() {
  pwField.classList.remove("shake");
  void pwField.offsetWidth;
  pwField.classList.add("shake");
}

function markInvalid(message) {
  pwField.classList.add("invalid");
  triggerShake();
  if (message !== undefined) errEl.textContent = message;
}

function clearInvalid() {
  pwField.classList.remove("invalid", "shake");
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
    markInvalid("");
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
    if (!ok) {
      pwd.value = "";
      setPwVisible(false);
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
    if (!ok && !isThrottled()) {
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
    const added = !e.isComposing && !(e.inputType || "").startsWith("delete");
    if (completeAt && added && pwd.value.length === completeAt) void tryPassword();
  });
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
