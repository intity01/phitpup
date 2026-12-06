# Contributing

Thank you for helping. ขอบคุณที่ช่วยกันครับ

## Reporting a wrong or missed fix

The most useful report is a word: what you typed, what PhitPup did, and what you expected.
Use **[New issue → Wrong or missed fix](../../issues/new/choose)**. Never paste a password or anything
private; a made-up word that shows the same problem is enough.

## Changing the code

1. Build with the Rust version in `rust-toolchain.toml` (MSVC toolchain). See [README](README.md#build).
2. Keep the rules that make PhitPup safe to run:
   - `phitpup.exe` has no networking code. Only `phitpup-update.exe` goes online, and only when asked.
   - `crates/phitpup-core` has no dependencies and no OS calls (it also builds for the website).
   - What you type is kept in memory only for the word in progress.
3. Every setting text is written in English in the code and translated in `crates/phitpup/src/i18n.rs`.
   Keep it short; a picture or a key is better than a sentence.
4. Before you open a pull request, all of these must pass:

   ```
   cargo fmt --all --check
   cargo clippy --release --workspace --all-targets -- -D warnings
   cargo test --release --workspace
   cargo check --release -p phitpup-web --target wasm32-unknown-unknown
   cargo machete
   ```

   A change to the settings window or the bubble needs a before and after picture
   (`cargo test --release -p phitpup window_preview -- --ignored` with `PHITPUP_PREVIEW_DIR` set).

By sending a pull request you agree that your change is released under the
[GNU GPL version 3](LICENSE), like the rest of PhitPup.
