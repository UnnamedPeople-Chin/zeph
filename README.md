<div align="center">
  <img src="src-tauri/icons/icon.png" width="124" alt="Zeph Logo" />

  <h1>Zeph</h1>
  <p><strong>WhatsApp Web desktop client built with Rust &amp; Tauri v2 — private, open source, and multi-account ready.</strong></p>

  <p>
    <a href="https://github.com/UnnamedPeople-Chin/zeph/releases"><img src="https://img.shields.io/github/v/release/UnnamedPeople-Chin/zeph?include_prereleases&label=Release&color=06B6D4&style=for-the-badge" alt="Release" /></a>
    <img src="https://img.shields.io/badge/Rust-1.90+-0B1220?style=for-the-badge&logo=rust&logoColor=white" alt="Rust" />
    <img src="https://img.shields.io/badge/Tauri-v2-06B6D4?style=for-the-badge&logo=tauri&logoColor=white" alt="Tauri v2" />
    <img src="https://img.shields.io/badge/Platforms-Windows%20%7C%20macOS%20%7C%20Linux-0E7490?style=for-the-badge" alt="Platforms" />
    <a href="LICENSE"><img src="https://img.shields.io/github/license/UnnamedPeople-Chin/zeph?style=for-the-badge&color=22D3EE" alt="MIT License" /></a>
  </p>

  <p>
    <a href="#-download">Download</a> •
    <a href="#-faq">FAQ</a> •
    <a href="#-visual-previews">Previews</a> •
    <a href="#-key-features">Key Features</a> •
    <a href="#-system-architecture--tech-stack">Architecture</a> •
    <a href="#-project-directory-structure">Structure</a> •
    <a href="#-getting-started--setup-guide">Build from source</a> •
    <a href="#-team--credits">Credits</a>
  </p>
</div>

https://github.com/user-attachments/assets/5776620a-e257-4a11-8a6d-b25ccd95594e

<p align="center"><sub>Zeph in one minute, with sound. The chats are sample data.</sub></p>

---

## 📌 Executive Summary

**Zeph** opens the official `web.whatsapp.com` inside your operating system's own webview (**WebView2** on Windows, **WKWebView** on macOS, **WebKitGTK** on Linux), with a **Rust + Tauri v2** core. It does not bundle a browser, so the Windows installers are under 4 MB. WhatsApp Web itself still needs memory, [as it does in a browser](#how-much-memory-does-zeph-use).

Zeph adds desktop-first capabilities that a browser tab cannot provide: isolated multi-account sessions with a color per account, one-click Focus, Work and Personal modes, instant switching between 3 navigation layouts, sandboxed in-app document/archive Quick-Peek, Argon2id/biometric app lock with private locked notifications, and native `whatsapp://` deep-link handling (including chats, group invites, and channels).

> **Disclaimer:** Zeph is an independent, unofficial open-source project and is not affiliated with, endorsed by, or sponsored by WhatsApp or Meta.

---

## ⬇️ Download

Get the file for your system from the **[latest release](https://github.com/UnnamedPeople-Chin/zeph/releases/latest)**, open it, and scan the QR code with your phone as you would on WhatsApp Web.

| System | File | Good to know |
| :--- | :--- | :--- |
| **Windows** | `…_x64-setup.exe` | Installs for your user only, **no administrator needed**. On a PC with an ARM chip, take `…_arm64-setup.exe`. |
| **Windows, for all users** | `…_x64_en-US.msi` | Needs an administrator. |
| **macOS** | `…_aarch64.dmg` (Apple Silicon) or `…_x64.dmg` (Intel) | See [macOS says it cannot open Zeph](#macos-says-it-cannot-open-zeph). |
| **Linux** | `.AppImage`, `.deb`, `.rpm` or `.flatpak` | Each one for x64 and ARM. |

On Windows you can also install via [WinGet](https://github.com/microsoft/winget-pkgs):

```powershell
winget install UnnamedPeople-Chin.Zeph
```

Zeph tells you when there is an update. To check a download yourself, compare it with `SHA256SUMS` in the same release.

---

## 🖼️ Visual Previews

<p align="center">
  <img src="docs/screenshots/demo.gif" width="900" alt="Zeph switching from a personal to a work account, turning on Focus mode, then changing the accent color to Iris and the background to Graphite" /><br />
  <sub><i>Switching accounts, Focus mode and a new look. The chats are made up.</i></sub>
</p>

<table>
  <tr>
    <td align="center" width="50%">
      <img src="docs/screenshots/settings-look.png" alt="Zeph Settings — Look" style="border-radius:10px;" /><br />
      <sub><i>Settings → Look: accent color, logo, theme and WhatsApp colors</i></sub>
    </td>
    <td align="center" width="50%">
      <img src="docs/screenshots/settings-accounts.png" alt="Zeph Settings — Accounts" style="border-radius:10px;" /><br />
      <sub><i>Settings → Accounts: a color per account and work accounts for Work mode</i></sub>
    </td>
  </tr>
  <tr>
    <td align="center" width="50%">
      <img src="docs/screenshots/profile-picker.png" alt="Zeph account picker" style="border-radius:10px;" /><br />
      <sub><i>Account picker with per-account colors, unread badges and the active mode</i></sub>
    </td>
    <td align="center" width="50%">
      <img src="docs/screenshots/lock-screen.png" alt="Zeph app lock screen" style="border-radius:10px;" /><br />
      <sub><i>App lock with an Argon2id password, Windows Hello optional</i></sub>
    </td>
  </tr>
  <tr>
    <td align="center" width="50%">
      <img src="docs/screenshots/preview-document.png" alt="Zeph Quick-Peek — Word document" style="border-radius:10px;" /><br />
      <sub><i>Quick-Peek: Word documents laid out page by page, with search and zoom</i></sub>
    </td>
    <td align="center" width="50%">
      <img src="docs/screenshots/preview-slides.png" alt="Zeph Quick-Peek — PowerPoint slides" style="border-radius:10px;" /><br />
      <sub><i>Quick-Peek: slides with shapes, images and tables where PowerPoint puts them</i></sub>
    </td>
  </tr>
</table>

---

## ✨ Key Features

### 🗂️ Multi-Account & Workspace Ergonomics
- **Isolated Multi-Account Sessions:** Run multiple WhatsApp numbers simultaneously with separate storage/cookies, per-account unread badges, custom account avatars, and `Ctrl+1`–`Ctrl+9` (`Cmd` on macOS) quick switching.
- **A Color per Account:** Pick one of six colors per account. The avatar, the window border and the title bar all show it, so you always know which number is open.
- **Focus, Work & Personal Modes:** One click in the account bar or the tray. *Focus* silences every account, *Work* lets only accounts marked as work notify and turns on the privacy blur and lock-on-hide, *Personal* keeps work accounts quiet.
- **Backgrounds & Accents:** Midnight, Abyss, Graphite (true black for OLED), Pixel or Glass (see-through, with adjustable strength), with one of four accent colors, across Zeph and WhatsApp's own page.
- **3 Instant Navigation Styles:** Switch live without restarting between **Minimal** (header controls), **Top Tabs**, and **Left Avatar Rail** in *Settings → Look*. Drag accounts into the order you want in the tabs and the sidebar.
- **Adjustable Chat List:** Drag the line beside the chat list to make it wider or narrower, in every account at once. Double-click to reset.
- **Idle Account Sleep:** Optionally unload inactive background accounts after 1–24 hours to reclaim RAM, automatically waking them on switch.

### 🔍 In-App Quick-Peek & File Handling
- **Sandboxed Quick-Peek Preview:** Inspect received `DOCX`, `XLSX`, `PPTX`, `ZIP`, images, text/code, audio, and video directly inside a dedicated local preview window without cluttering your Downloads folder.
- **Documents as Their Apps Show Them:** Word files on real pages with margins, tabs, tables, headers and page numbers; slides with shapes and images where PowerPoint puts them; spreadsheets with sticky headers and formatted dates, percentages and currencies. Search with `Ctrl+F`, zoom around the pointer with `Ctrl` + scroll.
- **Smart Transfer Guard & Batch ZIP Extraction:** Automatically skips Quick-Peek overlays while a file is uploading/downloading, and optionally extracts multi-file WhatsApp batch `.zip` downloads into a clean folder.
- **Custom Download Directory & Native Save Dialogs:** Choose a persistent default download folder with automatic fallback to system Downloads if unavailable.

### 🔒 Privacy, App Lock & Notifications
- **App Lock (Argon2id + Biometrics):** Protect your chats with a local password or OS biometrics (Windows Hello, Touch ID, Linux Polkit), with instant hide-to-tray on lock, idle auto-lock, and close-to-tray lock.
- **Private Notifications While Locked:** Opt-in mode that delivers a generic OS notification (*no sender name, avatar, or message preview*) while locked, and reveals the lock prompt instead of chat contents when clicked.
- **Privacy Blur & Do Not Disturb:** Toggle selective chat/contact blur with `Ctrl+Shift+P` (or a global hotkey), silence WhatsApp Web chimes, pick custom Windows toast sounds, and schedule quiet hours across midnight.

### 🖥️ Deep OS Integration
- **Quick Replies:** Save texts you send often in *Settings → System*, type `/` in an empty message and pick one. Zeph fills in the text; sending stays with you.
- **Translate and Summarize:** Point at a received message and press **Translate** (or `Alt+T`), or **Summarize from here** (`Alt+S`) for that message and everything after it. Before you send your own text, **Translate into** (`Alt+Shift+T`) puts it in another language. Runs on Ollama on your own computer, or on Gemini, OpenAI, Groq, OpenRouter and similar services with your API key. Google Translate is there too, without a key, for translating only. Off until you set it up.
- **Full `whatsapp://` Deep Links:** Open click-to-chat (`wa.me`, `whatsapp://send`), group invites (`chat.whatsapp.com`), and **WhatsApp Channels** (`whatsapp://channel/...`, `whatsapp.com/channel/...`) directly inside Zeph. On Windows, **Settings → System → WhatsApp links** shows which app opens them and lets you choose Zeph.
- **Reliable Calls & Persistent Storage:** Clean call pop-out window lifecycle (prevents zombie windows and UI hangs on close/reopen) and pre-granted WebView2 `PersistentStorage` so WhatsApp Web IndexedDB sessions stay logged in even under low disk space.
- **5 Built-in Languages:** English, Indonesian (`id`), Portuguese (`pt-BR`), Spanish (`es`), and Arabic (`ar` with full RTL layout).

---

## ❓ FAQ

#### Can I make voice and video calls?
On **Windows**, yes. If WhatsApp Web shows the call button for your account, it works in Zeph too; allow the microphone and the camera when asked. On **Linux**, no: its web engine has no support for calls yet. On **macOS** nobody has confirmed it yet, so [tell us](https://github.com/UnnamedPeople-Chin/zeph/issues) if you try.

#### Is there a portable version?
No. The `-setup.exe` file does not need an administrator, which covers most cases, and a portable copy could not update itself. If your company blocks apps it has not approved, a portable version would be blocked too: ask your IT team first.

#### Windows warns me when I install it. Is that normal?
Yes. The installer is not code-signed yet, so SmartScreen does not know it. If you downloaded it from this repository's releases, choose **More info → Run anyway**.

#### Where are Zeph's settings?

Click the gear next to the title of your chat list. The gear at the bottom left belongs to WhatsApp and opens WhatsApp's own settings. There are other ways too:

- **macOS:** **Zeph → Settings…** in the menu bar (`Cmd+,`), or right-click the Zeph icon at the top right of the screen.
- **Windows and Linux:** the menu of the tray icon.

#### Why does Zeph look different on my Mac or on Linux?

On Windows, one window holds every account. On macOS and Linux, each account opens in its own window at first, without the account bar the screenshots show. To get it, turn on **Settings → Accounts → Show all accounts in one window**, quit Zeph and open it again, then pick a bar in **Settings → Look**.

On a Mac this needs macOS 14 or newer, and so does using more than one account. On older versions Zeph works with a single account.

#### macOS says it cannot open Zeph
The app is not signed by Apple. Move it to Applications, then run this once in Terminal:

```bash
xattr -dr com.apple.quarantine /Applications/Zeph.app
```

#### Can I use Chrome extensions?
On Windows, as an experiment that is off by default. Turn it on in **Settings → System → Extensions**, choose the extension's folder (extracted from its ZIP) and restart Zeph. It has to be an extension that works on WhatsApp Web without a button in Chrome's toolbar, because Zeph has no such toolbar.

An extension can read all your chats, send them somewhere else and act in your name, so only add ones you trust. macOS and Linux use another browser engine, which cannot load them.

#### Can Zeph read my messages?
Zeph has no server of its own. Your chats go straight between your computer and WhatsApp, as in a browser. Apart from WhatsApp, Zeph only contacts GitHub to look for updates. If you set up **Translation and summaries** in Settings, the messages you choose to translate or summarize go to the service you picked; with Ollama they stay on your computer. An extension you add yourself has its own rules. A problem report is text that you read first and paste into GitHub yourself.

#### Could WhatsApp ban my account for using it?
Zeph opens WhatsApp's own web page and never sends messages by itself. An extension could, so avoid any that send in bulk or reply on their own. It is still an unofficial app, though, and WhatsApp alone decides about accounts, so nobody can promise you anything.

#### How many accounts can I use?
Zeph sets no limit. Each account counts as one linked device on its phone, and WhatsApp allows four of those per number.

#### Does my phone have to stay on?
No. WhatsApp only signs linked devices out when the phone has not been used for 14 days.

#### How much memory does Zeph use?
Expect several hundred MB. On one Windows 11 PC with two accounts open, Task Manager's number was mostly between 500 and 850 MB. In the highest measurement most of it was WhatsApp Web: Zeph's own process took 26 MB, and its bar and menus 88 MB. The number can drop to about 170 MB when the PC runs short of memory, because Windows then moves part of it to disk. That is not what Zeph needs while you use it. Yours depends on your chats, accounts and computer. To use less, turn on **Sleep unused accounts** in Settings. A sleeping account does not notify you until you open it again.

<details>
<summary><b>FAQ dalam Bahasa Indonesia</b></summary>

- **Bisa telepon dan video call?** Di Windows bisa, asal tombol teleponnya muncul di WhatsApp Web akun Anda. Izinkan mikrofon dan kamera saat diminta. Di Linux belum bisa. Di macOS belum ada yang memastikan.
- **Ada versi portable?** Belum ada. File `-setup.exe` tidak butuh akses administrator, sedangkan versi portable tidak bisa memperbarui diri. Kalau aplikasi diblokir oleh kebijakan kantor, minta izin ke tim IT dulu.
- **Kenapa Windows memberi peringatan saat instal?** Karena installer-nya belum ditandatangani secara digital. Kalau Anda mengunduhnya dari halaman rilis repositori ini, pilih **More info → Run anyway**.
- **Di mana pengaturan Zeph?** Klik ikon roda gigi di sebelah judul daftar chat. Roda gigi di kiri bawah itu milik WhatsApp. Di macOS bisa juga lewat menu **Zeph → Settings…** (`Cmd+,`), atau klik kanan ikon Zeph di kanan atas layar.
- **Kenapa tampilan di Mac atau Linux berbeda?** Awalnya tiap akun punya jendela sendiri. Nyalakan **Settings → Accounts → Show all accounts in one window**, tutup Zeph, lalu buka lagi. Di Mac, fitur ini dan multi akun butuh macOS 14 ke atas.
- **macOS tidak mau membuka Zeph?** Pindahkan ke Applications, lalu jalankan perintah `xattr` di atas sekali saja.
- **Apakah Zeph bisa membaca chat saya?** Zeph tidak punya server sendiri. Chat Anda langsung antara komputer dan WhatsApp, seperti di browser. Selain WhatsApp, Zeph hanya menghubungi GitHub untuk mengecek pembaruan. Kalau Anda menyalakan **Terjemahan dan ringkasan** di pengaturan, pesan yang Anda pilih untuk diterjemahkan atau diringkas dikirim ke layanan pilihan Anda; dengan Ollama pesannya tetap di komputer Anda. Ekstensi yang Anda tambahkan sendiri punya aturannya sendiri.
- **Bisa pakai ekstensi Chrome?** Bisa di Windows, masih eksperimental dan mati dari awal. Nyalakan di **Settings → System → Extensions**, pilih folder ekstensinya, lalu mulai ulang Zeph. Ekstensi bisa membaca semua chat Anda, jadi tambahkan hanya yang Anda percaya.
- **Bisa kena ban?** Zeph membuka halaman WhatsApp Web asli dan tidak pernah mengirim pesan sendiri. Tapi Zeph tetap aplikasi tidak resmi, dan keputusan soal akun ada di WhatsApp, jadi tidak ada yang bisa menjamin.
- **Bisa berapa akun?** Zeph tidak membatasi. Tiap akun dihitung sebagai satu perangkat tertaut, dan WhatsApp mengizinkan empat per nomor.
- **Apakah HP harus tetap menyala?** Tidak. WhatsApp hanya mengeluarkan perangkat tertaut kalau HP tidak dipakai selama 14 hari.
- **Makan RAM berapa?** Beberapa ratus MB. Di satu PC Windows 11 dengan dua akun terbuka, angka di Task Manager kebanyakan antara 500 dan 850 MB. Di pengukuran tertinggi, sebagian besar dipakai WhatsApp Web: proses Zeph sendiri 26 MB, ditambah 88 MB untuk bar dan menunya. Angkanya bisa turun sampai sekitar 170 MB kalau RAM PC sedang sesak, karena Windows memindahkan sebagian ke disk. Itu bukan kebutuhan Zeph saat dipakai. Hasil di komputer Anda tergantung chat dan jumlah akun. Supaya lebih hemat, nyalakan **Sleep unused accounts** di Settings. Akun yang tidur tidak memberi notifikasi sampai dibuka lagi.

</details>

---

## 🏗️ System Architecture & Tech Stack

```mermaid
graph TD
    A["OS Shell / Tray / Deep Links (whatsapp://)"] --> B["Zeph Core (Rust + Tauri v2)"]
    B --> C["Account Session Manager (sessions.rs)"]
    B --> D["App Lock & Biometrics (lock.rs / applock.rs)"]
    B --> E["Native Notification Router (notify.rs / aumid.rs)"]
    B --> F["Sandboxed File Previewer (preview.rs / archive.rs)"]

    C --> G["Native WebView (WebView2 / WKWebView / WebKitGTK)"]
    G <--> H["Injected Bridge & Integration Scripts (bridge.js / integration.js)"]
    H <--> I["Official WhatsApp Web (web.whatsapp.com)"]
    B --> J["Local Management UI (Settings / Shell / Lock / Preview)"]
```

| Layer | Technology | Purpose |
| :--- | :--- | :--- |
| **Core Runtime** | Rust 1.90+, Tauri v2 (`2.13.1`) | Native window/tray lifecycle, IPC ACL, single-instance, auto-updater |
| **Web Engine** | WebView2 (Win), WKWebView (macOS), WebKitGTK (Linux) | Renders official `web.whatsapp.com` without bundling Electron |
| **Local UI** | Vanilla HTML5, CSS3 (CSS Variables), ES Modules | Settings panel, Top/Rail shell bar, Acrylic Lock Screen, Quick-Peek viewer |
| **Security & Crypto** | `argon2` (Argon2id), Windows Hello / Touch ID / `zbus_polkit` | Local app-lock password hashing, biometric unlock, IPC origin guards |
| **Document & Archive Parsing** | `flate2`, `quick-xml`, `image` | Pure-Rust DOCX/XLSX/PPTX/ZIP parsing for sandboxed Quick-Peek |
| **OS Notifications & Networking** | `windows` / WinRT Toast, `notify-rust`, `ureq` (rustls + SOCKS5) | Native OS toasts, custom sounds, proxy support, SHA-256 verified updates |

---

## 📂 Project Directory Structure

```text
Zeph/
├── .github/workflows/          # CI release & Windows smoke-test workflows
├── settings-ui/                # Local Tauri webviews (zero-framework HTML/CSS/JS)
│   ├── index.html & main.js    # Settings panel & multi-account management
│   ├── shell.html & shell.js   # Top Tabs, Left Avatar Rail, and Profile Picker shell
│   ├── lock.html & lock.js     # Frameless Acrylic/vibrant App Lock screen
│   ├── preview.html & preview.js # Sandboxed in-app Quick-Peek document/media viewer
│   ├── i18n.js & *.test.mjs    # 5-language translations & Node behavioral test suites
│   └── style.css / lock.css    # Zeph electric-teal (#06B6D4) & dark/light themes
├── src-tauri/
│   ├── Cargo.toml & tauri.conf.json # Rust manifest, bundle config, identifier (com.jizdanyr.zeph)
│   ├── icons/                  # Zeph SVG, multi-size ICO, PNG, and tray icons
│   ├── resources/              # Injected page scripts (bridge.js, integration.js, privacy.js) & tests
│   ├── windows/installer.nsi   # Custom Windows NSIS installer template
│   └── src/
│       ├── lib.rs & main.rs    # App bootstrap, single-instance, idle lock watcher
│       ├── sessions.rs         # Multi-account single-window layout, top/rail nav, detach/attach
│       ├── window.rs           # Account webviews, WebView2 permissions, call pop-out lifecycle
│       ├── lock.rs & applock.rs # Lock state machine, hide-to-tray lock, Argon2id verification
│       ├── notify.rs & aumid.rs # Account/lock-aware native notifications & private locked alerts
│       ├── preview.rs & archive.rs # DOCX/XLSX/PPTX/ZIP parsers & Quick-Peek staging
│       ├── links.rs            # whatsapp://, wa.me, group invite, and channel deep-link router
│       └── updater.rs          # GitHub Releases updater with mandatory SHA-256 verification
├── LICENSE                     # MIT License (preserving original whatRust copyright + Zeph)
└── README.md                   # Project documentation
```

---

## 🚀 Getting Started & Setup Guide

### Prerequisites
- **Rust** `1.90+` via [rustup](https://rustup.rs/)
- **Node.js** `20+` (for running JS behavioral test suites)
- **Tauri v2 platform prerequisites** ([official guide](https://v2.tauri.app/start/prerequisites/)) — MSVC Build Tools + WebView2 on Windows, Xcode CLT on macOS, WebKitGTK 4.1 dev packages on Linux

### Step-by-Step Local Setup

```bash
# 1. Clone the repository
git clone https://github.com/UnnamedPeople-Chin/zeph.git
cd zeph

# 2. Run all JS unit & UI behavioral tests
node src-tauri/resources/bridge.test.mjs
node --test src-tauri/resources/notifications.test.mjs
node settings-ui/i18n.test.mjs
node settings-ui/panel.test.mjs
node settings-ui/notes.test.mjs

# 3. Run Rust formatting, linter, and unit tests
cargo fmt --manifest-path src-tauri/Cargo.toml --check
cargo clippy --manifest-path src-tauri/Cargo.toml --locked -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml --locked --lib

# 4. Build the optimized release binary (or installer bundle)
cargo tauri build --no-bundle -- --locked
# Or full installer bundle (NSIS / DMG / DEB / AppImage):
cargo tauri build -- --locked
```

---

## 🤝 Contributing

Bug reports, ideas and pull requests are welcome, in English or Indonesian. [CONTRIBUTING.md](CONTRIBUTING.md) explains the branches, commits and checks. Report security problems privately, as [SECURITY.md](SECURITY.md) describes.

---

## 👥 Team & Credits

<table>
  <tr>
    <td align="center">
      <a href="https://github.com/UnnamedPeople-Chin">
        <img src="https://github.com/UnnamedPeople-Chin.png?size=96" width="72" style="border-radius:50%" alt="JizdanYr" /><br />
        <sub><b>JizdanYr</b></sub>
      </a><br />
      <sub>Creator &amp; Maintainer of Zeph</sub>
    </td>
    <td align="center">
      <a href="https://github.com/karem505">
        <img src="https://github.com/karem505.png?size=96" width="72" style="border-radius:50%" alt="Karem" /><br />
        <sub><b>Karem</b></sub>
      </a><br />
      <sub>Original Author of <a href="https://github.com/karem505/whatRust">whatRust</a></sub>
    </td>
  </tr>
</table>

### Attribution & License
- **Zeph** is open-source software licensed under the [MIT License](LICENSE).
- Originally forked from [whatRust](https://github.com/karem505/whatRust) by **Karem** (MIT License), and independently redesigned, extended, and maintained as **Zeph**.
