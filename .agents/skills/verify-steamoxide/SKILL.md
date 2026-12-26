---
name: verify-steamoxide
description: Select and run SteamOxide verification for Steam protocol, VDF/depot, UI/themes, i18n, overlays/shims, Proton steamclient, or Linux installer changes before reporting coverage.
---

# Verify SteamOxide

1. Pick a focused test that distinguishes the intended behavior from the previous behavior and run it first (`cargo test --locked -p <crate> <test_name>`). Consult [DEVELOPMENT.md](../../../DEVELOPMENT.md) for setup and commands.
2. Select additional checks by the crates touched in the diff:
   - **UI, themes, strings (`apps/desktop`, `crates/ui`, `crates/themes`, `crates/i18n`, `crates/video`)**: run `cargo test --locked -p i18n` plus affected crate tests. For layout, theme, or navigation changes, launch `--demo --separate` with disposable `XDG_CONFIG_HOME`, `XDG_DATA_HOME`, and `XDG_CACHE_HOME` (and `--page=<name>` when targeting a page).
   - **Core logic and parsers (`vdf`, `model`, `depot`, `local`, `net`, `auth`, `store`, `plugins`, `client`)**: run focused unit and integration tests covering valid inputs, malformed inputs, and recovery paths (never rely on live Steam credentials in automated tests).
   - **Overlays, shims, and Proton (`vk_overlay`, `gl_overlay`, `steamhost`, `html_shim`, `html_helper`, `steamclient`)**: run `cargo build --locked -p steamoxide -p steamhost -p vk_overlay -p gl_overlay -p html_shim -p html_helper` and affected crate tests; when `steamclient` or shared `crates/steamclient/src/overlay/{wire,util}.rs` changed, also cross-build both `x86_64-pc-windows-gnu` and `i686-pc-windows-gnu` targets if MinGW is available.
   - **Installer and packaging (`scripts/install.sh`, `packaging/*`)**: run `bash -n scripts/install.sh && python3 scripts/tests/test_install.py`.
3. Run the Linux workspace test suite (`cargo test --locked --workspace --exclude steamclient --exclude installer`) before handing off multi-crate changes.
4. Report measured outcomes with the exact command, target/environment, and pass/fail count. Label any unexecuted check (missing MinGW toolchain, real Steam account, Proton game, or Wayland/X11 live overlay run) as `pending` rather than passing.
