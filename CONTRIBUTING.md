# Contributing to Zeph

Contributions, bug reports, and feature ideas are welcome.

## Development Workflow

1. Fork or branch from `main`.
2. Make focused, minimal changes with accompanying unit tests.
3. Verify locally before opening a pull request:
   - `node src-tauri/resources/bridge.test.mjs`
   - `node --test src-tauri/resources/notifications.test.mjs`
   - `node settings-ui/i18n.test.mjs`
   - `node settings-ui/panel.test.mjs`
   - `cargo fmt --manifest-path src-tauri/Cargo.toml --check`
   - `cargo clippy --manifest-path src-tauri/Cargo.toml --locked -- -D warnings`
   - `cargo test --manifest-path src-tauri/Cargo.toml --locked --lib`

## License

By contributing, you agree that your contributions will be licensed under the MIT License (see [LICENSE](LICENSE)).
