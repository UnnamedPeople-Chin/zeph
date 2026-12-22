# Contributing to Zeph

Bug reports, ideas and pull requests are welcome, in English or Indonesian.
For a large change, open an issue first so we can agree on the approach.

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
5. Open the pull request against `develop` and fill in the template. Add screenshots for visible changes.

The checks must pass on Windows, macOS and Linux. A maintainer has to start them
for your first pull request. Features and fixes are squash-merged, so the pull
request title becomes the commit subject: write it in the format above.

## Checks

With Node.js 22 or later and the stable Rust toolchain, from the repository root:

```sh
node --test "settings-ui/*.test.mjs" "src-tauri/resources/*.test.mjs"
cargo fmt --manifest-path src-tauri/Cargo.toml --check
cargo clippy --manifest-path src-tauri/Cargo.toml --locked -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml --locked --lib
```

Easy to miss:

- **A new page test** also has to be listed in `.github/workflows/check.yml`.
- **A new Tauri command** has to be registered in `src-tauri/src/lib.rs` and `src-tauri/build.rs`, and allowed in `src-tauri/permissions/app.toml` and in the capability file of the page that calls it.
- **New interface text** is written in Portuguese, the source language, and translated in `settings-ui/i18n.js` or `src-tauri/src/i18n.rs`.
- **Never include** real chats, phone numbers or sign-in data in tests, screenshots or logs.

## Releases (maintainers)

Versions follow [Semantic Versioning](https://semver.org): fixes raise the last number, features the middle one.

1. Branch `release/<version>` from `develop`. For an urgent fix, branch `hotfix/<name>` from `main` instead.
2. Set the version in `src-tauri/Cargo.toml`, `src-tauri/Cargo.lock`, `src-tauri/tauri.conf.json` and the Flatpak metainfo. Update `CHANGELOG.md` and add `docs/release-notes/v<version>.md`.
3. Open a pull request to `main` and merge it with a merge commit once the checks pass.
4. Tag that commit `v<version>` and push the tag. The release workflow builds every file and publishes the release.
5. Merge `main` back into `develop`.

## License

By contributing, you agree that your contributions are licensed under the MIT License (see [LICENSE](LICENSE)).
