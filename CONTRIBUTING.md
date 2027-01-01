# Contributing to Zeph

Thanks for wanting to help. Bug reports, ideas and pull requests are welcome,
in English or Indonesian.

## Before you start

- **Small fix?** Send the pull request straight away.
- **Taking an open issue?** Leave a comment there before you start, so nobody else does the same work. You don't have to wait for an answer. If someone has already claimed it, please pick another one. Once an issue is assigned to you, please open a pull request or post a progress update within 24 hours; if there is no activity after 24 hours, a maintainer may unassign the issue and take over the fix so open issues do not stall.
- **New feature, or a change to how Zeph looks or behaves?** Open an issue first and wait until we agree on it, so your work isn't wasted.
- **Security problem?** Don't open a public issue. Follow [SECURITY.md](SECURITY.md).

Zeph shows the real WhatsApp Web and leaves the messaging to you. Changes that
send messages on their own, message people in bulk, scrape chats or contacts, or
get around WhatsApp's limits are out of scope.

## Reporting a bug

Use the bug form. The steps to make it happen again, your Zeph version and your
system help the most. Add a screenshot or recording for anything visual, with
names, numbers and messages covered.

## Getting set up

The [README](README.md) lists what you need and how to build. To run Zeph while
you work on it:

```sh
cargo install tauri-cli --locked   # once
cargo tauri dev
```

Quit an installed Zeph first: only one copy runs at a time.

## Branches

Zeph uses a small version of Gitflow.

| Branch | What it holds | Starts from | Merges into |
| :-- | :-- | :-- | :-- |
| `main` | Released code only. Every release is a tag on it. | | |
| `develop` | Finished work for the next release. | | |
| `feat/<name>` | A new feature | `develop` | `develop` |
| `fix/<name>` | A bug fix | `develop` | `develop` |
| `docs/<name>`, `chore/<name>`, … | Anything else, named after its commit type | `develop` | `develop` |
| `release/<version>` | Version number, changelog and last fixes | `develop` | `main`, then `develop` |
| `hotfix/<name>` | An urgent fix for the released version | `main` | `main`, then `develop` |

Use short, lowercase names with hyphens, such as `fix/xlsx-number-format`.
Nobody pushes straight to `main` or `develop`, and nobody force-pushes them.

## Commits

Zeph follows [Conventional Commits](https://www.conventionalcommits.org):

```text
fix(preview): stop a spreadsheet number format from crashing Zeph

A format with an exponent but no digit before it made number() panic,
which closes the app in release builds. It now shows the plain number.
```

- **Types:** `feat`, `fix`, `docs`, `test`, `refactor`, `perf`, `build`, `ci`, `chore`, `release`.
- **Scope:** optional, the part you changed, such as `settings`, `lock`, `preview` or `updater`.
- **Subject:** in English, says what the commit does, no full stop, about 72 characters at most.
- **Body:** why the change is needed, when the subject does not make it obvious.
- One commit holds one logical change.

## Pull requests

1. Fork the repository and branch from `develop`.
2. Keep the change focused. Unrelated clean-up goes in its own pull request.
3. Add a test that fails without your change, where one is possible.
4. Run the checks below.
5. Open the pull request against `develop` and fill in the template: what problem it solves, and what you did to test it. Add screenshots for visible changes.

You own every line you send. AI tools are fine, but read the result, run it, and
be ready to explain it. Never report a check you didn't run as passed.

The checks must pass on Windows and Linux. macOS runs too, but can wait a long
time for a free machine, so it only has to pass before a release: if it fails
after the merge, fix it in a new pull request. The checks start on their own,
unless your GitHub account is new: then a maintainer has to start them for your
first pull request. Features and fixes are squash-merged, so the pull request
title becomes the commit subject: write it in the format above.

If a review requests changes and there is no update after 24 hours, a maintainer
may finish the remaining edits on your pull request branch (or in a follow-up
commit) so it can be merged without stalling. Your credit stays the same: you
remain the commit author and are named in the changelog and release notes.

## Credit

- **Your commits stay yours.** A squash merge keeps you as the author, and the maintainer shows as the one who merged it.
- **From your first merged pull request**, the changelog and the release notes name you, with a link to your GitHub profile. You don't need to edit `CHANGELOG.md`: the maintainer writes these entries together, once per release.
- **For an idea or a bug report** that leads to a change, its changelog entry thanks you, with a link to your GitHub profile and the issue. If you told us somewhere else, such as on social media or in a chat, we ask you before we write your name.
- **After five merged pull requests**, you also join the contributors list in **Settings → System → About Zeph**.

Tell us in the pull request or issue if you would rather not be named.

## Checks

With Node.js 22 or later and the stable Rust toolchain, from the repository root:

```sh
node --test "settings-ui/*.test.mjs" "src-tauri/resources/*.test.mjs"
cargo fmt --manifest-path src-tauri/Cargo.toml --check
cargo clippy --manifest-path src-tauri/Cargo.toml --locked -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml --locked --lib
```

Format only the code you touch. A reformat of other files hides the real change.

## Code conventions

- **Colours** in the interface come from the CSS variables in `settings-ui/style.css`, never fixed values, so every theme and accent keeps working.
- **Icons** are drawn in `settings-ui/icons.js` and used with `data-icon`. Don't add a second icon set.
- **Everything works with the keyboard**, and icon-only buttons have an accessible name.
- **Logs never contain** message text, contact names, phone numbers or passwords.
- **Prefer what is there.** A new dependency needs a reason in the pull request.

Easy to miss:

- **A new page test** also has to be listed in `.github/workflows/check.yml`.
- **A new Tauri command** has to be registered in `src-tauri/src/lib.rs` and `src-tauri/build.rs`, and allowed in `src-tauri/permissions/app.toml` and in the capability file of the page that calls it.
- **New interface text** is written in Portuguese, the source language, and translated in `settings-ui/i18n.js` or `src-tauri/src/i18n.rs`.
- **Never include** real chats, phone numbers or sign-in data in tests, screenshots or logs.

## Releases (maintainers)

Collect several changes in one release, unless a fix is urgent.

Versions follow [Semantic Versioning](https://semver.org): fixes raise the last number, features the middle one.

1. Branch `release/<version>` from `develop`. For an urgent fix, branch `hotfix/<name>` from `main` instead.
2. Set the version in `src-tauri/Cargo.toml`, `src-tauri/Cargo.lock`, `src-tauri/tauri.conf.json` and the Flatpak metainfo. Update `CHANGELOG.md` and add `docs/release-notes/v<version>.md`. Credit everyone whose merged pull request, idea or report is in the release here, not in a pull request of its own. List them in the release notes under `## Thanks` too: Zeph shows them in **About Zeph**.
3. Open a pull request to `main` and merge it with a merge commit once the checks pass, here on macOS too.
4. Tag that commit `v<version>` and push the tag. The release workflow builds every file and publishes the release.
5. Merge `main` back into `develop`.

## License

By contributing, you agree that your contributions are licensed under the MIT License (see [LICENSE](LICENSE)).
