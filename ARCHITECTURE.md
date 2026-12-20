# Architecture

Aurora is a Linux-first native Steam client written in Rust. It replaces Steam's
browser-based UI with an `egui`/`eframe` desktop application while keeping game
downloads, Steam CM networking, local Steam library reading, Steamworks
compatibility, and in-game overlays modular across workspace crates.

## Workspace layout and dependency layers

The workspace has five layers. Lower layers must stay independent of higher
layers so protocol, download, and parsing code stays testable without a GUI or
display server.

### 1. Foundation (pure data, parsers, protobuf, i18n)

| Crate | Path | Responsibility |
| --- | --- | --- |
| `model` | `crates/model` | Shared domain types (`AppId`, `SteamId`, `Persona`, library/store models). |
| `vdf` | `crates/vdf` | Parser for Valve KeyValues (VDF / ACF) text files. |
| `proto` | `crates/proto` | Steam protobuf bindings generated at build time from `crates/proto/protos` via `prost-build` and `protox`. |
| `i18n` | `crates/i18n` | Localization macro `t!()` and locale tables (`crates/i18n/locales/*.toml`). English text is the lookup key. |

### 2. Steam networking, local state, content, and plugins (UI-free)

| Crate | Path | Responsibility |
| --- | --- | --- |
| `net` | `crates/net` | Steam CM directory lookup, WebSocket transport, message framing, and job correlation. |
| `auth` | `crates/auth` | Steam login flow: RSA password encryption, Steam Guard (email, mobile, QR approval), and refresh tokens. |
| `depot` | `crates/depot` | Steam CDN downloader: server selection, manifests, chunk decryption/decompression, and disk installs. |
| `local` | `crates/local` | Local Steam installation discovery: library folders, installed games, accounts, playtime, and Aurora config dirs. |
| `store` | `crates/store` | Native client for Steam Store public JSON endpoints without an embedded browser. |
| `plugins` | `crates/plugins` | Sandboxed user plugins (Rhai scripts) gated by declared permissions. |
| `client` | `crates/client` | High-level Steam session orchestration: login, presence, friends, owned library, Steam Cloud, game launching, and in-game overlay IPC (`client::ingame`). |

### 3. UI, theming, media, and extensions

| Crate | Path | Responsibility |
| --- | --- | --- |
| `ui` | `crates/ui` | Design system: theme tokens, presets, icons, and reusable `egui` widgets. |
| `themes` | `crates/themes` | Declarative UI tree + box-model theme engine, theme package importer, sandboxed Rhai visual hooks, and Linux native Adwaita helper (`--adwaita-helper`). |
| `video` | `crates/video` | Native trailer player: HLS/MP4 streaming, decoding, audio output, and `egui` widget. |
| `extensions` | `crates/extensions` | Internal extension API connecting `client`/`local`/`model` events and actions to `ui`. |

### 4. Native overlays, shims, and helpers (C ABI / FFI)

| Crate | Artifact | Responsibility |
| --- | --- | --- |
| `vk_overlay` | `libVkLayer_aurora_overlay.so` | Linux Vulkan implicit layer (`VK_ADD_IMPLICIT_LAYER_PATH` + `AURORA_VK_OVERLAY=1`). Runs in Linux userspace below Wine/Proton and Windows anti-cheat. |
| `gl_overlay` | `libaurora_gl_overlay.so` | Linux OpenGL/EGL `LD_PRELOAD` overlay intercepting `eglSwapBuffers*` and `glXSwapBuffers`. Depends on `vk_overlay` with `default-features = false` so `vk*` entrypoints are never exported into `LD_PRELOAD`. |
| `steamclient` | `steamclient64.dll`, `steamclient32.dll` | Replacement Steamworks DLL cross-compiled on Linux (`x86_64-pc-windows-gnu` and `i686-pc-windows-gnu`) for compatible Proton games without anti-cheat or Steam DRM. |
| `steamhost` | `steamhost` | Headless host for Valve's installed `steamclient.so` without `steamui` or `steamwebhelper` (`probe`, `client-test`, `login`, `serve`). |
| `html_shim` | `libaurora_htmlsurface.so` | Linux `LD_PRELOAD` shim completing `ISteamHTMLSurface::CreateBrowser` under `steamhost`. |
| `html_helper` | `aurora-html-helper` | On-demand interactive WebKitGTK helper (`dlopen`) for `ISteamHTMLSurface::LoadURL`, driven over a line-oriented stdin/stdout protocol (`LOAD`, `SIZE`, `CLOSE`). |

### 5. Applications, tooling, and vendored crates

| Path | Responsibility |
| --- | --- |
| `apps/desktop` (`aurora`) | Main desktop binary, Big Picture mode, Shift+Tab overlay host, system tray, single-instance `steam://` forwarding, and `--demo` mode. |
| `apps/installer` (`Aurora-Setup`) | Legacy Windows installer crate; excluded from Linux builds, tests, and releases. |
| `xtask` | Workspace automation written in Rust (`cargo xtask ...`). |
| `vendor/` | Patched `epaint`, `egui_glow`, and `eframe` 0.37.0 wired via `[patch.crates-io]` in [Cargo.toml](Cargo.toml). See [vendor/README.md](vendor/README.md). |

## Dependency rules

- Crates in Layer 1 (`model`, `vdf`, `proto`, `i18n`) do not depend on Layer 2 or Layer 3.
- Crates in Layer 2 (`net`, `auth`, `depot`, `local`, `store`, `plugins`, `client`) do not depend on `ui`, `themes`, `video`, `extensions`, `egui`, or `eframe`.
- `gl_overlay` imports shared wire/input/IPC modules from `vk_overlay` with `default-features = false` (`feature = "layer"` disabled) to prevent exporting Vulkan layer symbols into `LD_PRELOAD`.
- Shared wire definitions between `vk_overlay`, `gl_overlay`, and `steamclient` live in `crates/steamclient/src/overlay/` (`wire.rs`, `util.rs`) and are included via `#[path = ...]`. Change wire framing in lockstep across `client::ingame`, `apps/desktop/src/ingame.rs`, `vk_overlay`, `gl_overlay`, and `steamclient`.

## Runtime architecture and process boundaries

### Desktop app and single-instance routing

`apps/desktop/src/main.rs` handles four startup paths:

1. `--adwaita-helper`: runs the GTK4/libadwaita theme helper subprocess and exits.
2. Normal launch (without `--separate`): forwards `steam://` links, Big Picture requests, or window activation (`XDG_ACTIVATION_TOKEN`) to an already running instance, and applies any pending downloaded update before opening the UI.
3. `--separate`: bypasses single-instance forwarding and update application so a second copy can run for previews or testing.
4. `--demo` (optionally with `--page=<name> --arg=<arg>`): seeds offline sample data in `apps/desktop/src/demo.rs` so the UI can be exercised without signing into Steam.

### Game launch and Steam compatibility

`crates/client/src/launch.rs` selects how each game launches according to
[docs/steam-compatibility.md](docs/steam-compatibility.md):

1. **Windowless `steamhost`**: runs Valve's installed `steamclient.so` without `steamui`/`steamwebhelper`, optionally paired with `html_shim` + `html_helper`.
2. **Official Steam client**: mandatory fallback for anti-cheat games (VAC, EAC, BattlEye) unless the user explicitly acknowledges running through the host, or when forced in Linux settings.
3. **Aurora `steamclient` DLLs**: used only for compatible games without anti-cheat or Steam DRM.
4. **Plain launch**: compatible games needing no Steamworks bridge.

Never add code that bypasses, hooks, or alters anti-cheat systems. Payments and
checkout always stay on Steam's website.

### In-game overlay data flow

```text
Game process (Vulkan / OpenGL / Proton)
  └─ libVkLayer_aurora_overlay.so / libaurora_gl_overlay.so / steamclient DLL
       │  wire protocol (FromGame input & metrics <-> ToGame meshes & textures)
       ▼
Aurora desktop process (`apps/desktop/src/ingame.rs` + `client::ingame`)
  └─ Dedicated `egui::Context` running `apps/desktop/src/overlay.rs`
```

When an in-process graphics hook is unavailable (or when a game runs via the
official Steam client), Aurora falls back to an always-on-top overlay viewport.
The vendored `eframe` patches in [vendor/README.md](vendor/README.md) reduce
Wayland occluded redraw latency (`MISSED_REDRAW_TIMEOUT = 20 ms`), keep hidden
root viewports driving child overlay viewports, and clean up EGL surfaces before
Wayland surfaces are destroyed.

## On-disk data and configuration paths

Aurora keeps the legacy `ProjectDirs::from("dev", "SteamInRust", "SteamInRust")`
identifier (plus `ProjectDirs::from("", "", "aurora")` in `client::launch`
helper paths) so existing user settings carry over across upgrades:

- Config: `$XDG_CONFIG_HOME/SteamInRust/` (defaults to `~/.config/SteamInRust/`)
- Data: `$XDG_DATA_HOME/SteamInRust/` (defaults to `~/.local/share/SteamInRust/`)
- Cache: `$XDG_CACHE_HOME/SteamInRust/` (defaults to `~/.cache/SteamInRust/`)

Setting all three `XDG_*` variables to a temporary directory isolates test and
agent runs completely from a developer's real Steam account and settings.
