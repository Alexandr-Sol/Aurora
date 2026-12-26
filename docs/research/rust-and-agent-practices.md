# Rust and agent engineering practices for SteamOxide

Reviewed on 2026-12-20 against `oxidized-labs/SteamOxide` (`main` at `912e901`),
adapting the engineering harness proven in
[`binido/Otozane`](https://github.com/binido/Otozane) together with
harness-engineering practices for multi-developer AI-assisted Rust workspaces.

## Baseline measurements (2026-12-20)

| Metric | Observed on `main` (`912e901`) | Risk |
| --- | --- | --- |
| Workspace scope | 21 crates + 2 apps + `xtask` + vendored `egui` (`vendor/`) | High blast radius when AI agents edit across layers without documented boundaries. |
| Test execution in `ci.yml` | ~106 of ~750+ tests run on PRs (`client` 223, `desktop` 214, `local` 32, `themes` 31, `depot` 20, `video` 17, `plugins` 10, `steamhost` 7, `net` 4, `auth` 3 are skipped) | Over 85% of existing tests do not guard PRs. |
| Proton `steamclient` CI | Cross-compiled (64-bit and 32-bit MinGW) only on release tags, not on PRs (85 tests, 851 `unsafe` sites) | Proton regressions stay invisible until release day. |
| Formatting baseline | 9,145 `cargo fmt --all -- --check` diff hunks | Formatting noise hides logic changes and destabilizes agent diffs. |
| Compiler / lint gates | Floating `channel = "stable"`, no `[workspace.lints]`, no `clippy` or `fmt` in CI, no `cargo-deny` | Agents introduce warnings, lazy `.unwrap()`, silent `#[allow]`, or unvetted crates. |
| `unsafe` / FFI surface | ~2,000 `unsafe` occurrences and 109 `unsafe fn`s across `steamclient`, `vk_overlay`, `client`, `gl_overlay`, `steamhost`, `html_shim`, `themes`, `html_helper`, `video`, `desktop` | High UB / crash risk without `unsafe_op_in_unsafe_fn = "deny"` and FFI review checklists. |
| Branch protection | 0 GitHub rulesets on `main` | Direct pushes from humans or agents bypass CI completely. |
| Agent guidance | `AGENTS.md` was gitignored in `5883a3f`; no `ARCHITECTURE.md`, `DEVELOPMENT.md`, PR template, or project skills | Each agent session re-infers layout and forgets project invariants (`i18n`, anti-cheat, overlay exports). |

## Agreed engineering policy

1. **Independent fork.** `oxidized-labs/SteamOxide` is maintained independently of
   upstream `mollie2999/Aurora`, enabling one-time repository-wide formatting and
   strict workspace-wide CI enforcement.
2. **PR-only `main` with required green CI.** Both developers and their agents
   land work through squash-merged PRs guarded by a GitHub ruleset on `main`
   (required status checks, no blocking peer approval required so neither
   developer stalls the other).
3. **Single shared source of truth for agents.** `AGENTS.md` (imported by
   `CLAUDE.md` via `@AGENTS.md`) and `.agents/skills/` live in git; personal
   machine routines live in gitignored `AGENTS.local.md` and `CLAUDE.local.md`.
4. **Repository language.** All repository content — code, comments, tests,
   commits, PRs, docs, skills, and `BIG-PICTURE.md` — is written in English.
   Russian stays in `README.ru.md` and `crates/i18n/locales/ru.toml`.
5. **Compiler and architecture as the primary guardrail.** Enforce deterministic
   checks locally (`cargo xtask check`, `.githooks/pre-commit`) and in CI
   rather than relying on prompts alone.

## Four-wave rollout plan

Unrelated pre-existing issues (`Release Please` / `Website` workflow settings
and legacy Windows `apps/installer`) are kept out of this series so every wave
stays focused and cleanly revertible.

### Wave 1 — Documentation, agent skills, PR template, and CodeRabbit (this PR)

Zero Rust source changes and zero merge-conflict risk with active feature
branches:

- Remove `AGENTS.md` from `.gitignore`; ignore `AGENTS.local.md` and
  `CLAUDE.local.md`.
- Add `AGENTS.md`, `CLAUDE.md`, `ARCHITECTURE.md`, and `DEVELOPMENT.md`.
- Add three project skills under `.agents/skills/`:
  - `prepare-steamoxide-pr`
  - `review-steamoxide-native-ffi`
  - `verify-steamoxide`
- Add `.github/pull_request_template.md`.
- Harden `.coderabbit.yaml` with path-specific review rules for overlays/FFI,
  `steamclient`, `ui`/`desktop`/`i18n`, `client`/`depot`/`vdf`, and AI
  anti-patterns.
- Publish this roadmap (`docs/research/rust-and-agent-practices.md`) so both
  developers can align before Wave 2.

*Coordination checkpoint:* Before merging Wave 2, sync or merge any active local
branches (e.g. `fix/window-focus-stuck-pointer`, `release/local`) to avoid
formatting merge conflicts.

### Wave 2 — One-time repository formatting

One isolated, zero-logic-change PR:

- Run `cargo fmt --all` across the workspace.
- Record the formatting commit SHA in `.git-blame-ignore-revs` so `git blame`
  stays clean.

### Wave 3 — Mechanical Rust harness, `xtask`, local hooks, CI, and `main` ruleset

- Pin the exact Rust version with `clippy` and `rustfmt` components in
  `rust-toolchain.toml`.
- Add `[workspace.lints.rust] unsafe_op_in_unsafe_fn = "deny"` in `Cargo.toml`
  and wire `[lints] workspace = true` across workspace crates; add
  `[build] warnings = "deny"` in `.cargo/config.toml` (verifying compatibility
  with `vendor/`).
- Resolve existing compiler/clippy warnings and any failing tests in previously
  untested Linux crates.
- Extend `xtask` with:
  - `cargo xtask check` — single deterministic verification entrypoint matching CI
  - `cargo xtask arch` — automated `cargo metadata` crate-layer boundary test
    (e.g. blocking `ui`/`egui`/`eframe` imports in Layer 1 & 2 crates, and
    enforcing `gl_overlay` -> `vk_overlay` `default-features = false`)
  - `cargo xtask install-hooks` — configures `core.hooksPath = .githooks`
- Add `.githooks/pre-commit` + `scripts/pre-commit-cargo.sh` (runs `fmt`,
  `clippy`, and `bash -n scripts/install.sh` on staged Rust/shell changes with
  no external Python/`pre-commit` dependency).
- Add `deny.toml` and enable `cargo-deny` in CI.
- Upgrade `.github/workflows/ci.yml` to run on every PR:
  - `cargo fmt --all -- --check`
  - `cargo clippy --locked --workspace --exclude steamclient --exclude installer --all-targets -- -D warnings`
  - `cargo xtask arch`
  - `cargo test --locked --workspace --exclude steamclient --exclude installer`
  - Parallel MinGW cross-build job for `steamclient` (`x86_64-pc-windows-gnu`
    and `i686-pc-windows-gnu`)
  - `cargo-deny` check
  - Linux installer script tests (`bash -n` + `test_install.py`)
- Enable a GitHub ruleset on `main`: PR-only (squash-merge), required `PR checks`
  status check, no blocking human approval required.

### Wave 4 — Targeted property-based testing (`proptest`)

- Add `proptest` as a `dev-dependency` in `crates/vdf` and `crates/depot`.
- Add generative invariants for VDF/ACF round-trip and malformed-input
  resilience, and for depot chunk/manifest state transitions and priority
  handling.
- Tighten `clippy::unwrap_used` and `clippy::undocumented_unsafe_blocks`
  incrementally crate-by-crate once baseline tests and property suites are in
  place.
