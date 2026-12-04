// Nơi DBox tìm file của nó. Hai chế độ:
//
//   dev     : chạy từ repo (npm run tauri dev, cargo test, target/*/dbox). Mọi thứ nằm trong repo:
//             scripts/, apps/, runtime/ (Wine, ổ C: ảo), log/.
//   release : chạy từ DBox.app. Phần chỉ đọc nằm trong bundle (Contents/Resources: scripts/, apps/,
//             runtime/wine-cx-*), phần ghi được nằm trong thư mục của người dùng:
//               ~/Library/Application Support/DBox/runtime/   ổ C: ảo, lựa chọn bộ chạy
//               ~/Library/Logs/DBox/                         log (dlog.rs, apprun.rs, script)
//
// DBOX_ROOT=<repo> ép chế độ dev từ bất kỳ đâu.
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

fn has_scripts(d: &Path) -> bool {
    d.join("scripts/config.sh").exists()
}

/// Thư mục repo khi chạy ở chế độ dev; None khi chạy từ DBox.app.
pub fn dev_root() -> Option<&'static Path> {
    static ROOT: OnceLock<Option<PathBuf>> = OnceLock::new();
    ROOT.get_or_init(|| {
        if let Ok(p) = std::env::var("DBOX_ROOT") {
            let pb = PathBuf::from(p);
            if has_scripts(&pb) {
                return Some(pb);
            }
        }
        // Chạy từ một bundle .app: luôn là release, kể cả khi thư mục hiện tại là repo.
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
        // Bản debug chạy ngoài repo (vd cargo test với thư mục tạm): repo là ../../ so với crate.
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

/// Contents/Resources của bundle .app đang chạy (None nếu không chạy từ .app).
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

/// Phần chỉ đọc: scripts/, apps/catalog.tsv, (release) runtime/wine-cx-* đi kèm app.
pub fn resources() -> PathBuf {
    if let Some(r) = dev_root() {
        return r.to_path_buf();
    }
    bundle_resources().unwrap_or_else(|| data_dir())
}

/// Phần ghi được của người dùng. Dev: repo. Release: ~/Library/Application Support/DBox.
pub fn data_dir() -> PathBuf {
    match dev_root() {
        Some(r) => r.to_path_buf(),
        None => home().join("Library/Application Support/DBox"),
    }
}

/// runtime/: ổ C: ảo (prefix, prefix-cx), file "backend"; ở bản dev còn có Wine đã build.
pub fn runtime_dir() -> PathBuf {
    data_dir().join("runtime")
}

/// Log của các script (setup, tạo ổ C: ảo). Dev: repo/log. Release: ~/Library/Logs/DBox/scripts.
pub fn script_log_dir() -> PathBuf {
    match dev_root() {
        Some(r) => r.join("log"),
        None => home().join("Library/Logs/DBox/scripts"),
    }
}

/// File tải về (DXMT, file cài app trong catalog). Dev: repo/dl. Release: Application Support.
pub fn downloads_dir() -> PathBuf {
    match dev_root() {
        Some(r) => r.join("dl"),
        None => data_dir().join("downloads"),
    }
}

/// Các thư mục có thể chứa bản Wine CrossOver đã build (runtime/wine-cx-<phiên bản>).
pub fn wine_dirs() -> Vec<PathBuf> {
    let mut v = vec![runtime_dir()];
    let bundled = resources().join("runtime");
    if !v.contains(&bundled) {
        v.push(bundled);
    }
    v
}

/// Đặt các đường dẫn cố định vào môi trường của DBox để mọi script (scripts/config.sh) và tiến
/// trình con dùng cùng chỗ với DBox. Gọi một lần lúc khởi động, trước khi tạo luồng nào.
/// Không ghi đè giá trị người dùng đã đặt.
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
        // cargo test chạy trong ui/src-tauri: phải nhận ra repo và tìm thấy script.
        let r = dev_root().expect("chạy test từ repo");
        assert!(r.join("scripts/config.sh").exists());
        assert_eq!(resources(), r);
        assert_eq!(runtime_dir(), r.join("runtime"));
        assert!(wine_dirs().contains(&r.join("runtime")));
    }
}
