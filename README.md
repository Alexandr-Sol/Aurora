<p align="center">
  <a href="https://oxidized-labs.github.io/SteamOxide/"><b>Website</b></a> ·
  <a href="#faq"><b>FAQ</b></a> ·
  <a href="#benchmarks"><b>Benchmarks</b></a> ·
  <a href="#download"><b>Download</b></a> ·
  <a href="#status"><b>Status</b></a> ·
  <a href="CHANGELOG.md"><b>Changelog</b></a>
</p>

<p align="center">
  <a href="https://github.com/oxidized-labs/SteamOxide/releases/latest"><img alt="Release" src="https://img.shields.io/github/v/release/oxidized-labs/SteamOxide?style=flat-square&color=F07A4A"></a>
  <img alt="Linux" src="https://img.shields.io/badge/Linux-F07A4A?style=flat-square">
  <img alt="License: MIT" src="https://img.shields.io/badge/license-MIT-2FB36B?style=flat-square">
</p>

# SteamOxide

**A fast, lightweight native Steam client for Linux, written in Rust.**

No embedded Chromium, no fleet of `steamwebhelper` processes. SteamOxide draws your
Store, Library, Downloads, Friends & Chat, Workshop, Steam Families, Inventory,
Steam Cloud, Shift+Tab overlay, and Big Picture / Steam Deck UI natively on the
GPU with [egui](https://github.com/emilk/egui) in **one process**—idling at
**~150 MB of RAM** instead of **1.6 GB** and opening its first window in
**0.18 s**.

- **Built for Linux:** native Wayland and X11, per-game Proton selection,
  Vulkan Shift+Tab overlay, windowless Steam host, system tray and desktop
  notifications, plus native packages for Arch, Debian/Ubuntu, Fedora, and
  AppImage (SteamOS/Bazzite).
- **Big Picture & Steam Deck UI:** controller-first fullscreen interface with
  Quick Access menu (`steamoxide --bigpicture` or `steamoxide --steam-deck`).
- **Custom themes & Rhai plugins:** declarative theme support (with Native
  Adwaita and SteamOxide Desktop themes bundled out of the box) and sandboxed Rhai plugins.
- **Try without signing in:** run `steamoxide --demo` to explore the interface with
  sample data before ever entering your Steam account.

Forked from [Aurora](https://github.com/mollie2999/Aurora) (originally based on
[SteamInRust](https://github.com/madonchik123/SteamInRust) by madonchik123) and
maintained independently for Linux. Free, open source (MIT), and unofficial.

## FAQ

### Is SteamOxide safe to use with my Steam account?
Yes. SteamOxide signs in directly to Valve using the same Steam authentication
protocol as the official desktop client and the Steam Mobile app (password,
Steam Guard, or QR code). Your credentials stay on your own PC in private
user storage and are never sent anywhere except Steam. The entire codebase is
MIT-licensed with **zero telemetry**—outside of Steam, SteamOxide only contacts
GitHub for updates, an exchange-rate service when checking gift regions, and
optionally IsThereAnyDeal if you supply your own API key. You can also test
everything safely first with `steamoxide --demo` without signing in.

### Will SteamOxide get me banned in VAC, Easy Anti-Cheat, or BattlEye games?
SteamOxide does not modify games or inject into anti-cheat. By default on Linux,
SteamOxide launches games through the windowless Steam host using Valve's own
installed Steam engine; the first time you try an anti-cheat title on the
headless host, SteamOxide shows an explicit warning about potential launch
failures, kicks, or bans. Valve's official Steam client remains available
whenever you prefer to run anti-cheat titles through the standard Steam UI.

### Why do I still need Steam installed on Linux?
SteamOxide reuses your existing Steam installation on disk for **Proton**, shader
caches, and Valve's Steamworks/DRM engine via the windowless Steam host. You do
not need to launch or leave Valve's Chromium desktop interface running in the
background (which saves ~1.5 GB of RAM and ~27 processes).

### How is SteamOxide different from SteamInRust?
SteamOxide is a fork of [Aurora](https://github.com/mollie2999/Aurora), which
originally grew out of [SteamInRust](https://github.com/madonchik123/SteamInRust)
by madonchik123 into a Linux Steam client. On top of the
Rust/egui foundation, SteamOxide adds full Linux support (Wayland and X11),
per-game Proton launching, the windowless Steam host for native and SteamStub
DRM games, a Linux Vulkan Shift+Tab overlay, Big Picture & Steam Deck Game Mode,
Steam Families, Steam Input controller settings, live Steam Broadcast viewing,
a declarative theme engine, 4 UI languages, security hardening, and native
Linux packaging.

### Does SteamOxide bypass Steam DRM or let you play unowned games?
No. Ownership and DRM handling are strictly fail-closed: SteamStub DRM and
native games authenticate through Valve's own engine on your signed-in Steam
account.

## Every game launches

SteamOxide starts installed Steam games through the windowless Steam host by
default when SteamOxide is online and the host is available. The host uses your
installed Steam engine for Steamworks and ownership checks.

On Linux, games with both builds installed use the native build by default.
**Manage › Compatibility** switches a game to Proton or to a specific Proton
version.

The first time you try an anti-cheat game on the headless host, SteamOxide asks
you to acknowledge the risk of launch failures, kicks or bans. The official
Steam client is still available for games that need it. Compatible games can
also start when the host is unavailable.

## Benchmarks

**SteamOxide 1.0.0-rc4** against the official Steam client (build `1792618285`,
vanilla with mods unhooked), on the same PC and Steam account: AMD Ryzen 7
5700X, 16 GB RAM, NVIDIA GeForce RTX 5070, CachyOS with GNOME on Wayland.
Measured on **25 November 2026**. Every figure is the median of 3 runs after a
warm-up run:

| Metric | Steam | SteamOxide 1.0.0-rc4 | Difference |
| --- | ---: | ---: | ---: |
| Start → first window | 3.41 s | **0.18 s** | **19× faster** |
| Start → main window, signed in | 5.55 s | **2.18 s** | **2.5× faster** |
| Memory when idle (PSS, all processes) | 1,637 MB | **150 MB** | **10.9× less RAM** |
| CPU when idle | 14.1 % of a core (12.2–16.9 %) | **0.3 %** | **43× less CPU** |
| Running processes | 28 | **1** | **Single process** |
| Program size (excluding games/caches) | 2,217 MB | **63 MB** | **35× smaller** |

Both clients signed in automatically on launch. Idle memory is measured 45 s
after the main window opens; idle CPU is measured over the following 30 s.
Steam's program size excludes games, user data, caches, compatibility tools,
and mods. SteamOxide's size includes `steamoxide`, `steamhost`, the Linux Vulkan
overlay layer, and both Windows `steamclient` DLLs. SteamOxide still needs Steam
installed on disk on Linux for Proton and the Steam host.

Full methodology, script, and every individual run:
[docs/benchmarks-linux.md](docs/benchmarks-linux.md).

## Download

### Linux installer

On x86-64 Linux, run the installer from a terminal:

```sh
curl -fsSL https://raw.githubusercontent.com/oxidized-labs/SteamOxide/main/scripts/install.sh | bash
```

The installer needs `curl`, `jq` and `sha256sum`. It checks the package against
the release checksums, then opens `pacman` on Arch (including CachyOS and
EndeavourOS), `apt-get` on Debian or Ubuntu, or `dnf` on Fedora. Other systems
get a verified AppImage at `~/.local/bin/steamoxide-appimage` without `sudo`.

From a checkout, use `bash scripts/install.sh`. Set `STEAMOXIDE_VERSION` to install
a specific release tag, `STEAMOXIDE_FORMAT=appimage` to use the AppImage, or
`STEAMOXIDE_RELEASE_REPO=oxidized-labs/SteamOxide` to override the release repository explicitly.

Get the latest build from
[GitHub Releases](https://github.com/oxidized-labs/SteamOxide/releases/latest):

| File | Platform & install |
| --- | --- |
| `SteamOxide-<version>-x86_64.AppImage` | **Linux x86_64 (AppImage)** — portable for SteamOS, Bazzite, and immutable distros; supports [Gear Lever](https://mijorus.it/projects/gearlever/) & `.zsync` updates |
| `steamoxide-bin-<version>-1-x86_64.pkg.tar.zst` | **Arch Linux / CachyOS / EndeavourOS** — `sudo pacman -U ./steamoxide-bin-….pkg.tar.zst` (`PKGBUILD` also attached) |
| `steamoxide_<version>_amd64.deb` | **Debian, Ubuntu 22.04+, Linux Mint, Pop!_OS** — `sudo apt install ./steamoxide_…_amd64.deb` |
| `steamoxide-<version>-1.x86_64.rpm` | **Fedora, openSUSE, RHEL-based** — `sudo dnf install ./steamoxide-….rpm` |
| `SteamOxide-Linux-x86_64.tar.gz` | **Generic Linux x86_64** — unpack and run `./steamoxide` |
| `SteamOxide-<version>-x86_64.flatpak` | **Experimental Flatpak** — `flatpak install --user ./SteamOxide-….flatpak` (Flathub submission planned once ready) |

> **Note on Flatpak:** The experimental Flatpak keeps its own settings and
> library data. It bundles the `steamhost` helper, which needs access to Valve's
> Steam engine for the headless launch path. Use a native package or AppImage
> for the smoothest host Steam, Proton, and in-game overlay integration.

Store trailers on Linux need `ffmpeg`, and `libpulse` for sound.

## Status

SteamOxide's feature coverage compared with Valve's Steam desktop client on
Linux.

**0** unavailable · **0.25** limited support · **0.5** usable with major gaps ·
**0.75** most common workflows covered · **1** covers the workflows SteamOxide
targets for that feature. The table notes intentional exclusions, browser
handoffs, and Steam dependencies. Compatibility can vary by game, platform,
and package.

| Steam desktop feature | SteamOxide / 1 | Coverage and limits |
| --- | ---: | --- |
| Sign-in and accounts | 1 | Password, Steam Guard, QR sign-in, and saved accounts. Sensitive account changes open Steam's website. |
| Steam Families | 0.75 | Shared library, family creation, invites, and member management. Parental controls and purchase requests open Steam's website. |
| Offline mode and reconnecting | 0.75 | Cached library, offline launches for supported games, and automatic reconnect. Steam's handling of reported offline playtime is unconfirmed. |
| Library and collections | 0.75 | Search, filters, non-Steam shortcuts, synced static collections, and optional hiding of the What's new shelf. Steam's dynamic collections are read-only. |
| Downloads, installs, and storage | 1 | Queued and resumable downloads, drag reordering, scheduled updates, file verification, library moves, and backup and restore. Local network game transfers are outside SteamOxide's scope. |
| Store and purchases | 1 | Search, trailers, wishlist, Discovery Queue, Points Shop, and review writing. Payment is handled on Steam's website. |
| Friends and chat | 0.75 | Friends list, presence, invites, direct messages, and group text chats. Voice channels are visible in group chat, with no support for voice calls. |
| Community | 0.75 | Activity feed, profile editing, game hubs, guides, and discussion browsing. Some community actions still open Steam's website. |
| Workshop | 0.75 | Browse, subscribe, and download mods. Publishing support covers single-file uploads through the in-game API. |
| Inventory, trading, and Market | 0.5 | View inventory, check prices, list items, and send basic trade offers. The trade inbox and Market browsing open Steam's website. |
| Steam Cloud | 1 | Per-game sync, conflict resolution with local backups, and viewing and deleting remote saves. |
| Game launch and Proton | 1 | Native Linux launches and per-game Proton selection. The windowless Steam host is the default when available. Anti-cheat games show a first-launch warning. |
| In-game Steam features | 0.75 | Achievements, stats, lobbies, and other Steamworks features on supported routes. SteamOxide's own implementation lacks Steam Datagram Relay for modern multiplayer. |
| Steam Input | 0.5 | Controller testing, calibration, per-game overrides, community layouts, and binding editing. In-game support depends on the game and launch route. |
| Shift+Tab overlay | 1 | In-game rendering on supported Windows games and via a Vulkan layer on Linux, with a window fallback on some launch paths. Includes notes, screenshots, and an FPS counter. An in-game browser is outside SteamOxide's scope. |
| Desktop integration | 0.75 | Desktop notifications and tray menus on supported Linux desktops. |
| Settings, languages, and updates | 0.75 | English, French, Spanish, and Russian UI. Linux AppImage supports Gear Lever / `.zsync` updates. |
| Steam Broadcast | 0.25 | SteamOxide can watch live broadcasts on Linux. Hosting broadcasts is unavailable. |
| Big Picture | 0.75 | Fullscreen Library, Store, Downloads, Friends, text chat, and settings with controller and keyboard navigation. |
| Remote Play | 0 | No game streaming or Remote Play Together. |
| Game Recording | 0 | No gameplay clip recording. |

Open Big Picture with the monitor button, the app menu, the controller's
Guide button while SteamOxide is focused, or `steamoxide --bigpicture`. Use
`--bigpicture=window` to open it in a window.

To try SteamOxide's Deck interface on a desktop, use `steamoxide --steam-deck`
(full screen) or `steamoxide --steam-deck=window`. Press `F2` or click
**Quick Access** while Big Picture has focus. Press `Esc` to go back, `F1` for
the main menu, and `F11` to toggle fullscreen. The preview uses your normal
SteamOxide library and settings; it does not emulate Deck hardware, claim a SteamOS
session, or activate system-level controls.

See [Steamworks compatibility](docs/steam-compatibility.md) for in-game API
details and the [changelog](CHANGELOG.md) for release history.

## Build from source

Needs [Rust](https://rustup.rs). On Linux, install the libudev development package (`libudev-dev` on Debian and Ubuntu).

```sh
git clone https://github.com/oxidized-labs/SteamOxide.git
cd SteamOxide
cargo build --release -p steamoxide -p steamhost
target/release/steamoxide            # sign in with your account
target/release/steamoxide --demo     # sample data, no sign-in
```

## Credits

Forked from [Aurora](https://github.com/mollie2999/Aurora), originally built on
[SteamInRust](https://github.com/madonchik123/SteamInRust) by madonchik123. Fonts: [Geist](https://github.com/vercel/geist-font) and
[Inter](https://rsms.me/inter/) (OFL). Icons: [Phosphor](https://phosphoricons.com) (MIT).
Protocol definitions: [SteamDatabase/Protobufs](https://github.com/SteamDatabase/Protobufs).
Price history: [IsThereAnyDeal](https://isthereanydeal.com).

## License

[MIT](LICENSE). Unofficial. Not affiliated with Valve. Steam is a trademark of
Valve Corporation.
