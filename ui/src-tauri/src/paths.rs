// Where DBox finds its files. Two modes:
//
//   dev     : run from the repo (npm run tauri dev, cargo test, target/*/dbox). Everything is in the repo:
//             scripts/, apps/, runtime/ (Wine, virtual C: drive), log/.
//   release : run from DBox.app. The read-only part lives in the bundle (Contents/Resources: scripts/, apps/,
//             runtime/wine-cx-*), the writable part lives in the user's directory:
//               ~/Library/Application Support/DBox/runtime/   virtual C: drive, backend choice
//               ~/Library/Logs/DBox/                         logs (dlog.rs, apprun.rs, script)
//
// DBOX_ROOT=<repo> forces dev mode from anywhere.
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

fn has_scripts(d: &Path) -> bool {
    d.join("scripts/config.sh").exists()
}

/// Repo directory when running in dev mode; None when running from DBox.app.
pub fn dev_root() -> Option<&'static Path> {
    static ROOT: OnceLock<Option<PathBuf>> = OnceLock::new();
    ROOT.get_or_init(|| {
        if let Ok(p) = std::env::var("DBOX_ROOT") {
            let pb = PathBuf::from(p);
            if has_scripts(&pb) {
                return Some(pb);
            }
        }
        // Running from a .app bundle: always release, even if the current directory is a repo.
        if bundle_resources().is_some() {
            return None;
        }
        let exe_dir = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf));
        for start in [std::env::current_dir().ok(), exe_dir].into_iter().flatten() {
            let mut d = start;
            loop {
                if has_scripts(&d) {
                    return Some(d);
                }
                if !d.pop() {
                    break;
                }
            }
        }
        // Debug build running outside the repo (e.g. cargo test with a temp dir):
        // the repo is ../../ from the crate.
        if cfg!(debug_assertions) {
            let m = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
            if let Some(r) = m.parent().and_then(Path::parent) {
                if has_scripts(r) {
                    return Some(r.to_path_buf());
                }
            }
        }
        None
    })
    .as_deref()
}

/// Contents/Resources of the running .app bundle (None when not running from a .app).
fn bundle_resources() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let macos = exe.parent()?;
    let contents = macos.parent()?;
    if macos.file_name()? == "MacOS" && contents.file_name()? == "Contents" {
        let r = contents.join("Resources");
        if has_scripts(&r) {
            return Some(r);
        }
    }
    None
}

fn home() -> PathBuf {
    PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| "/tmp".into()))
}

/// Read-only part: scripts/, apps/catalog.tsv, (release) the runtime/wine-cx-* shipped with the app.
pub fn resources() -> PathBuf {
    if let Some(r) = dev_root() {
        return r.to_path_buf();
    }
    bundle_resources().unwrap_or_else(|| data_dir())
}

/// Writable per-user part. Dev: the repo. Release: ~/Library/Application Support/DBox.
pub fn data_dir() -> PathBuf {
    match dev_root() {
        Some(r) => r.to_path_buf(),
        None => home().join("Library/Application Support/DBox"),
    }
}

/// runtime/: virtual C: drive (prefix, prefix-cx), the "backend" file; in dev there is also the built Wine.
pub fn runtime_dir() -> PathBuf {
    data_dir().join("runtime")
}

/// Script logs (setup, virtual C: drive creation). Dev: repo/log. Release: ~/Library/Logs/DBox/scripts.
pub fn script_log_dir() -> PathBuf {
    match dev_root() {
        Some(r) => r.join("log"),
        None => home().join("Library/Logs/DBox/scripts"),
    }
}

/// Downloaded files (DXMT, app installers in the catalog). Dev: repo/dl. Release: Application Support.
pub fn downloads_dir() -> PathBuf {
    match dev_root() {
        Some(r) => r.join("dl"),
        None => data_dir().join("downloads"),
    }
}

/// Directories that may hold a built CrossOver Wine (runtime/wine-cx-<version>).
pub fn wine_dirs() -> Vec<PathBuf> {
    let mut v = vec![runtime_dir()];
    let bundled = resources().join("runtime");
    if !v.contains(&bundled) {
        v.push(bundled);
    }
    v
}

/// Puts the fixed paths into DBox's environment so every script (scripts/config.sh) and child
/// process uses the same locations as DBox. Call once at startup, before creating any thread.
/// Does not overwrite values the user has set.
pub fn export_for_scripts(cx_wine: Option<&Path>) {
    let pairs: Vec<(&str, PathBuf)> = vec![
        ("RUNTIME_DIR", runtime_dir()),
        ("LOG_DIR", script_log_dir()),
        ("DL_DIR", downloads_dir()),
        ("DIST_DIR", data_dir().join("dist")),
    ];
    for (k, v) in pairs {
        if std::env::var_os(k).is_none() {
            std::env::set_var(k, v);
        }
    }
    if let Some(w) = cx_wine {
        if std::env::var_os("DBOX_CX_WINE").is_none() {
            std::env::set_var("DBOX_CX_WINE", w);
        }
    }
    let _ = std::fs::create_dir_all(runtime_dir());
    let _ = std::fs::create_dir_all(script_log_dir());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dev_mode_tu_repo() {
        // cargo test runs in ui/src-tauri: it must recognize the repo and find the scripts.
        let r = dev_root().expect("chạy test từ repo");
        assert!(r.join("scripts/config.sh").exists());
        assert_eq!(resources(), r);
        assert_eq!(runtime_dir(), r.join("runtime"));
        assert!(wine_dirs().contains(&r.join("runtime")));
    }
}
