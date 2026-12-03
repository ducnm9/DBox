// DBox - lớp Rust nối UI với các script engine (scripts/*.sh).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::{Path, PathBuf};
use std::process::Command;
use serde::Serialize;

/// Tìm thư mục gốc repo (chứa scripts/config.sh).
fn repo_root() -> PathBuf {
    if let Ok(p) = std::env::var("DBOX_ROOT") {
        let pb = PathBuf::from(p);
        if pb.join("scripts/config.sh").exists() {
            return pb;
        }
    }
    // Đi ngược từ thư mục hiện tại.
    if let Ok(mut dir) = std::env::current_dir() {
        loop {
            if dir.join("scripts/config.sh").exists() {
                return dir;
            }
            if !dir.pop() {
                break;
            }
        }
    }
    // Dự phòng: ../../ so với crate (ui/src-tauri -> repo root).
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    manifest
        .parent()
        .and_then(|p| p.parent())
        .map(|p| p.to_path_buf())
        .unwrap_or(manifest)
}

fn script(name: &str) -> PathBuf {
    repo_root().join("scripts").join(name)
}

/// Chạy một script, chờ xong, trả stdout+stderr. Lỗi nếu exit != 0.
fn run_script(name: &str, args: &[&str]) -> Result<String, String> {
    let s = script(name);
    if !s.exists() {
        return Err(format!("Không thấy script: {}", s.display()));
    }
    let out = Command::new("bash")
        .arg(&s)
        .args(args)
        .current_dir(repo_root())
        .output()
        .map_err(|e| format!("Chạy {} lỗi: {}", name, e))?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    let combined = format!("{}{}", stdout, stderr);
    if out.status.success() {
        Ok(combined)
    } else {
        Err(combined.trim().to_string())
    }
}

/// Chạy script dạng nền (cho bước cài Wine lâu), ghi log, trả ngay.
fn spawn_script(name: &str, args: &[&str]) -> Result<(), String> {
    let s = script(name);
    if !s.exists() {
        return Err(format!("Không thấy script: {}", s.display()));
    }
    let log = repo_root().join("log").join(format!("{}.live.log", name));
    let _ = std::fs::create_dir_all(log.parent().unwrap());
    let f = std::fs::File::create(&log).map_err(|e| e.to_string())?;
    let ferr = f.try_clone().map_err(|e| e.to_string())?;
    Command::new("bash")
        .arg(&s)
        .args(args)
        .current_dir(repo_root())
        .stdout(f)
        .stderr(ferr)
        .spawn()
        .map_err(|e| format!("Khởi chạy {} lỗi: {}", name, e))?;
    Ok(())
}

#[derive(Serialize)]
struct AppStatus {
    wine_installed: bool,
    prefix_ready: bool,
    root: String,
}

fn wine_bin() -> Option<PathBuf> {
    let local = repo_root().join("runtime/wine-staging/Wine Staging.app/Contents/Resources/wine/bin");
    for n in ["wine64", "wine"] {
        let p = local.join(n);
        if p.exists() {
            return Some(p);
        }
    }
    let candidates = [
        "/Applications/Wine Staging.app/Contents/Resources/wine/bin/wine",
        "/usr/local/opt/game-porting-toolkit/bin/wine64",
        "/opt/homebrew/opt/game-porting-toolkit/bin/wine64",
        "/Applications/Game Porting Toolkit.app/Contents/Resources/wine/bin/wine64",
        "/usr/local/bin/wine64",
        "/usr/local/bin/wine",
        "/opt/homebrew/bin/wine64",
        "/opt/homebrew/bin/wine",
    ];
    candidates.iter().map(PathBuf::from).find(|p| p.exists())
}

fn prefix_dir() -> PathBuf {
    repo_root().join("runtime/prefix")
}

#[tauri::command]
fn app_status() -> AppStatus {
    AppStatus {
        wine_installed: wine_bin().is_some(),
        prefix_ready: prefix_dir().join("system.reg").exists(),
        root: repo_root().display().to_string(),
    }
}

#[derive(Serialize)]
struct AppEntry {
    key: String,
    name: String,
    kind: String,   // "builtin" | "catalog"
    installed: bool,
    launch: String, // tham số truyền cho open_app
}

const BUILTINS: &[(&str, &str)] = &[
    ("Notepad", "notepad"),
    ("WordPad", "wordpad"),
    ("File Manager", "winefile"),
    ("Control Panel", "control"),
    ("Command Prompt", "cmd"),
    ("Task Manager", "taskmgr"),
    ("Registry", "regedit"),
];

#[tauri::command]
fn list_apps() -> Vec<AppEntry> {
    let mut v: Vec<AppEntry> = BUILTINS
        .iter()
        .map(|(name, cmd)| AppEntry {
            key: cmd.to_string(),
            name: name.to_string(),
            kind: "builtin".into(),
            installed: true,
            launch: cmd.to_string(),
        })
        .collect();

    // Đọc catalog app miễn phí.
    let cat = repo_root().join("apps/catalog.tsv");
    if let Ok(txt) = std::fs::read_to_string(&cat) {
        for line in txt.lines() {
            let line = line.trim_end();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let cols: Vec<&str> = line.split('\t').collect();
            if cols.len() < 2 {
                continue;
            }
            let key = cols[0].trim();
            let name = cols[1].trim();
            let launch = catalog_launch(key).unwrap_or_default();
            let installed = !launch.is_empty() || app_installed_marker(key);
            v.push(AppEntry {
                key: key.to_string(),
                name: name.to_string(),
                kind: "catalog".into(),
                installed,
                launch,
            });
        }
    }
    v
}

/// Tìm đường dẫn .exe (unix path) của app catalog nếu đã cài. None nếu chưa thấy.
fn catalog_launch(key: &str) -> Option<String> {
    let c = prefix_dir().join("drive_c");
    let candidates: Vec<PathBuf> = match key {
        "firefox" => vec![c.join("Program Files/Mozilla Firefox/firefox.exe")],
        "7zip" => vec![
            c.join("Program Files/7-Zip/7zFM.exe"),
            c.join("Program Files/7-Zip/7z.exe"),
        ],
        "notepadpp" => vec![
            c.join("Program Files/Notepad++/notepad++.exe"),
            c.join("Program Files (x86)/Notepad++/notepad++.exe"),
        ],
        "unikey" => vec![
            c.join(key).join("UniKeyNT.exe"),
            c.join(key).join("UniKey.exe"),
        ],
        _ => vec![],
    };
    candidates
        .into_iter()
        .find(|p| p.exists())
        .map(|p| p.display().to_string())
}

/// Đoán app catalog đã cài chưa (có file tải trong dl/ hoặc thư mục trong C:).
fn app_installed_marker(key: &str) -> bool {
    let root = repo_root();
    let dl_exe = root.join("dl").join(format!("{}.exe", key));
    let dl_zip = root.join("dl").join(format!("{}.zip", key));
    let c_dir = prefix_dir().join("drive_c").join(key);
    dl_exe.exists() || dl_zip.exists() || c_dir.exists()
}

#[tauri::command]
fn setup_wine() -> Result<(), String> {
    spawn_script("setup-wine.sh", &[])
}

#[tauri::command]
fn create_prefix() -> Result<String, String> {
    run_script("create-prefix.sh", &[])
}

#[tauri::command]
fn provision(key: String) -> Result<String, String> {
    if key == "default" {
        run_script("provision-apps.sh", &[])
    } else {
        run_script("provision-apps.sh", &[key.as_str()])
    }
}

#[tauri::command]
fn open_desktop() -> Result<(), String> {
    spawn_script("run-desktop.sh", &[])
}

#[tauri::command]
fn open_app(target: String) -> Result<(), String> {
    // target là lệnh built-in (vd "notepad") hoặc đường dẫn .exe.
    spawn_script("run-desktop.sh", &[target.as_str()])
}

#[tauri::command]
fn open_c_drive() -> Result<(), String> {
    // Mở ổ C: ảo trong Finder (thư mục chứa file của "Windows").
    let d = prefix_dir().join("drive_c");
    Command::new("open")
        .arg(&d)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn tail_log(name: String) -> String {
    let p: PathBuf = if Path::new(&name).is_absolute() {
        PathBuf::from(&name)
    } else {
        repo_root().join("log").join(&name)
    };
    std::fs::read_to_string(&p).unwrap_or_default()
}

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            app_status,
            list_apps,
            setup_wine,
            create_prefix,
            provision,
            open_desktop,
            open_app,
            open_c_drive,
            tail_log
        ])
        .run(tauri::generate_context!())
        .expect("Lỗi khởi chạy DBox");
}
