# Changelog

All notable changes to Zeph. Each release's full notes are on the
[Releases page](https://github.com/UnnamedPeople-Chin/zeph/releases), and
Zeph shows them in **Settings → System → About Zeph** when an update is ready.

## Unreleased

## 1.5.0 — 2027-01-01

### Added

- **Sleep now and idle Settings unload.** **Settings → System** now has a
  **Sleep now** action to free memory from inactive accounts on demand, and the
  hidden Settings panel unloads automatically 30 seconds after closing.
- **Shared WebView2 profiles on Windows (Tauri 2.13.1).** New non-default
  accounts share the default WebView2 environment via `profile_identifier` to
  lower memory and process overhead, while keeping existing account sessions
  signed in.
- **Clearer Settings empty states and translation shortcuts.** Quick replies and
  Extensions now show helpful empty states, the reply count sits beside the
  section heading, and translation shortcuts list `Alt+T`, `Alt+S` and
  `Alt+Shift+T`. Thanks to [cxi09l](https://github.com/cxi09l).

### Changed

- **Remember the last Save As folder during a session.** Windows Save As and
  extract dialogs now reopen in the last folder you saved into during the
  current session instead of resetting to Downloads (changing your configured
  download folder in Settings clears it).
- **Lower idle memory and resource usage.** Tighter background throttling,
  resource cleanup across windows, and caching the What's New script with
  exponential backoff instead of a one-second poll loop. Thanks to
  [j-w-i](https://github.com/j-w-i).
- **Contributor review window.** `CONTRIBUTING.md` now notes that maintainers
  may finish remaining review edits after 24 hours so pull requests do not
  stall, keeping full author and changelog credit.

### Fixed

- **Windows Save As reliability.** Moving finished downloads from staging now
  retries briefly on transient Windows file locks (for example Defender scans)
  and reports a real save failure instead of false success when the destination
  folder refuses the file.
- **Windows notifications preserved after unlock.** Unlocking Zeph now removes
  only generic locked-screen placeholder toasts instead of clearing unread real
  notifications from Action Center on the next message. Thanks to
  [j-w-i](https://github.com/j-w-i).
- **Bounded notifications and downloads:** oldest tracked Windows notifications
  and downloads are now evicted deterministically, stale staging folders from
  crashed sessions are cleaned up on startup, and Windows reserved device names
  (`CON`, `PRN`, `AUX`, `NUL`, `COM1`–`9`, `LPT1`–`9`) are sanitized. Thanks to
  [rojhaturek](https://github.com/rojhaturek) and
  [j-w-i](https://github.com/j-w-i).
- **Quick-Peek previews:** vertical XLSX merges below the last text row are
  preserved, and CSV delimiter detection respects quoted multiline fields.
  Thanks to [rojhaturek](https://github.com/rojhaturek).
- **Quick replies polish:** the search bar displays a visible focus ring
  (including in forced-colours mode), and long unnamed reply titles break at
  word boundaries instead of mid-word. Thanks to [cxi09l](https://github.com/cxi09l).
- **Privacy blur panel:** the floating panel can be moved from the keyboard,
  uses logical padding for right-to-left languages, and stops rearming on every
  drag pixel. Thanks to [cxi09l](https://github.com/cxi09l).
- **Window cleanup and single-window Settings fallback:** opener cleanup entries
  are removed when windows close, the single-window Settings fallback opens the
  child webview reliably, and large-attachment notices are localized across all
  languages. Thanks to [j-w-i](https://github.com/j-w-i).
- **Accessibility, contrast and layout polish:** WCAG contrast, keyboard and
  layout refinements across Settings and the shell.

## 1.4.1 — 2026-12-27

### Added

- **WhatsApp links in Settings on Windows.** **Settings → System** now has a
  row to register Zeph for `whatsapp://` links and open Windows Default Apps
  when another app owns them.
- **About Zeph contributors list.** [Kartikey22196](https://github.com/Kartikey22196)
  and [laylatechie](https://github.com/laylatechie) join the contributors list
  in **Settings → System → About Zeph** after passing five merged pull requests.

### Changed

- **Calmer quick replies popup.** Typing `/` keeps the search field in place
  instead of jumping, trims the popup down to what you need, and aligns cleanly
  in right-to-left chats. Thanks to [laylatechie](https://github.com/laylatechie).
- **Account colour dot on Windows title bars.** Windows draws title-bar emoji
  without colour, so multi-account windows now show the account's colour as a
  dot on the small title-bar icon instead of a monochrome circle in the title
  text, while leaving the taskbar icon and macOS/Linux titles unchanged. Adding,
  removing or restoring accounts also refreshes open windows. Thanks to
  [laylatechie](https://github.com/laylatechie).

### Fixed

- **Spreadsheet previews:** underlined and struck-through cells now show their
  lines (only when all text in the cell has the line), named and indexed number
  format colours display properly, fraction formats render as fractions, and
  single-letter `A/P` time formats match Excel. Thanks to
  [Kartikey22196](https://github.com/Kartikey22196),
  [piyushkumarr16](https://github.com/piyushkumarr16),
  [PatrikPavlin](https://github.com/PatrikPavlin) and
  [OussamaBouali88](https://github.com/OussamaBouali88).
- **Markdown previews:** reference-style links open as links, indented code
  blocks render as code, HTML entities show as their characters, HTML comments
  stay hidden, and balanced parentheses in link targets and image addresses are
  kept intact. Thanks to [Kartikey22196](https://github.com/Kartikey22196),
  [osirisnasbre](https://github.com/osirisnasbre),
  [PatrikPavlin](https://github.com/PatrikPavlin),
  [Tejaa11](https://github.com/Tejaa11) and
  [Malekabokhatwa](https://github.com/Malekabokhatwa).
- **Rich Text (RTF) previews:** Arabic and Cyrillic documents decode using
  their declared charset, all caps, small caps, double strikethrough and every
  RTF underline style render properly, em and en spaces stay intact, and Unicode
  fallbacks (`\u` and `\bin`) no longer swallow text or leak control words.
  Thanks to [shiwng](https://github.com/shiwng),
  [Kartikey22196](https://github.com/Kartikey22196),
  [Sonike](https://github.com/Sonike) and
  [loaff123](https://github.com/loaff123).
- **Office and code previews:** named Office preset colours render in Quick-Peek,
  shell `${#name}` is no longer coloured as a comment, and shell comments start
  only at word boundaries. Thanks to
  [priyanshukumawat33374-oss](https://github.com/priyanshukumawat33374-oss),
  [OussamaBouali88](https://github.com/OussamaBouali88) and
  [shiwng](https://github.com/shiwng).

## 1.4.0 — 2026-12-25

### Added

- **Glass background.** A fifth choice in Settings → Look → Background: see-
  through surfaces over soft light in your accent color, for the account bar,
  menus, Settings, the lock screen and Zeph's panels, with a slider for its
  strength. WhatsApp's page gets a softer version of the light, and message
  bubbles stay solid so they are easy to read. Dark theme only.

### Fixed

- **Previews of damaged or unusual files.** One unreadable picture no longer
  hides all pictures in a Word document, PowerPoint lists with an unusual first
  number are numbered correctly, and a copy that can't be saved now says why.
- **Menus follow a dark system theme.** With the theme set to follow the system,
  or with WhatsApp's own colors, Zeph's menus could be hard to read.
- **Smaller fixes.** Closing Settings brings back the account picker you started
  with, a tab keeps the keyboard focus when the account bar updates, dragging
  tabs works in right-to-left languages, and Esc in the quick replies form
  closes only the form.
- **Unread badges when WhatsApp is in Arabic.** Counts written with Arabic or
  Persian digits were read as none; they now show on the account. Thanks to
  [laylatechie](https://github.com/laylatechie).
- **Long numbers in the spreadsheet preview.** A number of 16 digits, such as an
  ID or account number, could show a wrong last digit.
- **Number formats in the spreadsheet preview.** Formats without a leading zero
  dropped the whole part, so 12.50 showed as .50, and some negative numbers lost
  their minus sign. Thanks to [laylatechie](https://github.com/laylatechie).
- **Times with decimal seconds in the spreadsheet preview.** 1:23.7 could show
  as 01:24.7; it now shows the right second. Thanks to
  [laylatechie](https://github.com/laylatechie).
- **Text files in UTF-16.** Files without a byte order mark were garbled when
  they held accented letters, and a long UTF-8 file cut for the preview could
  end in a stray character. Thanks to [laylatechie](https://github.com/laylatechie).
- **Hidden text in Rich Text files** no longer shows in the preview. Thanks to
  [shiwng](https://github.com/shiwng).

### Changed

- **What's new in About Zeph has its own box.** Each part opens and closes, the
  download instructions are left out, and the people to thank are listed at the
  end.
- **Search in Settings finds more:** section headings, color and background
  choices, and AI services. The arrow keys move through the results.
- **More downloads offer a preview,** such as contacts (`.vcf`), calendar
  invites (`.ics`), subtitles (`.srt`, `.vtt`) and macro-enabled Office files.

## 1.3.0 — 2026-12-23

### Added

- **Quick replies:** save texts you send often in **Settings → System → Quick
  replies**, then type `/` in an empty message to pick one. Zeph fills in the
  text and never sends it for you.
- **Google Translate for translations:** choose it in **Settings → System →
  Translation and summaries**. It needs no key and usually answers fast, but it
  cannot summarize, the text goes to Google, and this free access is not
  official, so Google may refuse it.
- **Translate a message:** point at a message you received and press
  **Translate**, or Alt+T. It uses an AI service of your own: Ollama, which keeps
  messages on your computer, or Gemini, OpenAI, Groq, OpenRouter and the like with
  your API key. Off until you set it up in **Settings → System →
  Translation and summaries**, which explains how to get a key from each service
  and lists its models.
- **Translate what you write:** with text in the message box, **Translate into**
  (Alt+Shift+T) puts it in the language you choose. Ctrl+Z brings your text back,
  and nothing is sent until you send it.
- **Summarize a chat:** next to it, **Summarize from here** (Alt+S) sums up that
  message and the ones after it.
- **An extensions button in the account bar on Windows**, once extensions are
  on. It lists what is added, opens an extension's own page, and says so when it
  has none.
- **Chrome extensions, experimental and only on Windows**: turn them on in
  **Settings → System → Extensions** and add the folder of an extension that
  works on WhatsApp Web. Off by default, because an extension can read every
  chat. Extensions run on WhatsApp's pages only, never in Settings or on the
  lock screen.
- **Chat list width**: drag the line between the chat list and the open chat, or
  use the arrow keys on it. Double-click to go back to WhatsApp's width. All
  accounts share it.
- **Drag accounts into order** in the tabs and the side rail. `Esc` puts the
  account back.
- **Relaunch** in the tray menu, on every system. If Zeph was locked, it opens
  locked again.

### Changed

- **About Zeph** lists the maintainer and people with five merged pull requests.
  Everyone who contributes is credited here, with a link to their GitHub profile
  that opens from Zeph too.
- On Windows, the lock screen has its own browser profile instead of sharing the
  one of the main account.
- **Lock screen:** the password is typed into boxes, like a PIN, with letters
  still allowed. They turn red when it is wrong, and fill up as the lock opens
  when it is right. The boxes never show how long your password is.
- **The tray menu on Windows** now has Zeph's own look: account pictures, unread
  badges, and the four modes in one row, in your theme and accent. While Zeph is
  locked it shows no account names or counts.

### Fixed

- The space around an open **status** now has the colour of your theme instead
  of WhatsApp's grey.
- The number on the account button now counts unread chats in your **other**
  accounts. It used to repeat the count of the account you were looking at.
- On Windows, a file preview or call window that was open while Zeph locked no
  longer comes back blank after unlocking.
- **Blank account after a crash:** if the browser engine behind an account stops
  on Windows, Zeph now opens that account again by itself. Before, it stayed
  blank until Zeph was restarted. An account waking up from sleep also gets the
  right size.
- **Lock screen position:** it opens in the middle of the screen again, wherever
  it was dragged to before.

## 1.2.4 — 2026-12-23

### Fixed

- **Resetting from the lock screen** now signs out every account, as its message
  says. On Windows and macOS the main account stayed signed in, and Zeph could
  fail to open right after the reset.
- The logo in **About Zeph** shows again. It had been blank since 1.2.1.

## 1.2.3 — 2026-12-22

### Added

- **Settings in the macOS app menu**: Zeph → Settings…, or `Cmd+,`.

### Fixed

- On macOS and Linux, each account's window now has the account and settings
  buttons next to the chat list title, as on Windows. The old arrows button
  covered a WhatsApp icon and led nowhere with a single account.
- On macOS 13, Settings shows the account colours again and its cards no
  longer run past the right edge. Accounts now says that more than one account
  needs macOS 14, instead of offering a form that fails.

## 1.2.2 — 2026-12-22

### Fixed

- Previewing a spreadsheet with an unusual number format, such as `E+0`, no
  longer closes Zeph. Thanks to
  [yassersutojoyo](https://github.com/yassersutojoyo).
- WhatsApp links from your browser open in Zeph again when uninstalling another
  app removed them on Windows. Zeph now restores them when it starts, unless
  another app handles them.

## 1.2.1 — 2026-12-22

### Added

- **Unlock without pressing Enter**: Zeph opens as soon as your password is
  complete. Off by default, in Settings → Privacy. Turning it on asks for the
  password once, and Zeph stores only how many characters it has.
- Settings → Privacy opens the privacy blur options, which only a shortcut and
  a menu led to before.

### Changed

- What's new opens over your chats after an update, once they have loaded, not in Settings.
- The privacy blur panel has Zeph's look: icons, your accent and background,
  and all five languages. Drag it by its title to move it, or collapse it to
  its main switch, to see the chat behind it.
- Windows notifications show the chat's picture small in the last line, next to
  the account, instead of large before the message.

### Fixed

- Turning the privacy blur on or off does the same in every account. Before, an
  account could end up blurred while another was not.
- Esc closes the privacy blur panel without also reaching the chat behind it.
- Checking for updates works on a shared connection, such as a campus or office
  network, after GitHub's hourly limit is used up. It used to stop with
  "Network error: http status: 403".

## 1.2.0 — 2026-12-22

### Added

- **Icons on every setting**, in the menus and in search results, so you find
  things faster.
- **A mode menu in Zeph's own look** (Windows): each mode has an icon and says
  what it does, and the menu follows your accent and background. Work mode
  tells you when no account is marked as work yet.

### Changed

- Look, Alerts and Behavior in Settings are split into named groups.
- Settings search shows where each result is, for example System › Shortcuts.
- "Show the profile picker at startup" moved to Settings → Accounts, below
  "Account on startup".
- About Zeph lists the people who wrote code for Zeph itself, and credits
  whatRust, which Zeph is based on, in a line of its own.

### Fixed

- Unlocking Zeph opens the account you asked for, also when that account is in
  a window of its own.
- Unread badges, unseen status rings and a few links in WhatsApp now follow
  your accent color.
- Settings no longer shows Windows-only rows on macOS and Linux, and two
  settings that shared a name have their own.

## 1.1.0 — 2026-12-21

### Added

- **Backgrounds** in Settings → Look: Midnight, Abyss (deep-sea teal),
  Graphite (true black for OLED screens) and Pixel (indigo with a dot grid
  and square corners). They color the dark theme across Zeph, and WhatsApp
  too when its colors are set to "Match Zeph".
- **What's new** after every update: Zeph shows the new version's notes once,
  after the app lock is open.
- **Updates download by themselves** with the MSI and the .deb too. Zeph
  checks the file and waits for your one click, which asks for an
  administrator's permission.
- **App shortcuts** are listed in Settings → System → Shortcuts, and Ctrl+1 to
  Ctrl+9 (⌘ on a Mac) also switch accounts from the account bar.

### Changed

- The update panel carries Zeph's waves: they fill as an update downloads and
  flow while Zeph checks or installs. When you are up to date, it says
  whether updates arrive by themselves.

### Fixed

- Release notes on the About page scroll with the page, not in a box of
  their own.
- "Install updates automatically" shows as unavailable where it cannot act,
  instead of on.
- With the profile picker on and more than one account, Zeph no longer jumps
  to another account a few seconds after starting: the picker stays until you
  choose.

## 1.0.1 — 2026-12-21

### Added

- **Report a problem** in Settings → System. It copies a report with the
  version, system, WebView engine, account count, mode and the last 200 log
  lines. Profile paths, the user name, emails, WhatsApp ids and phone
  numbers are hidden first, and nothing is sent on its own: you check the
  text and paste it on GitHub or in a message.
- After a crash, Zeph offers to open that report the next time it starts.
- A bug report form on GitHub, with the version and system filled in when you
  open it from Zeph.

### Fixed

- Update notifications now point to Settings → System → About Zeph, where the
  updates live since the new Settings.

## 1.0.0 — 2026-12-21

First release of Zeph, a desktop client for WhatsApp Web built on Rust and
Tauri v2. It started as a fork of [whatRust](https://github.com/karem505/whatRust)
by Karem (MIT).

### Added

- New Settings: an overview page, search across every setting, and changes
  that save as you make them.
- Accent colours (Breeze, Ember, Iris, Moss) and logo styles, followed by the
  account bar, lock screen, preview window and optionally WhatsApp itself.
  Light and dark themes, and animations with a reduced-motion setting.
- A colour per account, shown on the avatar, window border and title.
- Focus, Work and Personal modes from the account bar or the tray.
- Quick-Peek previews for Word documents, slides and spreadsheets, with
  search, zoom and `Esc` to close.
- Any name above the chat list: WhatsApp, Zeph, or your own.

### Fixed

- `Esc` closes the preview window.
- The Zeph name above the chat list is no longer clipped.
- The taskbar icon follows the accent at once, and the account menu closes
  when expected.
- Flatpak: starting at login runs the right command.
