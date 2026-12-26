//! Native desktop preferences translated into egui theme tokens.
//!
//! Adwaita palettes use libadwaita's published CSS colors. Desktop settings are
//! read in a background worker; GTK is not initialized in the egui process.

use egui::Color32;
use serde::{Deserialize, Serialize};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};

pub use crate::adwaita::{NativeLibraryColors, NativeLibraryPalette};

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct NativeAppearance {
    pub dark: Option<bool>,
    pub accent: Option<Color32>,
    pub high_contrast: bool,
    pub library: Option<NativeLibraryPalette>,
    /// Visible window buttons `[minimize, maximize, close]` from desktop settings.
    pub window_buttons: Option<[bool; 3]>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NativeProvider {
    #[default]
    Adwaita,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NativeColorScheme {
    #[default]
    System,
    Dark,
    Light,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NativeAccent {
    #[default]
    System,
    Blue,
    Teal,
    Green,
    Yellow,
    Orange,
    Red,
    Pink,
    Purple,
    Slate,
}

impl NativeAccent {
    pub fn color(self) -> Option<Color32> {
        let rgb = match self {
            Self::System => return None,
            Self::Blue => 0x3584e4,
            Self::Teal => 0x2190a4,
            Self::Green => 0x3a944a,
            Self::Yellow => 0xc88800,
            Self::Orange => 0xed5b00,
            Self::Red => 0xe62d42,
            Self::Pink => 0xd56199,
            Self::Purple => 0x9141ac,
            Self::Slate => 0x6f8396,
        };
        Some(Color32::from_rgb(
            (rgb >> 16) as u8,
            (rgb >> 8) as u8,
            rgb as u8,
        ))
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct NativeThemeConfig {
    pub provider: NativeProvider,
    pub color_scheme: NativeColorScheme,
    pub accent: NativeAccent,
}

/// Option choices can change one native preference without resetting another.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct NativeThemeOverrides {
    pub color_scheme: Option<NativeColorScheme>,
    pub accent: Option<NativeAccent>,
}

impl NativeThemeOverrides {
    pub fn apply_to(self, config: &mut NativeThemeConfig) {
        if let Some(value) = self.color_scheme {
            config.color_scheme = value;
        }
        if let Some(value) = self.accent {
            config.accent = value;
        }
    }
}

impl NativeThemeConfig {
    pub fn resolve(self, appearance: NativeAppearance) -> ui::Theme {
        let dark = match self.color_scheme {
            NativeColorScheme::System => appearance.dark.unwrap_or(false),
            NativeColorScheme::Dark => true,
            NativeColorScheme::Light => false,
        };
        let mut theme = ui::Theme::adwaita(dark);
        if let Some(library) = appearance.library {
            let colors = if dark { library.dark } else { library.light };
            colors.apply_to(&mut theme);
        }
        let native_index = match self.accent {
            NativeAccent::System => None,
            NativeAccent::Blue => Some(0),
            NativeAccent::Teal => Some(1),
            NativeAccent::Green => Some(2),
            NativeAccent::Yellow => Some(3),
            NativeAccent::Orange => Some(4),
            NativeAccent::Red => Some(5),
            NativeAccent::Pink => Some(6),
            NativeAccent::Purple => Some(7),
            NativeAccent::Slate => Some(8),
        };
        let accent = appearance
            .library
            .map(|library| {
                native_index
                    .map(|index| library.accents[index][0])
                    .unwrap_or_else(|| {
                        if dark {
                            library.dark.accent
                        } else {
                            library.light.accent
                        }
                    })
            })
            .or_else(|| self.accent.color())
            .or_else(|| {
                (self.accent == NativeAccent::System)
                    .then_some(appearance.accent)
                    .flatten()
            })
            .unwrap_or_else(|| NativeAccent::Blue.color().unwrap());
        theme.accent = accent;
        theme.accent_2 = accent;
        theme.on_accent = Color32::WHITE;
        if let Some(library) = appearance.library {
            let colors = if dark { library.dark } else { library.light };
            let accent_text = library
                .accents
                .iter()
                .find(|colors| colors[0] == accent)
                .map(|colors| colors[if dark { 2 } else { 1 }])
                .unwrap_or(colors.accent_text);
            theme.native_metrics = Some(ui::native_style::NativeControlMetrics {
                min_height: library.button_min_height,
                padding: library.button_padding,
                view: colors.view,
                accent,
                accent_text,
                danger: colors.danger,
                danger_fill: colors.danger_fill,
            });
        }
        theme.window_buttons = appearance.window_buttons;
        if appearance.high_contrast {
            theme.text = if dark { Color32::WHITE } else { Color32::BLACK };
            theme.text_dim = theme.text;
            theme.text_faint = theme.text;
            theme.border = theme.text;
        }
        theme
    }
}

#[cfg(target_os = "linux")]
enum MonitorMsg {
    Changed,
    Exited(usize),
    Stop,
}

/// Watches GNOME's read-only GSettings values away from the rendering thread.
/// Uses `gsettings monitor` (event-driven, zero idle subprocess churn) when
/// GNOME schemas are present, and exits immediately on desktops without them.
/// Other platforms keep the manifest's portable Adwaita fallback.
pub struct NativeAppearanceWatcher {
    latest: Arc<Mutex<Option<NativeAppearance>>>,
    stop: Arc<AtomicBool>,
    artwork: Arc<Mutex<Option<Arc<ui::native_style::NativeControlArtwork>>>>,
    #[cfg(target_os = "linux")]
    wake_tx: std::sync::mpsc::Sender<MonitorMsg>,
    #[cfg(target_os = "linux")]
    children: Arc<Mutex<Vec<Option<std::process::Child>>>>,
    #[cfg(target_os = "linux")]
    worker: Option<std::thread::JoinHandle<()>>,
}

impl Default for NativeAppearanceWatcher {
    fn default() -> Self {
        Self::new()
    }
}

impl NativeAppearanceWatcher {
    pub fn new() -> Self {
        #[cfg(target_os = "linux")]
        let (wake_tx, wake_rx) = std::sync::mpsc::channel::<MonitorMsg>();
        #[cfg(target_os = "linux")]
        let children: Arc<Mutex<Vec<Option<std::process::Child>>>> =
            Arc::new(Mutex::new(Vec::new()));
        let latest = Arc::new(Mutex::new(None));
        let stop = Arc::new(AtomicBool::new(false));
        let artwork = Arc::new(Mutex::new(None));

        #[cfg(target_os = "linux")]
        let worker = {
            let latest = Arc::clone(&latest);
            let stop = Arc::clone(&stop);
            let artwork = Arc::clone(&artwork);
            let children = Arc::clone(&children);
            let tx = wake_tx.clone();
            std::thread::Builder::new()
                .name("steamoxide-native-theme".into())
                .spawn(move || {
                    watch_linux_appearance(latest, stop, artwork, children, tx, wake_rx);
                })
                .ok()
        };

        Self {
            latest,
            stop,
            artwork,
            #[cfg(target_os = "linux")]
            wake_tx,
            #[cfg(target_os = "linux")]
            children,
            #[cfg(target_os = "linux")]
            worker,
        }
    }

    /// Explicitly stop the background watcher and terminate/reap any `gsettings
    /// monitor` child processes before process exit.
    pub fn shutdown(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        #[cfg(target_os = "linux")]
        {
            let _ = self.wake_tx.send(MonitorMsg::Stop);
            if let Ok(mut list) = self.children.lock() {
                for slot in list.iter_mut() {
                    if let Some(mut c) = slot.take() {
                        let _ = c.kill();
                        let _ = c.wait();
                    }
                }
            }
            if let Some(handle) = self.worker.take() {
                let _ = handle.join();
            }
        }
    }

    pub fn latest(&self) -> Option<NativeAppearance> {
        self.latest.lock().ok().and_then(|value| *value)
    }

    pub fn latest_artwork(&self) -> Option<Arc<ui::native_style::NativeControlArtwork>> {
        self.artwork.lock().ok().and_then(|value| value.clone())
    }
}

#[cfg(target_os = "linux")]
type CssStamp = [Option<(Option<std::time::SystemTime>, u64)>; 2];

#[cfg(target_os = "linux")]
fn gtk4_config_dir() -> Option<std::path::PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(std::path::PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .filter(|v| !v.is_empty())
                .map(|h| std::path::PathBuf::from(h).join(".config"))
        })?;
    Some(base.join("gtk-4.0"))
}

#[cfg(target_os = "linux")]
fn gtk4_css_stamp(dir: Option<&std::path::Path>) -> CssStamp {
    let stat = |name: &str| {
        let m = std::fs::metadata(dir?.join(name)).ok()?;
        Some((m.modified().ok(), m.len()))
    };
    [stat("gtk.css"), stat("colors.css")]
}

#[cfg(target_os = "linux")]
fn poll_gsettings_once(desktop: &mut NativeAppearance, gtk_theme: &mut Option<String>) -> bool {
    let mut any = false;
    if let Some(raw) = read_setting("org.gnome.desktop.interface", "color-scheme") {
        any = true;
        if let Some(dark) = parse_color_scheme(&raw) {
            desktop.dark = Some(dark);
        }
    }
    if let Some(raw) = read_setting("org.gnome.desktop.interface", "accent-color") {
        any = true;
        if let Some(accent) = parse_accent(&raw) {
            desktop.accent = Some(accent);
        }
    }
    if let Some(raw) = read_setting("org.gnome.desktop.interface", "gtk-theme") {
        any = true;
        *gtk_theme = Some(raw);
    }
    if let Some(raw) = read_setting("org.gnome.desktop.a11y.interface", "high-contrast") {
        any = true;
        match raw.as_str() {
            "true" => desktop.high_contrast = true,
            "false" => desktop.high_contrast = false,
            _ => {}
        }
    }
    if let Some(raw) = read_setting("org.gnome.desktop.wm.preferences", "button-layout") {
        any = true;
        desktop.window_buttons = parse_button_layout(&raw);
    }
    any
}

#[cfg(target_os = "linux")]
fn refresh_native_state(
    desktop: &NativeAppearance,
    gtk_theme: &Option<String>,
    css_stamp: CssStamp,
    current: &mut NativeAppearance,
    previous_preferences: &mut Option<(
        Option<bool>,
        Option<Color32>,
        bool,
        Option<String>,
        CssStamp,
    )>,
    latest: &Arc<Mutex<Option<NativeAppearance>>>,
    artwork: &Arc<Mutex<Option<Arc<ui::native_style::NativeControlArtwork>>>>,
) {
    let preferences = (
        desktop.dark,
        desktop.accent,
        desktop.high_contrast,
        gtk_theme.clone(),
        css_stamp,
    );
    if *previous_preferences != Some(preferences.clone()) {
        *previous_preferences = Some(preferences);
        current.dark = desktop.dark;
        current.accent = desktop.accent;
        current.high_contrast = desktop.high_contrast;
        match query_native_helper() {
            Ok(native) => {
                tracing::info!(gtk = ?native.palette.gtk_version, libadwaita = ?native.palette.adwaita_version, "loaded native Adwaita styling");
                current.dark = Some(native.dark);
                current.high_contrast = native.high_contrast;
                current.accent = Some(native.accent);
                current.library = Some(native.palette);
                if let Ok(mut cached) = artwork.lock() {
                    *cached = native.artwork.map(Arc::new);
                }
            }
            Err(error) => {
                tracing::debug!(%error, "native Adwaita unavailable; using portable styling")
            }
        }
    }
    current.window_buttons = desktop.window_buttons;
    if let Ok(mut value) = latest.lock() {
        *value = Some(*current);
    }
}

#[cfg(target_os = "linux")]
fn watch_linux_appearance(
    latest: Arc<Mutex<Option<NativeAppearance>>>,
    stop: Arc<AtomicBool>,
    artwork: Arc<Mutex<Option<Arc<ui::native_style::NativeControlArtwork>>>>,
    children: Arc<Mutex<Vec<Option<std::process::Child>>>>,
    tx: std::sync::mpsc::Sender<MonitorMsg>,
    rx: std::sync::mpsc::Receiver<MonitorMsg>,
) {
    use std::io::{BufRead, BufReader};
    use std::process::{Command, Stdio};

    let mut current = NativeAppearance::default();
    let mut desktop = NativeAppearance::default();
    let mut gtk_theme = None;
    let css_dir = gtk4_config_dir();
    let mut previous_preferences = None;

    let has_gsettings = poll_gsettings_once(&mut desktop, &mut gtk_theme);
    let has_css_dir = css_dir.as_deref().is_some_and(|d| d.is_dir());
    refresh_native_state(
        &desktop,
        &gtk_theme,
        gtk4_css_stamp(css_dir.as_deref()),
        &mut current,
        &mut previous_preferences,
        &latest,
        &artwork,
    );
    if (!has_gsettings && !has_css_dir) || stop.load(Ordering::Relaxed) {
        // Non-GNOME desktop without `gsettings` or GTK4 CSS dir: keep the initial
        // snapshot and exit cleanly instead of polling forever.
        return;
    }

    // Event-driven monitoring via `gsettings monitor` (zero idle CPU or
    // subprocess churn). `shutdown()`/`Drop` kills children and sends `Stop`.
    let spawn_monitor =
        |schema: &'static str, tx: std::sync::mpsc::Sender<MonitorMsg>| -> Option<usize> {
            if stop.load(Ordering::Relaxed) {
                return None;
            }
            let mut child = Command::new("gsettings")
                .args(["monitor", schema])
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
                .ok()?;
            let stdout = child.stdout.take()?;
            let idx = {
                let mut list = children.lock().ok()?;
                if stop.load(Ordering::Relaxed) {
                    let _ = child.kill();
                    let _ = child.wait();
                    return None;
                }
                let idx = list.len();
                list.push(Some(child));
                idx
            };
            let stop_flag = Arc::clone(&stop);
            let _ = std::thread::Builder::new()
                .name("steamoxide-gsettings-mon".into())
                .spawn(move || {
                    let mut reader = BufReader::new(stdout);
                    let mut line = String::new();
                    while !stop_flag.load(Ordering::Relaxed) {
                        line.clear();
                        match reader.read_line(&mut line) {
                            Ok(0) | Err(_) => break,
                            Ok(_) => {
                                if line.starts_with("color-scheme:")
                                    || line.starts_with("accent-color:")
                                    || line.starts_with("gtk-theme:")
                                    || line.starts_with("high-contrast:")
                                    || line.starts_with("button-layout:")
                                {
                                    let _ = tx.send(MonitorMsg::Changed);
                                }
                            }
                        }
                    }
                    let _ = tx.send(MonitorMsg::Exited(idx));
                });
            Some(idx)
        };

    let mut alive_monitors = 0usize;
    let total_schemas = 3usize;
    if has_gsettings {
        if spawn_monitor("org.gnome.desktop.interface", tx.clone()).is_some() {
            alive_monitors += 1;
        }
        if spawn_monitor("org.gnome.desktop.a11y.interface", tx.clone()).is_some() {
            alive_monitors += 1;
        }
        if spawn_monitor("org.gnome.desktop.wm.preferences", tx.clone()).is_some() {
            alive_monitors += 1;
        }
    }
    drop(tx);

    // Reconcile once after monitors are subscribed so any change that happened
    // during startup (between the initial poll and monitor subscription) is caught.
    if !stop.load(Ordering::Relaxed) {
        if has_gsettings {
            poll_gsettings_once(&mut desktop, &mut gtk_theme);
        }
        refresh_native_state(
            &desktop,
            &gtk_theme,
            gtk4_css_stamp(css_dir.as_deref()),
            &mut current,
            &mut previous_preferences,
            &latest,
            &artwork,
        );
    }

    // Watch `gsettings` events and check GTK4 CSS file stamps every 2s so
    // wallpaper-driven theme rewrites apply live without restarting.
    const GSETTINGS_FALLBACK_INTERVAL: std::time::Duration = std::time::Duration::from_secs(10);
    let mut last_gsettings_poll = std::time::Instant::now();
    while !stop.load(Ordering::Relaxed) {
        let timeout = if has_css_dir {
            std::time::Duration::from_secs(2)
        } else if alive_monitors >= total_schemas {
            std::time::Duration::from_secs(3600)
        } else {
            std::time::Duration::from_secs(10)
        };
        let msg = if !has_css_dir && alive_monitors >= total_schemas {
            match rx.recv() {
                Ok(m) => Some(m),
                Err(_) => break,
            }
        } else {
            match rx.recv_timeout(timeout) {
                Ok(m) => Some(m),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => None,
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) if !has_css_dir => break,
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                    std::thread::sleep(timeout);
                    None
                }
            }
        };
        if stop.load(Ordering::Relaxed) {
            break;
        }
        let mut should_poll_gsettings = false;
        match msg {
            Some(MonitorMsg::Stop) => break,
            Some(MonitorMsg::Exited(idx)) => {
                if let Ok(mut list) = children.lock() {
                    if let Some(slot) = list.get_mut(idx) {
                        if let Some(mut c) = slot.take() {
                            let _ = c.wait();
                            alive_monitors = alive_monitors.saturating_sub(1);
                        }
                    }
                }
            }
            Some(MonitorMsg::Changed) | None => {
                should_poll_gsettings = msg.is_some();
                let mut should_stop = false;
                while let Ok(extra) = rx.try_recv() {
                    match extra {
                        MonitorMsg::Stop => should_stop = true,
                        MonitorMsg::Exited(idx) => {
                            if let Ok(mut list) = children.lock() {
                                if let Some(slot) = list.get_mut(idx) {
                                    if let Some(mut c) = slot.take() {
                                        let _ = c.wait();
                                        alive_monitors = alive_monitors.saturating_sub(1);
                                    }
                                }
                            }
                        }
                        MonitorMsg::Changed => should_poll_gsettings = true,
                    }
                }
                if should_stop || stop.load(Ordering::Relaxed) {
                    break;
                }
            }
        }
        if has_gsettings
            && (should_poll_gsettings
                || (alive_monitors < total_schemas
                    && last_gsettings_poll.elapsed() >= GSETTINGS_FALLBACK_INTERVAL))
        {
            poll_gsettings_once(&mut desktop, &mut gtk_theme);
            last_gsettings_poll = std::time::Instant::now();
        }
        refresh_native_state(
            &desktop,
            &gtk_theme,
            gtk4_css_stamp(css_dir.as_deref()),
            &mut current,
            &mut previous_preferences,
            &latest,
            &artwork,
        );
    }

    if let Ok(mut list) = children.lock() {
        for slot in list.iter_mut() {
            if let Some(mut c) = slot.take() {
                let _ = c.kill();
                let _ = c.wait();
            }
        }
    }
}

#[cfg(target_os = "linux")]
fn query_native_helper() -> Result<crate::adwaita::NativeLibrarySnapshot, String> {
    use std::io::Read;
    use std::process::{Command, Stdio};
    use std::sync::mpsc;
    let started = std::time::Instant::now();
    let executable = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut child = Command::new(executable)
        .arg("--adwaita-helper")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    let output = child.stdout.take().ok_or("missing helper output")?;
    let (sender, receiver) = mpsc::sync_channel(1);
    // Drain concurrently: the artwork payload is larger than an OS pipe buffer.
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let result = output
            .take(2 * 1024 * 1024 + 1)
            .read_to_end(&mut bytes)
            .map(|_| bytes);
        let _ = sender.send(result);
    });
    let result = receiver.recv_timeout(std::time::Duration::from_secs(2));
    let bytes = match result {
        Ok(Ok(bytes)) => bytes,
        _ => {
            let _ = child.kill();
            let _ = child.wait();
            return Err("native helper output failed or timed out".into());
        }
    };
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if started.elapsed() < std::time::Duration::from_secs(2) => {
                std::thread::sleep(std::time::Duration::from_millis(5))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("native helper failed or timed out".into());
            }
        }
    };
    if !status.success() {
        return Err("native helper failed".into());
    }
    crate::adwaita::parse_helper_output(&bytes)
}

impl Drop for NativeAppearanceWatcher {
    fn drop(&mut self) {
        self.shutdown();
    }
}

#[cfg(target_os = "linux")]
fn read_setting(schema: &str, key: &str) -> Option<String> {
    use std::io::Read;
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};
    let mut child = Command::new("gsettings")
        .args(["get", schema, key])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                if !status.success() {
                    return None;
                }
                let mut raw = String::new();
                child
                    .stdout
                    .take()?
                    .take(4096)
                    .read_to_string(&mut raw)
                    .ok()?;
                return Some(raw.trim().to_owned());
            }
            Ok(None) if started.elapsed() < Duration::from_millis(250) => {
                std::thread::sleep(Duration::from_millis(10));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

#[cfg(any(target_os = "linux", test))]
fn parse_color_scheme(raw: &str) -> Option<bool> {
    match raw.trim().trim_matches('\'') {
        "prefer-dark" => Some(true),
        "prefer-light" | "default" => Some(false),
        _ => None,
    }
}

#[cfg(any(target_os = "linux", test))]
fn parse_accent(raw: &str) -> Option<Color32> {
    let accent: NativeAccent = serde_json::from_value(serde_json::Value::String(
        raw.trim().trim_matches('\'').into(),
    ))
    .ok()?;
    accent.color()
}

#[cfg(any(target_os = "linux", test))]
fn parse_button_layout(raw: &str) -> Option<[bool; 3]> {
    let layout = raw.trim().trim_matches('\'');
    if layout.is_empty() {
        return None;
    }
    let mut flags = [false; 3];
    for token in layout.split([':', ',']).map(str::trim) {
        match token {
            "minimize" => flags[0] = true,
            "maximize" => flags[1] = true,
            "close" => flags[2] = true,
            _ => {}
        }
    }
    Some(flags)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gsettings_values_reject_unknown_values_instead_of_inventing_preferences() {
        assert_eq!(parse_color_scheme("'prefer-light'"), Some(false));
        assert_eq!(parse_color_scheme("'prefer-dark'"), Some(true));
        assert_eq!(parse_color_scheme("'default'"), Some(false));
        assert_eq!(
            parse_button_layout("'appmenu:close'"),
            Some([false, false, true])
        );
        assert_eq!(
            parse_button_layout("':minimize,maximize,close'"),
            Some([true, true, true])
        );
        assert_eq!(
            parse_button_layout("':minimize,close'"),
            Some([true, false, true])
        );
        assert_eq!(parse_button_layout("''"), None);
        assert_eq!(parse_color_scheme("'future-scheme'"), None);
        assert_eq!(
            parse_accent("'purple'"),
            Some(Color32::from_rgb(0x91, 0x41, 0xac))
        );
        assert_eq!(parse_accent("'unknown'"), None);
    }

    #[test]
    fn system_accent_prefers_library_css_accent_while_explicit_uses_enum() {
        let css_accent = Color32::from_rgb(0x45, 0x99, 0x77);
        let red_enum = Color32::from_rgb(0xe6, 0x2d, 0x42);
        let slate_portal = Color32::from_rgb(0x6f, 0x83, 0x96);
        let colors = NativeLibraryColors {
            bg: Color32::BLACK,
            chrome: Color32::BLACK,
            surface: Color32::BLACK,
            surface_hover: Color32::BLACK,
            raised: Color32::BLACK,
            border: Color32::BLACK,
            text: Color32::WHITE,
            text_dim: Color32::GRAY,
            text_faint: Color32::DARK_GRAY,
            accent: css_accent,
            accent_text: css_accent,
            on_accent: Color32::WHITE,
            play: Color32::GREEN,
            online: Color32::BLUE,
            in_game: Color32::GREEN,
            away: Color32::YELLOW,
            danger: Color32::RED,
            danger_fill: Color32::RED,
            discount: Color32::GREEN,
            view: Color32::BLACK,
        };
        let mut accents = [[Color32::BLUE; 3]; 9];
        accents[5] = [red_enum, red_enum, red_enum];
        let palette = NativeLibraryPalette {
            light: colors,
            dark: colors,
            button_padding: [7.0, 14.0, 7.0, 14.0],
            button_min_height: 34.0,
            gtk_version: [4, 16, 0],
            adwaita_version: [1, 6, 0],
            accents,
        };
        let appearance = NativeAppearance {
            dark: Some(true),
            accent: Some(slate_portal),
            high_contrast: false,
            library: Some(palette),
            window_buttons: None,
        };
        let sys = NativeThemeConfig {
            provider: NativeProvider::Adwaita,
            color_scheme: NativeColorScheme::System,
            accent: NativeAccent::System,
        }
        .resolve(appearance);
        assert_eq!(sys.accent, css_accent);

        let explicit = NativeThemeConfig {
            provider: NativeProvider::Adwaita,
            color_scheme: NativeColorScheme::System,
            accent: NativeAccent::Red,
        }
        .resolve(appearance);
        assert_eq!(explicit.accent, red_enum);
    }
}
