<p align="center">
  <img src="src-tauri/icons/128x128.png" width="96" alt="Zeph icon">
</p>

# Zeph

**Zeph** is a lightweight, native desktop client for WhatsApp Web built with **Rust** and **Tauri v2**. It uses your operating system's native webview (WebView2 on Windows, WKWebView on macOS, WebKitGTK on Linux) instead of bundling Electron, keeping startup fast and memory overhead low.

![License: MIT](https://img.shields.io/github/license/UnnamedPeople-Chin/zeph)
![Platforms: Windows, macOS, Linux](https://img.shields.io/badge/platforms-Windows%20%7C%20macOS%20%7C%20Linux-06B6D4)
![Built with Rust + Tauri v2](https://img.shields.io/badge/built%20with-Rust%20%2B%20Tauri%20v2-0B1220)

> **Unofficial, independent project** — Zeph is not affiliated with, endorsed by, or sponsored by WhatsApp or Meta. It loads the official `web.whatsapp.com` interface inside a native system webview.

## Highlights

- **Multi-Account Isolation** — Run multiple WhatsApp accounts simultaneously with isolated sessions, unread counters, and `Ctrl+1`–`Ctrl+9` quick switching.
- **3 Navigation Styles (Instant Switch)** — Choose between **Minimal** (in-header controls), **Top Tabs**, or **Left Avatar Rail** in Settings without restarting.
- **In-App Quick-Peek Preview** — Preview received documents and archives (`DOCX`, `XLSX`, `PPTX`, `ZIP`, images, text/code, audio, video) directly in a sandboxed viewer without cluttering your Downloads folder.
- **App Lock & Privacy** — Optional Argon2id password or biometric lock (Windows Hello / Touch ID / Polkit), auto-lock on idle or hide-to-tray, privacy blur (`Ctrl+Shift+P`), and optional **private notifications while locked** (generic alert with sender and message hidden).
- **Native Desktop Integration** — System tray with unread badge, native OS notifications, custom notification sounds, Do Not Disturb schedule, persistent WebView2 storage, call pop-out window handling, and `whatsapp://` deep links (chats, group invites, and channels).
- **Drag & Drop + Batch ZIP Extraction** — Attach files seamlessly and optionally auto-extract multi-file WhatsApp ZIP downloads.
- **5 Interface Languages** — English, Indonesian, Portuguese (Brazil), Spanish, and Arabic (RTL).

## Building from Source

### Prerequisites
- [Rust](https://rustup.rs/) (1.90+)
- Node.js (for JS unit tests)
- Platform webview dependencies ([Tauri v2 prerequisites](https://v2.tauri.app/start/prerequisites/))

### Run Tests

```bash
# JS unit tests
node src-tauri/resources/bridge.test.mjs
node --test src-tauri/resources/notifications.test.mjs
node settings-ui/i18n.test.mjs
node settings-ui/panel.test.mjs

# Rust checks & unit tests
cargo fmt --manifest-path src-tauri/Cargo.toml --check
cargo clippy --manifest-path src-tauri/Cargo.toml --locked -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml --locked --lib
```

### Build Release

```bash
cargo tauri build
```

## Credits & License

Zeph is released under the [MIT License](LICENSE).

Originally forked from [whatRust](https://github.com/karem505/whatRust) by Karem (MIT License), and independently extended, redesigned, and maintained as **Zeph**.
