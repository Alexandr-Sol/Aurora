# Aurora agent guide

## Repository language

Write all repository content in English: code, comments, tests, commit messages,
pull requests, documentation, skills, and `BIG-PICTURE.md`, regardless of the
conversation language. Keep Russian limited to [README.ru.md](README.ru.md) and
`crates/i18n/locales/ru.toml`.

## Project snapshot

Aurora (`aurora-adwaita/Aurora`) is an independent Linux-first native Steam
client written in Rust (forked from `mollie2999/Aurora` and maintained
separately). The default branch is `main`. Releases ship Linux x86_64 desktop
binaries (`aurora`, `steamhost`, `aurora-html-helper`), Linux overlays and shims
(`libVkLayer_aurora_overlay.so`, `libaurora_gl_overlay.so`,
`libaurora_htmlsurface.so`), and Windows `steamclient64.dll` /
`steamclient32.dll` cross-compiled on Linux for Proton games.

## Sources of truth

- User-facing features and install steps -> [README.md](README.md) ([Russian](README.ru.md))
- Local setup, system packages, `--demo` / `--separate`, worktree isolation, and MinGW `steamclient` builds -> [DEVELOPMENT.md](DEVELOPMENT.md)
- Crate map, dependency layers, runtime processes, overlays, Proton shims, and `vendor/` patches -> [ARCHITECTURE.md](ARCHITECTURE.md)
- Steamworks launch routes and anti-cheat rules -> [docs/steam-compatibility.md](docs/steam-compatibility.md)
- Declarative theme packages and sandboxed Rhai hooks -> [docs/THEMING.md](docs/THEMING.md)
- Vendored `egui` / `eframe` / `epaint` patches -> [vendor/README.md](vendor/README.md)
- PR title rules and translation basics -> [CONTRIBUTING.md](CONTRIBUTING.md)
- Engineering harness roadmap (Waves 1-4) -> [docs/research/rust-and-agent-practices.md](docs/research/rust-and-agent-practices.md)
- Current product status and sourced backlog -> [BIG-PICTURE.md](BIG-PICTURE.md)
- Workspace crates and resolved dependencies -> [Cargo.toml](Cargo.toml) and [Cargo.lock](Cargo.lock)

Put machine-specific personal workflows (such as local Arch `makepkg` scripts)
in gitignored `AGENTS.local.md` or `CLAUDE.local.md`.

## Architecture and dependency layers

| Layer | Crates | Boundary |
| --- | --- | --- |
| Foundation | `model`, `vdf`, `proto`, `i18n` | Pure data, parsers, protobuf bindings, and translations. Keep free of UI and network crates. |
| Steam & content | `net`, `auth`, `depot`, `local`, `store`, `plugins`, `client` | Steam CM networking, auth, CDN downloads, local library parsing, store JSON, Rhai plugins, and session orchestration. Keep free of `ui`, `egui`, and `eframe`. |
| UI & media | `ui`, `themes`, `video`, `extensions` | Design system, declarative theming, trailer playback, and extension API. |
| Native overlays & shims | `vk_overlay`, `gl_overlay`, `steamclient`, `steamhost`, `html_shim`, `html_helper` | C ABI / `LD_PRELOAD` / Vulkan layer / Proton DLLs / headless Steam host / WebKitGTK helper. Keep dependencies minimal and symbol exports explicit. |
| Apps & tooling | `apps/desktop` (`aurora`), `apps/installer` (legacy Windows setup), `xtask`, `vendor/` | Desktop executable, workspace chores, and patched `epaint`/`egui_glow`/`eframe`. |

Keep `gl_overlay` depending on `vk_overlay` with `default-features = false` so
Vulkan entrypoints (`vk*`) are never exported into `LD_PRELOAD`.

## Validation commands

Run from the repository root. Use [rust-toolchain.toml](rust-toolchain.toml) and
`--locked` so local checks match CI.

| Task | Command |
| --- | --- |
| Full local verification (matches CI) | `cargo xtask check` |
| Install local git pre-commit hooks | `cargo xtask install-hooks` |
| Architecture layer check | `cargo xtask arch` |
| Format check | `cargo fmt --all -- --check` |
| Lint (warnings denied) | `cargo clippy --locked --workspace --exclude steamclient --exclude installer --all-targets -- -D warnings` |
| Build Linux runtime targets | `cargo build --locked -p aurora -p steamhost -p vk_overlay -p gl_overlay -p html_shim -p html_helper` |
| Focused crate check | `cargo check --locked -p <crate>` |
| Focused crate tests | `cargo test --locked -p <crate>` |
| Translation coverage check | `cargo test --locked -p i18n` |
| Linux workspace tests | `cargo test --locked --workspace --exclude steamclient --exclude installer` |
| Installer script checks | `bash -n scripts/install.sh && python3 scripts/tests/test_install.py` |
| Cross-build Proton `steamclient` | `cargo build --locked -p steamclient --target x86_64-pc-windows-gnu && cargo build --locked -p steamclient --target i686-pc-windows-gnu` |

Run `cargo check --locked -p <crate>` after each batch of Rust edits, and run
`cargo xtask check` (plus `cargo test --locked -p i18n` when touching UI
strings) before handing off. Local builds deny compiler warnings via
`.cargo/config.toml` and `unsafe_op_in_unsafe_fn = "deny"` via `Cargo.toml`.

## Project skills

- Touching `vk_overlay`, `gl_overlay`, `steamclient`, `steamhost`, `html_shim`, `html_helper`, or any `unsafe`/FFI boundary -> read [Review Aurora native FFI](.agents/skills/review-aurora-native-ffi/SKILL.md) before declaring the diff ready.
- Choosing tests, `--demo` checks, `i18n` checks, or Proton/overlay validation -> read [Verify Aurora](.agents/skills/verify-aurora/SKILL.md) before reporting coverage.
- Opening or updating a pull request -> read [Prepare an Aurora PR](.agents/skills/prepare-aurora-pr/SKILL.md) and fill [.github/pull_request_template.md](.github/pull_request_template.md).

## Contracts and guardrails

- **Anti-cheat and payments.** Route games with VAC, EAC, or BattlEye through the official Steam client or acknowledged windowless host per [docs/steam-compatibility.md](docs/steam-compatibility.md). Keep all store purchases and checkout on Steam's website. Never add code that bypasses, hooks, or alters anti-cheat systems.
- **Translations.** Wrap every user-visible string in `t!("…")` with English as the key, add matching entries to `crates/i18n/locales/ru.toml` (and check other locale files), and verify with `cargo test --locked -p i18n`.
- **Errors and `unsafe`.** Return typed `Result` errors in library code instead of adding new `.unwrap()` or `.expect()` calls in non-test paths. Give every new or modified `unsafe` block a concise `// SAFETY:` comment stating the upheld invariant, pointer validity, lifetime, and thread condition. Avoid silencing warnings with bare `#[allow(...)]` without a specific reason.
- **Vendored `egui`.** Treat `vendor/` as high-blast-radius infrastructure. Keep edits narrowly scoped and update [vendor/README.md](vendor/README.md) whenever a vendored patch changes.
- **Disposable test state.** Aurora stores settings, cache, and auth data under `ProjectDirs::from("dev", "SteamInRust", "SteamInRust")`. Run manual or agent UI checks with disposable `XDG_CONFIG_HOME`, `XDG_DATA_HOME`, `XDG_CACHE_HOME`, and `cargo run --locked -p aurora -- --demo --separate`. Keep real Steam tokens, account configs, and private logs out of commits and fixtures.
- **Multi-agent isolation.** Run concurrent sessions in separate `git worktree` checkouts with a dedicated `CARGO_TARGET_DIR` so parallel builds do not contend on Cargo locks or clobber edits.

## Git and PR workflow

Use Conventional Commits (`feat:`, `fix:`, `perf:`, `ui:`, `i18n:`, `docs:`,
`chore:`, `ci:`, `refactor:`, `test:`). All changes to `main` go through a
squash-merged pull request whose title becomes the changelog entry. Update
affected tests and docs in the same PR. Keep tag pushes and release publishing
to explicitly requested release work.
