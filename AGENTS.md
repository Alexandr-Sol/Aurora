# Aurora — Local Release Build & Install (Arch Linux)

When asked to build and install a local release from `release/local` (or to merge a branch and release locally):

## 1. Merge into `release/local`

1. Ensure all changes on the current feature branch are committed (`git status`).
2. Switch to `release/local` and merge the feature branch:
   ```bash
   git checkout release/local
   git merge --no-edit <feature-branch>
   ```
   *(Do not push to remote unless explicitly requested.)*

## 2. Build the Release Binary

Run the release build on `release/local`:

```bash
cargo build --release -p aurora
```

- Output binary: `target/release/aurora`.
- If changes also touched `steamhost`, `aurora-html-helper`, `libaurora_htmlsurface.so`, or `libVkLayer_aurora_overlay.so`, rebuild the corresponding workspace crates/binaries as well and copy them alongside `aurora` in step 3.

## 3. Package & Install via `pacman`

`target/package/arch/` holds the local Arch packaging staging directory (`PKGBUILD`, `src/Aurora-Linux-x86_64/`, and `Aurora-Linux-x86_64-<version>.tar.gz`).

1. Copy the freshly built binary into the staging directory, refresh the tarball, and build the `.pkg.tar.zst` package:
   ```bash
   cp target/release/aurora target/package/arch/src/Aurora-Linux-x86_64/aurora
   tar -C target/package/arch/src -czf target/package/arch/Aurora-Linux-x86_64-1.0.0-rc7.tar.gz Aurora-Linux-x86_64
   cd target/package/arch && makepkg -f --nodeps --noconfirm
   ```
   *(If `target/package/arch/` does not exist yet—for example after `cargo clean`—seed it from `packaging/arch/PKGBUILD` and `target/release/` artifacts using the layout in `.github/workflows/release.yml`.)*

2. Install the resulting package with `pacman`:
   ```bash
   sudo pacman -U --noconfirm target/package/arch/aurora-bin-1.0.0rc7-1-x86_64.pkg.tar.zst
   ```

## Sandbox Note

`cargo build` and `makepkg` run normally inside the sandbox; `git` write operations (if `.git` is read-only) and `sudo pacman -U` require running outside the sandbox.
