# Project Constitution — PhitPup

Permanent project-wide rules and guardrails. Reference this file from task contracts via `spec.constitution`.

## Principles

- **Minimal, native, offline-first:** PhitPup must stay small, responsive, and dependable on Windows 10/11 without background bloat or unnecessary dependencies.
- **Behavior preservation by default:** Refactoring and cleanup commits must not change typing, layout-detection, or key-injection behavior unless an explicit bugfix/feature contract authorizes it.
- **Zero unverified claims:** Never report a build, lint, test, or end-to-end check as passing unless it was run after the final edit and its complete output was read.

## Architecture Guardrails

- **Core crate isolation (`crates/phitpup-core`):** Must have **zero external crate dependencies** (`[dependencies]` stays empty) and **zero OS calls** so it continues building cleanly for `wasm32-unknown-unknown` (`crates/phitpup-web`) and testing cross-platform.
- **Separate updater boundary:** Networking code lives strictly in `crates/phitpup-update` (`phitpup-update.exe`), never in `crates/phitpup` (`phitpup.exe`) or `crates/phitpup-core`.
- **Module size & cleanliness:** Newly split or created modules must stay concise (<= 500 lines per file where practical) and contain zero compiler/lint suppression attributes unless explicitly justified in writing and approved.

## Security / Privacy

- **Zero-network main app:** `phitpup.exe` must never open network connections, collect usage analytics, or transmit typed text.
- **30-character auto-learning cap (`MAX_LEARNED = 30`):** Text PhitPup saves automatically in `config.toml` (`learned_words`, `dismissed_words`, `accepted_words`, `auto_words`, `passed_words`, `own_words`, and auto-rejected entries) must never exceed 30 characters.
- **Input & focus safety:** Keep PhitPup completely off in password fields (`ES_PASSWORD` and UIA `IsPassword`), password managers, Windows credential prompts, Remote Desktop/VM viewers, and full-screen windows. Capture `Tab` and `Esc` only while the suggestion bubble/underline is actively visible.
- **Hardware scan codes on injected keys:** Every virtual key injected via `SendInput` (`crates/phitpup/src/inject.rs`) must carry its hardware scan code (with extended-key flag for `Insert`) so games and raw-input apps process erasures properly.
- **Public repo hygiene:** Never commit maintainer-local drafts, credentials, personal identifiers, or private task records to the public GPL-3.0 repository.

## Performance Budgets

- **Low-latency keyboard hook:** `WH_KEYBOARD_LL` must never block on UI Automation, file I/O, or slow computation; UIA queries stay off the hook thread.
- **Small native footprint:** Release profile keeps `opt-level = "z"`, LTO, single codegen unit, and stripped binary with external PDB symbols (`phitpup.pdb`).

## Verification Rules

- **Static & unit gates:** Every change must pass `cargo fmt --all --check`, `cargo clippy --release --workspace --all-targets -- -D warnings`, `cargo test --release --workspace`, `cargo check --release -p phitpup-web --target wasm32-unknown-unknown`, and `cargo machete` (when available). Always read the complete tool output (never pipe through `tail` before committing).
- **UI & rendering proof:** Structural refactors of custom-drawn UI (`window`, `bubble`) must prove visual equivalence (e.g., byte-identical `window_preview` BMP SHA-256 comparison).
- **Contract discipline:** Multi-file or medium/high-risk work requires a validated contract under `tasks/`, at least one `negative_control`, an independent blind verification (`VERDICT: ACCEPT`), and a retrospective before merging or tagging a release. Never tag or release before every Definition of Done check passes.
