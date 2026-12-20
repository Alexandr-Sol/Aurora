//! Project chores, written in Rust so the repo needs no other tools.
//!
//!   cargo xtask check            run fmt, arch, clippy, Linux tests, and installer checks.
//!   cargo xtask arch             validate crate dependency layer boundaries via cargo metadata.
//!   cargo xtask install-hooks    configure git to use `.githooks/`.
//!   cargo xtask package          release in target/package/dist: the setup
//!                                (with the app inside), a portable zip and
//!                                SHA256SUMS.txt. The release workflows run it.
//!   cargo xtask steamclient32    the 32-bit steamclient DLL for 32-bit games,
//!     [--release]                where a debug/release build of the app finds it.

use sha2::{Digest, Sha256};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

type Result<T = ()> = std::result::Result<T, String>;

fn main() {
    let task = std::env::args().nth(1).unwrap_or_default();
    let result = match task.as_str() {
        "check" => check(),
        "arch" => arch(),
        "install-hooks" => install_hooks(),
        "package" => package(),
        "steamclient32" => steamclient32(std::env::args().any(|a| a == "--release"))
            .map(|dll| println!("Built {}", dll.display())),
        _ => Err(
            "usage: cargo xtask check | arch | install-hooks | package | steamclient32 [--release]"
                .into(),
        ),
    };
    if let Err(e) = result {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}

fn run(root: &Path, program: &str, args: &[&str]) -> Result {
    let status = Command::new(program)
        .current_dir(root)
        .args(args)
        .status()
        .map_err(|e| format!("{program}: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{program} {} failed", args.join(" ")))
    }
}

/// Runs the Linux verification suite matching CI.
fn check() -> Result {
    let root = root();
    cargo(&root, &["fmt", "--all", "--", "--check"], &[], None)?;
    arch()?;
    cargo(
        &root,
        &[
            "clippy",
            "--locked",
            "--workspace",
            "--exclude",
            "steamclient",
            "--exclude",
            "installer",
            "--all-targets",
            "--",
            "-D",
            "warnings",
        ],
        &[],
        None,
    )?;
    cargo(
        &root,
        &[
            "test",
            "--locked",
            "--workspace",
            "--exclude",
            "steamclient",
            "--exclude",
            "installer",
        ],
        &[],
        None,
    )?;
    run(&root, "bash", &["-n", "scripts/install.sh"])?;
    run(&root, "python3", &["scripts/tests/test_install.py"])?;
    Ok(())
}

/// Points local git hooks at `.githooks/`.
fn install_hooks() -> Result {
    let root = root();
    run(&root, "git", &["config", "core.hooksPath", ".githooks"])?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        for rel in [".githooks/pre-commit", "scripts/pre-commit-cargo.sh"] {
            let path = root.join(rel);
            let mut perms = fs::metadata(&path)
                .map_err(|e| format!("{rel}: {e}"))?
                .permissions();
            perms.set_mode(perms.mode() | 0o111);
            fs::set_permissions(&path, perms).map_err(|e| format!("{rel}: {e}"))?;
        }
    }
    println!("Configured git core.hooksPath = .githooks");
    Ok(())
}

/// Verifies workspace crate dependency boundaries against ARCHITECTURE.md.
fn arch() -> Result {
    let root = root();
    let out = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
        .current_dir(&root)
        .args(["metadata", "--format-version", "1", "--no-deps", "--locked"])
        .output()
        .map_err(|e| format!("cargo metadata: {e}"))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(format!("cargo metadata failed: {stderr}"));
    }
    let meta: serde_json::Value =
        serde_json::from_slice(&out.stdout).map_err(|e| format!("parse metadata: {e}"))?;
    let violations = check_arch_metadata(&meta)?;
    if violations.is_empty() {
        println!("Architecture dependency checks passed.");
        Ok(())
    } else {
        Err(format!(
            "architecture boundary violations:\n- {}",
            violations.join("\n- ")
        ))
    }
}

fn check_arch_metadata(meta: &serde_json::Value) -> Result<Vec<String>> {
    const LAYER1: &[&str] = &["model", "vdf", "proto", "i18n"];
    const LAYER2: &[&str] = &[
        "net", "auth", "depot", "local", "store", "plugins", "client",
    ];
    const LAYER3: &[&str] = &["ui", "themes", "video", "extensions"];
    const LAYER4: &[&str] = &[
        "vk_overlay",
        "gl_overlay",
        "steamclient",
        "steamhost",
        "html_shim",
        "html_helper",
    ];
    const GUI_CRATES: &[&str] = &["egui", "eframe", "egui_extras"];

    let packages = meta
        .get("packages")
        .and_then(|v| v.as_array())
        .ok_or_else(|| "cargo metadata missing packages array".to_string())?;

    let mut seen = std::collections::HashSet::new();
    let mut violations = Vec::new();

    for pkg in packages {
        let Some(name) = pkg.get("name").and_then(|v| v.as_str()) else {
            continue;
        };
        seen.insert(name);
        let deps = pkg
            .get("dependencies")
            .and_then(|v| v.as_array())
            .map(Vec::as_slice)
            .unwrap_or(&[]);

        if LAYER1.contains(&name) {
            for dep in deps {
                let dep_name = dep.get("name").and_then(|v| v.as_str()).unwrap_or("");
                if LAYER2.contains(&dep_name)
                    || LAYER3.contains(&dep_name)
                    || LAYER4.contains(&dep_name)
                    || GUI_CRATES.contains(&dep_name)
                {
                    violations.push(format!(
                        "Layer 1 crate `{name}` must not depend on `{dep_name}`"
                    ));
                }
            }
        }

        if LAYER2.contains(&name) {
            for dep in deps {
                let dep_name = dep.get("name").and_then(|v| v.as_str()).unwrap_or("");
                if LAYER3.contains(&dep_name)
                    || LAYER4.contains(&dep_name)
                    || GUI_CRATES.contains(&dep_name)
                {
                    violations.push(format!(
                        "Layer 2 crate `{name}` must not depend on `{dep_name}`"
                    ));
                }
            }
        }

        if name == "gl_overlay" {
            let vk_dep = deps
                .iter()
                .find(|d| d.get("name").and_then(|v| v.as_str()) == Some("vk_overlay"));
            match vk_dep {
                Some(dep) => {
                    let uses_default = dep
                        .get("uses_default_features")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(true);
                    let enables_layer = dep
                        .get("features")
                        .and_then(|v| v.as_array())
                        .is_some_and(|fs| fs.iter().any(|f| f.as_str() == Some("layer")));
                    if uses_default || enables_layer {
                        violations.push(
                            "`gl_overlay` must depend on `vk_overlay` with default-features = false and without the `layer` feature"
                                .into(),
                        );
                    }
                }
                None => {
                    violations.push("`gl_overlay` missing expected `vk_overlay` dependency".into())
                }
            }
        }
    }

    for expected in LAYER1
        .iter()
        .chain(LAYER2.iter())
        .chain(LAYER3.iter())
        .chain(LAYER4.iter())
    {
        if !seen.contains(expected) {
            violations.push(format!("expected workspace crate `{expected}` not found"));
        }
    }

    Ok(violations)
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf()
}

fn version(root: &Path) -> Result<String> {
    let toml = fs::read_to_string(root.join("Cargo.toml")).map_err(|e| e.to_string())?;
    toml.lines()
        .find_map(|l| {
            l.strip_prefix("version = \"")
                .and_then(|v| v.split('"').next())
        })
        .map(str::to_owned)
        .ok_or_else(|| "no version in Cargo.toml".into())
}

fn cargo(
    root: &Path,
    args: &[&str],
    env: &[(&str, &std::ffi::OsStr)],
    path_front: Option<&Path>,
) -> Result {
    let mut cmd = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()));
    cmd.current_dir(root).args(args);
    for (k, v) in env {
        cmd.env(k, v);
    }
    if let Some(dir) = path_front {
        let mut paths = vec![dir.to_path_buf()];
        paths.extend(std::env::split_paths(
            &std::env::var_os("PATH").unwrap_or_default(),
        ));
        cmd.env(
            "PATH",
            std::env::join_paths(paths).map_err(|e| e.to_string())?,
        );
    }
    let status = cmd.status().map_err(|e| format!("cargo: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("cargo {} failed", args.join(" ")))
    }
}

fn copy(from: &Path, to: &Path) -> Result {
    fs::copy(from, to)
        .map(|_| ())
        .map_err(|e| format!("copy {}: {e}", from.display()))
}

/// A 32-bit MinGW gcc: SIR_MINGW32 (its bin folder), i686-w64-mingw32-gcc
/// on PATH, or the usual install folders (WinLibs in C:\tools, MSYS2).
fn gcc32() -> Option<PathBuf> {
    let exe = "i686-w64-mingw32-gcc.exe";
    if let Some(dir) = std::env::var_os("SIR_MINGW32") {
        return Some(Path::new(&dir).join(exe)).filter(|p| p.exists());
    }
    let usual = [
        r"C:\tools\winlibs32\mingw32\bin",
        r"C:\msys64\mingw32\bin",
        r"C:\mingw32\bin",
    ]
    .map(PathBuf::from);
    std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
        .chain(usual)
        .map(|d| d.join(exe))
        .find(|p| p.exists())
}

/// Build the steamclient DLL for 32-bit games with a 32-bit MinGW. The app
/// finds it in target/i686-pc-windows-gnu/<profile>/ while developing.
fn steamclient32(release: bool) -> Result<PathBuf> {
    let root = root();
    let gcc = gcc32().ok_or("no 32-bit MinGW found: install one (e.g. WinLibs i686) and set SIR_MINGW32 to its bin folder")?;
    let status = Command::new("rustup")
        .args(["target", "add", "i686-pc-windows-gnu"])
        .status();
    if !status.is_ok_and(|s| s.success()) {
        return Err("rustup target add i686-pc-windows-gnu failed".into());
    }
    let mut args = vec![
        "build",
        "-p",
        "steamclient",
        "--target",
        "i686-pc-windows-gnu",
    ];
    if release {
        args.push("--release");
    }
    cargo(
        &root,
        &args,
        &[("CARGO_TARGET_I686_PC_WINDOWS_GNU_LINKER", gcc.as_os_str())],
        gcc.parent(),
    )?;
    Ok(root
        .join("target")
        .join("i686-pc-windows-gnu")
        .join(if release { "release" } else { "debug" })
        .join("steamclient.dll"))
}

fn package() -> Result {
    let root = root();
    let version = version(&root)?;
    println!("Packaging Aurora {version}");

    let pkg = root.join("target").join("package");
    let stage = pkg.join("stage");
    let dist = pkg.join("dist");
    let _ = fs::remove_dir_all(&pkg);
    for dir in [&stage, &dist] {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }

    cargo(
        &root,
        &[
            "build",
            "--release",
            "-p",
            "aurora",
            "-p",
            "steamclient",
            "-p",
            "steamhost",
            "-p",
            "html_helper",
        ],
        &[],
        None,
    )?;
    let release = root.join("target").join("release");
    copy(&release.join("aurora.exe"), &stage.join("aurora.exe"))?;
    copy(
        &release.join("steamclient.dll"),
        &stage.join("steamclient.dll"),
    )?;
    // The headless Steam host for Steam-DRM games (loads the user's own
    // steamclient64.dll; nothing of Valve's is bundled).
    copy(&release.join("steamhost.exe"), &stage.join("steamhost.exe"))?;
    // On-demand WebView2 helper for games that call ISteamHTMLSurface::LoadURL.
    copy(
        &release.join("aurora-html-helper.exe"),
        &stage.join("aurora-html-helper.exe"),
    )?;
    // SDL3 reads PlayStation, Switch and other non-Xbox controllers for games
    // (crates/client/src/pads.rs). Prefer SIR_SDL3 if set, otherwise use the
    // vendored official build and include its zlib license notice.
    let sdl = std::env::var_os("SIR_SDL3")
        .map(PathBuf::from)
        .filter(|p| p.is_file())
        .or_else(|| {
            let vendored = root.join("vendor").join("sdl3").join("SDL3.dll");
            vendored.is_file().then_some(vendored)
        });
    match sdl {
        Some(sdl) => {
            copy(&sdl, &stage.join("SDL3.dll"))?;
            let sdl_license = [
                sdl.with_file_name("LICENSE.txt"),
                root.join("vendor").join("sdl3").join("LICENSE.txt"),
            ]
            .into_iter()
            .find(|p| p.is_file());
            if let Some(lic) = sdl_license {
                copy(&lic, &stage.join("SDL3-LICENSE.txt"))?;
            }
        }
        None => eprintln!(
            "warning: SIR_SDL3 not set and vendor/sdl3/SDL3.dll missing: games will only see Xbox controllers (no SDL3.dll)."
        ),
    }

    // The same DLL for 32-bit games, when a 32-bit MinGW is around.
    if gcc32().is_some() {
        copy(&steamclient32(true)?, &stage.join("steamclient32.dll"))?;
    } else {
        eprintln!(
            "warning: no 32-bit MinGW found: 32-bit games will start without Steam features (no steamclient32.dll)."
        );
    }
    copy(&root.join("LICENSE"), &stage.join("LICENSE"))?;
    copy(&root.join("README.md"), &stage.join("README.md"))?;

    let payload = pkg.join("payload.zip");
    zip_dir(&stage, &payload)?;

    cargo(
        &root,
        &["build", "--release", "-p", "installer"],
        &[("SIR_PAYLOAD", payload.as_os_str())],
        None,
    )?;
    copy(
        &release.join("Aurora-Setup.exe"),
        &dist.join(format!("Aurora-Setup-{version}.exe")),
    )?;
    copy(
        &payload,
        &dist.join(format!("Aurora-{version}-portable.zip")),
    )?;

    // LF line endings and no BOM, like sha256sum writes.
    let mut files: Vec<_> = fs::read_dir(&dist)
        .map_err(|e| e.to_string())?
        .flatten()
        .map(|e| e.path())
        .collect();
    files.sort();
    let mut sums = String::new();
    for f in &files {
        let bytes = fs::read(f).map_err(|e| e.to_string())?;
        let hash: String = Sha256::digest(&bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        let name = f.file_name().unwrap().to_string_lossy();
        sums.push_str(&format!("{hash}  {name}\n"));
        println!("{name:<44} {:>7.1} MB", bytes.len() as f64 / 1_048_576.0);
    }
    fs::write(dist.join("SHA256SUMS.txt"), sums).map_err(|e| e.to_string())?;
    println!("Done: {}", dist.display());
    Ok(())
}

/// Zip every file directly inside `dir` (the stage folder is flat).
fn zip_dir(dir: &Path, out: &Path) -> Result {
    let file = fs::File::create(out).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipWriter::new(file);
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .compression_level(Some(9));
    let mut entries: Vec<_> = fs::read_dir(dir)
        .map_err(|e| e.to_string())?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file())
        .collect();
    entries.sort();
    for path in entries {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        zip.start_file(name, options).map_err(|e| e.to_string())?;
        zip.write_all(&fs::read(&path).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    }
    zip.finish().map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::check_arch_metadata;
    use serde_json::json;

    fn minimal_valid_metadata() -> serde_json::Value {
        let mut pkgs: Vec<serde_json::Value> = [
            "model",
            "vdf",
            "proto",
            "i18n",
            "net",
            "auth",
            "depot",
            "local",
            "store",
            "plugins",
            "client",
            "ui",
            "themes",
            "video",
            "extensions",
            "vk_overlay",
            "steamclient",
            "steamhost",
            "html_shim",
            "html_helper",
        ]
        .into_iter()
        .map(|name| json!({ "name": name, "dependencies": [] }))
        .collect();
        pkgs.push(json!({
            "name": "gl_overlay",
            "dependencies": [{
                "name": "vk_overlay",
                "uses_default_features": false,
                "features": []
            }]
        }));
        json!({ "packages": pkgs })
    }

    #[test]
    fn accepts_valid_layer_graph() {
        let violations = check_arch_metadata(&minimal_valid_metadata()).unwrap();
        assert!(
            violations.is_empty(),
            "unexpected violations: {violations:?}"
        );
    }

    #[test]
    fn rejects_ui_dependency_in_layer2() {
        let mut meta = minimal_valid_metadata();
        for pkg in meta["packages"].as_array_mut().unwrap() {
            if pkg["name"] == "depot" {
                pkg["dependencies"] = json!([{ "name": "egui" }]);
            }
        }
        let violations = check_arch_metadata(&meta).unwrap();
        assert_eq!(violations.len(), 1);
        assert!(violations[0].contains("depot"));
        assert!(violations[0].contains("egui"));
    }

    #[test]
    fn rejects_gl_overlay_exporting_vk_layer_features() {
        let mut meta = minimal_valid_metadata();
        for pkg in meta["packages"].as_array_mut().unwrap() {
            if pkg["name"] == "gl_overlay" {
                pkg["dependencies"] = json!([{
                    "name": "vk_overlay",
                    "uses_default_features": true,
                    "features": []
                }]);
            }
        }
        let violations = check_arch_metadata(&meta).unwrap();
        assert_eq!(violations.len(), 1);
        assert!(violations[0].contains("gl_overlay"));
    }
}
