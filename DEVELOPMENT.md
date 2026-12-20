# Development

This guide covers setting up a Linux development environment for Aurora,
running focused and workspace-wide checks, isolating parallel AI agent sessions,
and cross-building the Proton `steamclient` DLLs.

## Prerequisites (Linux)

### Rust toolchain

Install `rustup` and let it pick up [rust-toolchain.toml](rust-toolchain.toml).
Ensure `clippy` and `rustfmt` components are installed:

```bash
rustup component add clippy rustfmt
```

### System packages

Ubuntu / Debian (matching [.github/workflows/ci.yml](.github/workflows/ci.yml)):

```bash
sudo apt-get update
sudo apt-get install -y --no-install-recommends \
  cmake ninja-build pkg-config libssl-dev libgtk-3-dev libxdo-dev \
  libayatana-appindicator3-dev libxkbcommon-dev libwayland-dev libudev-dev
```

Arch / CachyOS equivalent packages: `base-devel`, `cmake`, `ninja`, `pkgconf`,
`openssl`, `gtk3`, `xdotool`, `libayatana-appindicator`, `libxkbcommon`,
`wayland`, `systemd-libs`.

### Optional: MinGW for Proton `steamclient` DLLs

`steamclient` builds 64-bit and 32-bit Windows DLLs loaded by Proton games on
Linux. To cross-compile them locally:

- Ubuntu / Debian: `sudo apt-get install -y gcc-mingw-w64-x86-64 gcc-mingw-w64-i686`
- Arch / CachyOS: `mingw-w64-gcc`
- Rust targets:

```bash
rustup target add x86_64-pc-windows-gnu i686-pc-windows-gnu
```

## Building and testing

Run all commands from the repository root with `--locked` so dependency
resolution matches [Cargo.lock](Cargo.lock).

```bash
# Run the full Linux verification suite matching CI (fmt, arch, clippy, tests, installer)
cargo xtask check

# Install local git pre-commit hooks (.githooks/pre-commit)
cargo xtask install-hooks

# Build all Linux runtime artifacts
cargo build --locked -p aurora -p steamhost -p vk_overlay -p gl_overlay -p html_shim -p html_helper

# Fast check on a single crate while editing
cargo check --locked -p client

# Run focused tests
cargo test --locked -p vdf
cargo test --locked -p i18n

# Run all Linux workspace tests (steamclient and installer target Windows)
cargo test --locked --workspace --exclude steamclient --exclude installer

# Validate the Linux install script and its test suite
bash -n scripts/install.sh
python3 scripts/tests/test_install.py

# Cross-build both Proton steamclient DLLs (requires MinGW targets above)
cargo build --locked -p steamclient --target x86_64-pc-windows-gnu
cargo build --locked -p steamclient --target i686-pc-windows-gnu
```

### Git pre-commit hooks and blame history

Run `cargo xtask install-hooks` once per clone to point Git at `.githooks/`.
Before commits touching Rust or Cargo files, `.githooks/pre-commit` runs
`cargo fmt --all -- --check`, `cargo xtask arch`, and `cargo clippy` via
`scripts/pre-commit-cargo.sh` (which prepends `$CARGO_HOME/bin` so GUI Git
clients also find `cargo`).

To hide the one-time Wave 2 formatting commit from `git blame`, configure:

```bash
git config blame.ignoreRevsFile .git-blame-ignore-revs
```

## Running Aurora safely in `--demo` mode

Use `--demo --separate` with disposable XDG directories so testing never reads
or modifies your real Steam session, tokens, or settings:

```bash
TMP_XDG="$(mktemp -d)"
XDG_CONFIG_HOME="$TMP_XDG/config" \
XDG_DATA_HOME="$TMP_XDG/data" \
XDG_CACHE_HOME="$TMP_XDG/cache" \
  cargo run --locked -p aurora -- --demo --separate
```

You can jump directly to a specific page at startup for UI checks:

```bash
XDG_CONFIG_HOME="$TMP_XDG/config" \
XDG_DATA_HOME="$TMP_XDG/data" \
XDG_CACHE_HOME="$TMP_XDG/cache" \
  cargo run --locked -p aurora -- --demo --separate --page=store
```

Clean up `$TMP_XDG` after testing. Never commit live Steam tokens, account
configs, or private logs.

## Parallel development and AI agent isolation

When two developers or multiple AI agent sessions work concurrently:

1. **One `git worktree` per session.** Avoid running autonomous edits on your
   main checkout:

   ```bash
   git worktree add ../aurora-task-xyz -b feat/task-xyz
   ```

2. **Dedicated `CARGO_TARGET_DIR` per agent.** Prevent `Waiting for file lock on
   build directory` stalls between a human build and an agent build:

   ```bash
   export CARGO_TARGET_DIR="/tmp/aurora-target-agent-$USER"
   ```

3. **Machine-specific agent notes.** Shared project instructions live in
   [AGENTS.md](AGENTS.md) (imported by [CLAUDE.md](CLAUDE.md)). Put local-only
   routines (such as personal Arch `makepkg`/`pacman -U` helpers) in
   `AGENTS.local.md` or `CLAUDE.local.md`, both listed in
   [.gitignore](.gitignore).

## Translations (`i18n`)

- Route every user-visible string through `t!("English string")`.
- Add the Russian translation in `crates/i18n/locales/ru.toml` (and update
  `es.toml` / `fr.toml` when adding shared keys).
- Verify completeness with `cargo test --locked -p i18n`.

## Packaging and releases

Linux packages (Arch `.pkg.tar.zst`, `.deb`, `.rpm`, AppImage, Flatpak, tarball,
and `scripts/install.sh`) are built by [.github/workflows/release.yml](.github/workflows/release.yml)
and [.github/workflows/build.yml](.github/workflows/build.yml).

Release builds run on Ubuntu 22.04 and assert that all Linux ELF artifacts stay
at or below `GLIBC_2.35` so binaries run on Ubuntu 22.04, Mint 21, and Debian
12. Keep tag pushes and release publishing to explicitly requested release work.

## Commit and pull request workflow

- Follow Conventional Commits: `feat:`, `fix:`, `perf:`, `ui:`, `i18n:`,
  `docs:`, `chore:`, `ci:`, `refactor:`, `test:` (optional scope in
  parentheses, e.g. `fix(vk_overlay): ...`).
- All changes to `main` go through a squash-merged PR; the PR title becomes the
  changelog line.
- Fill out [.github/pull_request_template.md](.github/pull_request_template.md)
  with user impact, cause, regression/verification evidence, and any pending
  manual or hardware/Proton checks.
