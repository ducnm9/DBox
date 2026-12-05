// DBox - lớp Rust nối UI với các script engine (scripts/*.sh).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

// DBox chỉ chạy trên macOS (Wine driver Cocoa + Accessibility API).
mod apprun;
mod compat;
mod dlog;
mod dock;
mod fs_browse;
mod importer;
mod importplan;
mod lnk;
mod orphan;
mod paths;
mod report;
mod shortcuts;

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use serde::Serialize;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::{Emitter, Manager, RunEvent, WindowEvent};

/// Tìm thư mục gốc repo (chứa scripts/config.sh).
fn script(name: &str) -> PathBuf {
    paths::resources().join("scripts").join(name)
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
        .current_dir(paths::data_dir())
        .output()
        .map_err(|e| format!("Chạy {} lỗi: {}", name, e))?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    let combined = strip_ansi(&format!("{}{}", stdout, stderr));
    if out.status.success() {
        Ok(combined)
    } else {
        Err(combined.trim().to_string())
    }
}

/// Bỏ mã màu ANSI (ESC [ ... m) khỏi đầu ra script: giao diện không hiểu chúng, chỉ hiện chữ rác.
fn strip_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        if c == '\u{1b}' && it.peek() == Some(&'[') {
            it.next();
            for d in it.by_ref() {
                if d.is_ascii_alphabetic() {
                    break;
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// Chạy script dạng nền (cho bước cài Wine lâu), ghi log, trả ngay.
fn spawn_script(name: &str, args: &[&str]) -> Result<(), String> {
    let s = script(name);
    if !s.exists() {
        return Err(format!("Không thấy script: {}", s.display()));
    }
    let log = paths::script_log_dir().join(format!("{}.live.log", name));
    let _ = std::fs::create_dir_all(log.parent().unwrap());
    let f = std::fs::File::create(&log).map_err(|e| e.to_string())?;
    let ferr = f.try_clone().map_err(|e| e.to_string())?;
    Command::new("bash")
        .arg(&s)
        .args(args)
        .current_dir(paths::data_dir())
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
    /// Chạy từ repo (dev): còn các nút thủ công như "Cài Wine". Bản DBox.app đã kèm Wine.
    dev: bool,
}

/// Bộ chạy Wine đang chọn: "staging" (Wine Staging) hoặc "cx" (Wine build từ mã nguồn CrossOver
/// + DXMT, có D3D10/11). Lựa chọn lưu ở runtime/backend; DBOX_BACKEND ghi đè. Bộ đã chọn mà không
/// có thì dùng bộ còn lại; chưa chọn thì ưu tiên cx (bản release chỉ kèm cx). Giống scripts/config.sh.
fn backend() -> String {
    resolved().backend
}

/// Kết quả chọn Wine, nhớ lại vài giây: backend(), prefix_dir(), wine_bin() được gọi rất nhiều
/// (mỗi lệnh, mỗi vòng theo dõi) và mỗi lần đều đọc file + duyệt thư mục. Xoá khi đổi bộ chạy.
#[derive(Clone)]
struct Resolved {
    backend: String,
    cx: Option<PathBuf>,
    staging: Option<PathBuf>,
}

static RESOLVED: std::sync::Mutex<Option<(Instant, Resolved)>> = std::sync::Mutex::new(None);
const RESOLVED_TTL: Duration = Duration::from_secs(5);

fn resolved() -> Resolved {
    let mut g = RESOLVED.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((t, r)) = g.as_ref() {
        if t.elapsed() < RESOLVED_TTL {
            return r.clone();
        }
    }
    let (cx, staging) = (find_cx_wine(), find_staging_wine());
    let r = Resolved { backend: choose_backend(cx.is_some(), staging.is_some()), cx, staging };
    *g = Some((Instant::now(), r.clone()));
    r
}

fn invalidate_resolved() {
    *RESOLVED.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

fn choose_backend(cx: bool, staging: bool) -> String {
    let b = std::env::var("DBOX_BACKEND")
        .ok()
        .or_else(|| std::fs::read_to_string(paths::runtime_dir().join("backend")).ok())
        .map(|s| s.trim().to_string())
        .unwrap_or_default();
    match b.as_str() {
        "staging" if staging || !cx => "staging".into(),
        _ if cx => "cx".into(),
        _ => "staging".into(),
    }
}

/// Bản Wine CrossOver mới nhất đã build (runtime/wine-cx-<phiên bản>/bin/wine).
fn cx_wine() -> Option<PathBuf> {
    resolved().cx
}

fn find_cx_wine() -> Option<PathBuf> {
    // Bản dev: runtime/ của repo. Bản release: runtime/ đi kèm trong DBox.app.
    let mut v: Vec<PathBuf> = paths::wine_dirs()
        .iter()
        .filter_map(|d| std::fs::read_dir(d).ok())
        .flat_map(|rd| rd.flatten())
        .map(|e| e.path())
        .filter(|p| p.file_name().map(|n| n.to_string_lossy().starts_with("wine-cx-")).unwrap_or(false))
        .map(|p| p.join("bin/wine"))
        .filter(|p| p.exists())
        .collect();
    v.sort();
    v.pop()
}

/// Wine Staging (bản Gcenx): runtime/wine-staging (scripts/setup-wine.sh) hoặc đã cài vào máy.
fn staging_wine() -> Option<PathBuf> {
    resolved().staging
}

fn find_staging_wine() -> Option<PathBuf> {
    let local = paths::runtime_dir().join("wine-staging/Wine Staging.app/Contents/Resources/wine/bin");
    for n in ["wine64", "wine"] {
        let p = local.join(n);
        if p.exists() {
            return Some(p);
        }
    }
    [
        "/Applications/Wine Staging.app/Contents/Resources/wine/bin/wine",
        "/Applications/Wine Staging.app/Contents/Resources/wine/bin/wine64",
    ]
    .iter()
    .map(PathBuf::from)
    .find(|p| p.exists())
}

fn wine_bin() -> Option<PathBuf> {
    if backend() == "cx" {
        cx_wine()
    } else {
        staging_wine()
    }
}

fn prefix_dir() -> PathBuf {
    paths::runtime_dir().join(if backend() == "cx" { "prefix-cx" } else { "prefix" })
}

#[derive(Serialize)]
struct BackendInfo {
    current: String,
    /// Có bản Wine CrossOver đã build để chuyển sang không.
    cx_available: bool,
    /// Có cả hai bộ chạy để đổi qua lại không (bản release chỉ kèm cx).
    can_switch: bool,
}

#[tauri::command]
fn get_backend() -> BackendInfo {
    let cx = cx_wine().is_some();
    BackendInfo { current: backend(), cx_available: cx, can_switch: cx && staging_wine().is_some() }
}

/// Đổi bộ chạy. Chỉ đổi khi không còn chương trình Windows nào chạy (hai bộ dùng hai ổ C: ảo
/// khác nhau; app đang chạy thuộc ổ C: ảo cũ).
#[tauri::command(async)]
fn set_backend(name: String) -> Result<BackendInfo, String> {
    if name != "staging" && name != "cx" {
        return Err(format!("Bộ chạy lạ: {name}"));
    }
    if name == "cx" && cx_wine().is_none() {
        return Err("Chưa build Wine CrossOver (scripts/build-wine-cx.sh).".into());
    }
    if name == "staging" && staging_wine().is_none() {
        return Err("Chưa cài Wine Staging (scripts/setup-wine.sh).".into());
    }
    let running = dock::user_programs();
    if !running.is_empty() {
        return Err(format!("Hãy đóng các chương trình Windows trước: {}", running.join(", ")));
    }
    std::fs::write(paths::runtime_dir().join("backend"), &name).map_err(|e| e.to_string())?;
    invalidate_resolved();
    dlog::info("backend", &format!("đổi bộ chạy sang {name} (ổ C: ảo {})", prefix_dir().display()));
    // Ổ C: ảo của bộ mới cũng không được thấy cả ổ cứng Mac, và không mở hộp thoại crash.
    std::thread::spawn(|| {
        ensure_prefix_isolation();
        ensure_crash_config();
        ensure_vc_runtime_overrides();
        scan_windowed_configs();
    });
    Ok(get_backend())
}

#[tauri::command]
fn app_status() -> AppStatus {
    AppStatus {
        wine_installed: wine_bin().is_some(),
        prefix_ready: prefix_dir().join("system.reg").exists(),
        root: paths::data_dir().display().to_string(),
        dev: paths::dev_root().is_some(),
    }
}

#[derive(Serialize)]
struct AppEntry {
    key: String,
    name: String,
    kind: String,   // "builtin" | "catalog" | "desktop"
    installed: bool,
    launch: String, // tham số truyền cho open_app
    /// Tham số thêm cho lệnh (vd shortcut: start C:\...\x.lnk).
    args: Vec<String>,
    /// Coi cửa sổ của mọi tiến trình Windows mới là của lần chạy này (shortcut, trình cài đặt).
    loose: bool,
    /// Loại icon cho desktop: "" | "lnk" | "exe" | "folder".
    icon: String,
    /// Đường dẫn Unix của shortcut/file gốc (rỗng với app built-in/catalog).
    path: String,
    /// Shortcut mà đích không còn tồn tại.
    broken: bool,
    /// Nhóm trong Start menu: "tools" (công cụ Windows) | "mine" (App của tôi).
    group: String,
    /// Thư mục chứa đích (dạng C:\...) cho "Mở vị trí tệp". Rỗng nếu không có.
    location: String,
    /// Lệnh gỡ cài đặt nếu tìm thấy: (target, args).
    uninstall: Option<(String, Vec<String>)>,
}

const BUILTINS: &[(&str, &str)] = &[
    ("Notepad", "notepad"),
    ("WordPad", "wordpad"),
    ("Trình quản lý file Wine (nâng cao)", "winefile"),
    ("Control Panel", "control"),
    // wineconsole mở cmd trong cửa sổ riêng; "cmd" trần chạy ngầm (đầu ra vào file log).
    ("Command Prompt", "wineconsole"),
    ("Task Manager", "taskmgr"),
    ("Registry", "regedit"),
];

#[tauri::command(async)]
fn list_apps() -> Vec<AppEntry> {
    let mut v: Vec<AppEntry> = BUILTINS
        .iter()
        .map(|(name, cmd)| AppEntry {
            key: cmd.to_string(),
            name: name.to_string(),
            kind: "builtin".into(),
            installed: true,
            launch: cmd.to_string(),
            args: vec![],
            loose: false,
            icon: String::new(),
            path: String::new(),
            broken: false,
            group: "tools".into(),
            location: String::new(),
            uninstall: None,
        })
        .collect();

    // Đọc catalog app miễn phí.
    let cat = paths::resources().join("apps/catalog.tsv");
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
            // Chỉ coi là đã cài khi tìm thấy file .exe trong ổ C:. (Có file cài trong dl/
            // không có nghĩa là đã cài: trước đây icon hiện như đã cài nhưng bấm vào lại
            // mở File Manager vì không có gì để chạy.)
            let launch = catalog_launch(key).unwrap_or_default();
            let installed = !launch.is_empty();
            v.push(AppEntry {
                key: key.to_string(),
                name: name.to_string(),
                kind: "catalog".into(),
                installed,
                launch,
                args: vec![],
                loose: false,
                icon: String::new(),
                path: String::new(),
                broken: false,
                group: "mine".into(),
                location: String::new(),
                uninstall: None,
            });
        }
    }
    // Icon từ Desktop của Windows: shortcut do trình cài đặt tạo, .exe, thư mục người dùng thả vào.
    // Bỏ mục trùng tên với icon có sẵn (vd Notepad.lnk, Firefox.lnk do trình cài Firefox tạo).
    // "My Computer" là tên hiển thị của File Manager trên desktop.
    let mut known: std::collections::HashSet<String> = v.iter().map(|a| a.name.to_lowercase()).collect();
    known.insert("my computer".into());
    for it in importer::desktop_items(&prefix_dir()) {
        if !known.insert(it.name.to_lowercase()) {
            continue;
        }
        let l = it.launch;
        v.push(AppEntry {
            key: format!("desktop:{}:{}", l.target, l.args.join(" ")),
            name: it.name,
            kind: "desktop".into(),
            installed: true,
            launch: l.target,
            args: l.args,
            loose: l.loose,
            icon: it.icon.into(),
            path: it.path,
            broken: it.broken,
            group: "mine".into(),
            location: it.location,
            uninstall: it.uninstall.map(|u| (u.target, u.args)),
        });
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

#[tauri::command]
fn setup_wine() -> Result<(), String> {
    spawn_script("setup-wine.sh", &[])
}

/// Kết quả kiểm tra trước khi dùng (màn hình thiết lập lần đầu).
#[derive(Serialize)]
struct Preflight {
    /// Rosetta 2 chạy được (Wine của DBox là x86_64).
    rosetta: bool,
    /// Quyền Accessibility (để gắn cửa sổ Windows vào khung DBox).
    accessibility: bool,
    /// Dung lượng trống (GB) ở nơi đặt ổ C: ảo, và mức nên có.
    free_gb: f64,
    need_gb: f64,
    macos: String,
    /// macOS 28 trở lên: Rosetta không còn chạy app Intel thông thường (docs/rosetta.md).
    macos_unsupported: bool,
}

fn rosetta_ok() -> bool {
    if !cfg!(target_arch = "aarch64") {
        return true;
    }
    Command::new("/usr/bin/arch")
        .args(["-x86_64", "/usr/bin/true"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn free_gb(path: &Path) -> f64 {
    // Thư mục chưa tồn tại (chưa tạo ổ C:): đo ở thư mục cha gần nhất còn tồn tại.
    let mut p = path.to_path_buf();
    while !p.exists() && p.pop() {}
    let out = Command::new("df").arg("-k").arg(&p).output().ok();
    out.and_then(|o| {
        let t = String::from_utf8_lossy(&o.stdout).to_string();
        t.lines().nth(1)?.split_whitespace().nth(3)?.parse::<f64>().ok()
    })
    .map(|kb| kb / 1024.0 / 1024.0)
    .unwrap_or(0.0)
}

#[tauri::command(async)]
fn preflight() -> Preflight {
    let macos = Command::new("sw_vers")
        .arg("-productVersion")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default();
    let major: u32 = macos.split('.').next().and_then(|m| m.parse().ok()).unwrap_or(0);
    Preflight {
        rosetta: rosetta_ok(),
        accessibility: dock_trusted(false),
        free_gb: free_gb(&paths::runtime_dir()),
        need_gb: 5.0,
        macos,
        macos_unsupported: major >= 28,
    }
}

/// Mở đúng trang Accessibility trong Cài đặt hệ thống.
#[tauri::command]
fn open_accessibility_settings() {
    let _ = Command::new("open")
        .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility")
        .spawn();
}

/// Xoá mục Accessibility cũ của DBox rồi xin lại. Dùng khi danh sách đã bật DBox mà vẫn báo chưa
/// có quyền: bản build ký ad-hoc mới có chữ ký khác, macOS giữ mục cũ không khớp với bản này.
#[tauri::command(async)]
fn reset_accessibility(app: tauri::AppHandle) -> bool {
    let id = app.config().identifier.clone();
    let _ = Command::new("tccutil").args(["reset", "Accessibility", &id]).output();
    dlog::info("setup", &format!("đã đặt lại quyền Accessibility của {id}"));
    dock_trusted(true)
}

/// Khởi động lại DBox (quyền Accessibility vừa cấp có lúc chỉ có hiệu lực ở lần mở sau).
#[tauri::command(async)]
fn restart_app(app: tauri::AppHandle) {
    kill_wine();
    QUIT_OK.store(true, Ordering::SeqCst);
    app.restart();
}

static PREFIX_BUSY: AtomicBool = AtomicBool::new(false);

fn prefix_ready() -> bool {
    prefix_dir().join("system.reg").exists()
}

/// Báo tiến độ thiết lập cho giao diện (sự kiện "setup-progress": step, state, message).
fn emit_setup(app: &tauri::AppHandle, state: &str, message: &str) {
    let _ = app.emit("setup-progress", serde_json::json!({ "step": "prefix", "state": state, "message": message }));
}

/// Tạo ổ C: ảo. Chạy ngoài luồng chính, báo tiến độ; không chạy chồng hai lần.
#[tauri::command(async)]
fn create_prefix(app: tauri::AppHandle) -> Result<String, String> {
    if PREFIX_BUSY.swap(true, Ordering::SeqCst) {
        return Err("Đang tạo ổ C: ảo, vui lòng chờ.".into());
    }
    emit_setup(&app, "running", "Đang tạo ổ C: ảo (khoảng một phút)…");
    dlog::info("setup", "tạo ổ C: ảo");
    let r = run_script("create-prefix.sh", &[]);
    invalidate_resolved();
    PREFIX_BUSY.store(false, Ordering::SeqCst);
    // Script có bước `|| true`: kiểm tra lại kết quả thật.
    let r = match r {
        Ok(out) if prefix_ready() => Ok(out),
        Ok(out) => Err(format!("Ổ C: ảo chưa được tạo (không thấy system.reg).\n{}", out.trim())),
        Err(e) => Err(e),
    };
    match &r {
        Ok(_) => {
            emit_setup(&app, "ok", "Đã tạo ổ C: ảo.");
            // Các bước hậu kỳ bị bỏ qua lúc khởi động vì chưa có ổ C: (xem prefix_ready).
            std::thread::spawn(|| {
                ensure_prefix_isolation();
                ensure_crash_config();
                ensure_vc_runtime_overrides();
                scan_windowed_configs();
            });
        }
        Err(e) => {
            dlog::error("setup", &format!("tạo ổ C: ảo lỗi: {e}"));
            emit_setup(&app, "error", e);
        }
    }
    r
}

/// "Tạo lại ổ C:": đổi tên ổ C: ảo hiện tại thành `<tên>.old-<giờ>` (không xoá, app và file bên
/// trong vẫn còn để lấy lại) rồi tạo ổ mới. Từ chối khi còn chương trình Windows đang chạy.
#[tauri::command(async)]
fn reset_prefix(app: tauri::AppHandle) -> Result<String, String> {
    let running = dock::user_programs();
    if !running.is_empty() {
        return Err(format!("Hãy đóng các chương trình Windows trước: {}", running.join(", ")));
    }
    kill_wine();
    let p = prefix_dir();
    let mut kept = String::new();
    if p.exists() {
        let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "prefix".into());
        let old = p.with_file_name(format!("{name}.old-{}", dlog::stamp_compact()));
        std::fs::rename(&p, &old).map_err(|e| format!("Không đổi tên được ổ C: ảo cũ: {e}"))?;
        dlog::warn("setup", &format!("ổ C: ảo cũ giữ lại ở {}", old.display()));
        kept = format!("Ổ C: ảo cũ được giữ ở {}. Xoá thư mục này khi không cần để lấy lại dung lượng.\n", old.display());
    }
    invalidate_resolved();
    create_prefix(app).map(|o| format!("{kept}{o}"))
}

#[tauri::command(async)]
// async: chạy ngoài luồng chính, để cài app (có thể mất cả phút) không làm đứng giao diện.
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

#[tauri::command(async)]
fn open_app(
    app: tauri::AppHandle,
    target: String,
    name: Option<String>,
    diag: Option<String>,
    args: Option<Vec<String>>,
    loose: Option<bool>,
) -> Result<u64, String> {
    // Thả thư mục / mở thư mục: không chạy Wine, báo giao diện mở File Manager trong app.
    if target == "filemanager" {
        fs_browse::open_in_manager(&app, args.as_ref().and_then(|a| a.first()).map(|s| s.as_str()));
        return Ok(0);
    }
    let name = name.unwrap_or_else(|| target.clone());
    let args = args.unwrap_or_default();
    start_app(app, &name, &target, &args, diag.as_deref(), loose.unwrap_or(false)).map_err(|e| {
        dlog::error("open_app", &format!("không mở được '{name}' ({target}): {e}"));
        e
    })
}

/// Mở app và theo dõi nó (log, lỗi, cửa sổ). target: lệnh có sẵn của Wine hoặc đường dẫn .exe.
fn start_app(app: tauri::AppHandle, name: &str, target: &str, args: &[String], diag: Option<&str>, loose: bool) -> Result<u64, String> {
    if target.trim().is_empty() {
        return Err("App này chưa được cài.".into());
    }
    let wine = wine_bin().ok_or("Chưa cài Wine.")?;
    apprun::set_dx11_supported(backend() == "cx");
    // Tham số tương thích theo loại app (vd tắt GPU cho app dùng CEF).
    let mut args: Vec<String> = args.to_vec();
    if Path::new(target).is_absolute() {
        let (extra, why) = importer::compat_args(Path::new(target));
        for a in extra {
            if !args.contains(&a) {
                args.push(a);
            }
        }
        if let Some(w) = why {
            dlog::info("compat", &format!("{name}: {w}"));
        }
    }
    let args = &args[..];
    // Game cài xong sau lần quét lúc khởi động (vd Garena tải FC Online) cũng được đặt trước khi
    // launcher mở nó (bấm PLAY diễn ra sau khi app này mở).
    rescan_later();
    // Có cửa sổ khi taskbar (dock.rs) thấy cửa sổ cùng pid, hoặc cùng tên file .exe
    // (launcher thường mở game ở tiến trình con; lệnh có sẵn chạy qua start.exe). Chỉ tính
    // cửa sổ của tiến trình MỚI: một bản khác của cùng app có thể đang mở sẵn.
    let before: std::collections::HashSet<i32> = dock::tasks().iter().map(|t| t.pid()).collect();
    let has_window: apprun::HasWindow = std::sync::Arc::new(move |pid, exe| {
        let names = apprun::window_exe_names(exe);
        dock::tasks().iter().any(|t| {
            t.pid() == pid
                || (!before.contains(&t.pid()) && (loose || names.contains(&t.exe().to_ascii_lowercase())))
        })
    });
    let notify: apprun::Notify = std::sync::Arc::new(move |r: &apprun::Run| {
        let _ = app.emit("app-run", r);
    });
    apprun::launch(notify, &script("run-desktop.sh"), &wine, &paths::data_dir(), name, target, args, &[], has_window, diag)
}

/// Xuất báo cáo lỗi (zip trong ~/Downloads) rồi chỉ ra nó trong Finder. run_id: chỉ lần chạy đó.
#[tauri::command(async)]
fn export_report(run_id: Option<u64>) -> Result<String, String> {
    let wine = wine_bin();
    let out = report::export(&prefix_dir(), wine.as_deref(), run_id).map_err(|e| {
        dlog::error("report", &e);
        e
    })?;
    let _ = Command::new("open").arg("-R").arg(&out).spawn();
    Ok(out.display().to_string())
}

/// Giao diện web ghi vào log của DBox (lỗi JavaScript, sự kiện quan trọng).
#[tauri::command]
fn ui_log(level: String, msg: String) {
    let msg: String = msg.chars().take(2000).collect();
    dlog::log(dlog::Level::parse(&level), "ui", &msg);
}

fn wine_proc_list() -> Vec<(i32, String)> {
    dock::wine_procs().into_iter().filter(|p| !p.exe.is_empty()).map(|p| (p.pid, p.exe)).collect()
}

/// Tắt các tiến trình Wine mồ côi (đã mất wineserver, không còn phản hồi).
#[tauri::command(async)]
fn kill_orphans(pids: Vec<i32>) -> usize {
    let n = orphan::kill_all(&prefix_dir(), &wine_proc_list(), &pids);
    dlog::warn("orphan", &format!("đã tắt {n} tiến trình mồ côi {pids:?}"));
    n
}

/// Mỗi 10 giây: tìm tiến trình Wine mồ côi, báo UI (sự kiện "wine-orphans") khi danh sách đổi.
fn watch_orphans(app: tauri::AppHandle) {
    let mut last: Vec<orphan::Orphan> = vec![];
    loop {
        std::thread::sleep(Duration::from_secs(10));
        // Game tự ghi lại cấu hình toàn màn hình (vd khi thoát): đặt lại trước lần bấm PLAY sau.
        enforce_windowed();
        let now = orphan::find(&prefix_dir(), &wine_proc_list());
        if now != last {
            if !now.is_empty() {
                let names: Vec<String> = now.iter().map(|o| format!("{} (pid {})", o.exe, o.pid)).collect();
                dlog::warn("orphan", &format!("tiến trình mồ côi (wineserver của chúng đã dừng): {}", names.join(", ")));
            }
            let _ = app.emit("wine-orphans", &now);
            last = now;
        }
    }
}

/// Người dùng thả file/thư mục vào DBox: chép vào ổ C: ảo, trả việc cần làm tiếp cho từng mục.
#[tauri::command(async)]
fn import_drop(paths: Vec<String>) -> Vec<Result<importer::Imported, String>> {
    let prefix = prefix_dir();
    paths
        .iter()
        .take(20)
        .map(|p| {
            importer::import(&prefix, Path::new(p)).map_err(|e| {
                dlog::error("import", &format!("{p}: {e}"));
                e
            })
        })
        .collect()
}

/// Các lần chạy app gần đây (mới nhất trước), kèm lỗi phát hiện được.
#[tauri::command]
fn recent_runs() -> Vec<apprun::Run> {
    apprun::recent()
}

/// Mở file log của một lần chạy (chỉ cho phép file trong thư mục log của DBox).
#[tauri::command]
fn open_log(path: String) -> Result<(), String> {
    let dir = apprun::logs_dir();
    let p = std::fs::canonicalize(&path).map_err(|e| e.to_string())?;
    let d = std::fs::canonicalize(&dir).map_err(|e| e.to_string())?;
    if !p.starts_with(&d) {
        return Err("Đường dẫn không nằm trong thư mục log của DBox.".into());
    }
    Command::new("open").args(["-a", "Console"]).arg(&p).spawn().map(|_| ()).map_err(|e| e.to_string())
}

/// Không cho ổ C: ảo nhìn thấy cả ổ cứng Mac: gỡ mọi ổ đĩa ảo trỏ tới "/" hoặc cả thư mục nhà.
/// Wine tạo sẵn "z: -> /" khi tạo ổ C: ảo mới (dlls/ntdll/unix/server.c), nên mọi chương trình
/// Windows (và hộp thoại mở file, My Computer) đọc/ghi được mọi file của người dùng. File người
/// dùng muốn dùng thì thả vào DBox: DBox chép nó vào ổ C: ảo (xem import_drop).
/// Lưu ý: Wine không phải hộp cát bảo mật; chương trình cố tình vẫn có thể gọi thẳng hệ thống
/// qua đường dẫn \\?\unix\. Việc này bỏ đường truy cập thông thường, không thay cho sandbox.
pub(crate) fn ensure_prefix_isolation() -> Vec<String> {
    let mut removed = vec![];
    if !prefix_ready() {
        return removed;
    }
    // Thư mục người dùng phải có thật trong ổ C: ảo (trình cài tạo shortcut vào Desktop; ổ C: ảo
    // tạo bằng wineboot trực tiếp có thể thiếu). Không tạo symlink ra thư mục thật của Mac.
    let user = std::env::var("USER").unwrap_or_default();
    for d in ["Desktop", "Documents", "Downloads", "Music", "Pictures", "Videos"] {
        let p = prefix_dir().join("drive_c/users").join(&user).join(d);
        if !p.exists() && prefix_dir().join("drive_c/users").exists() {
            let _ = std::fs::create_dir_all(&p);
        }
    }
    let home = std::env::var("HOME").unwrap_or_default();
    let dir = prefix_dir().join("dosdevices");
    let Ok(rd) = std::fs::read_dir(&dir) else { return removed };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        // Chỉ xét ổ đĩa dạng "x:" (bỏ "c:", và thiết bị thô "x::" do mountmgr tạo).
        if name.len() != 2 || !name.ends_with(':') || name == "c:" {
            continue;
        }
        let Ok(target) = std::fs::read_link(e.path()) else { continue };
        let t = target.to_string_lossy().trim_end_matches('/').to_string();
        if t.is_empty() || t == home.trim_end_matches('/') {
            if std::fs::remove_file(e.path()).is_ok() {
                dlog::info("prefix", &format!("đã gỡ ổ {name} (trỏ tới {})", target.display()));
                removed.push(name);
            }
        }
    }
    removed
}

/// Tắt hộp thoại crash của winedbg trong ổ C: ảo (nếu chưa tắt). Khi bật, app crash sẽ treo
/// mãi chờ một hộp thoại không hiện ra ở chế độ rootless. Chạy nền lúc DBox khởi động.
fn ensure_crash_config() {
    // Chưa có ổ C: ảo thì chưa chạy wine: Wine sẽ tự tạo ổ C: ngầm, tranh với nút "Tạo ổ C:".
    if !prefix_ready() {
        return;
    }
    let user_reg = prefix_dir().join("user.reg");
    let txt = std::fs::read_to_string(&user_reg).unwrap_or_default();
    // Không cho app đổi độ phân giải thật của Mac (app chỉ "tưởng" đã đổi). Game toàn màn hình
    // đổi chế độ màn hình làm đen màn và xáo trộn cửa sổ của các app Mac khác.
    if !txt.contains("\"EmulateModeset\"=\"y\"") {
        if let Some(mut c) = wine_cmd("wine") {
            let _ = c
                .args(["reg", "add", "HKCU\\Software\\Wine\\X11 Driver", "/v", "EmulateModeset", "/d", "y", "/f"])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
    }
    if txt.contains("\"ShowCrashDialog\"=dword:00000000") {
        return;
    }
    if let Some(mut c) = wine_cmd("wine") {
        let _ = c
            .args(["reg", "add", "HKCU\\Software\\Wine\\WineDbg", "/v", "ShowCrashDialog", "/t", "REG_DWORD", "/d", "0", "/f"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
}

/// Cho các .exe có kèm VC++ runtime thật dùng bản đó thay cho bản builtin của Wine (xem
/// importer::bundled_vc_runtime). Ghi theo tên exe trong registry nên có tác dụng cả khi exe do
/// launcher khác mở (Garena mở fclauncher.exe). Chỉ gọi regedit khi có exe chưa được đặt.
fn ensure_vc_runtime_overrides() {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if !prefix_ready() {
        return;
    }
    let found = importer::bundled_vc_runtime(&prefix_dir().join("drive_c"));
    let reg = std::fs::read_to_string(prefix_dir().join("user.reg")).unwrap_or_default().to_ascii_lowercase();
    let new: Vec<_> = found
        .into_iter()
        .filter(|(exe, _)| !reg.contains(&format!("[software\\\\wine\\\\appdefaults\\\\{exe}\\\\dlloverrides]")))
        .collect();
    if new.is_empty() {
        return;
    }
    let file = prefix_dir().join("drive_c/dbox-vcruntime.reg");
    if std::fs::write(&file, importer::vc_runtime_reg(&new)).is_err() {
        return;
    }
    if let Some(mut c) = wine_cmd("wine") {
        let ok = c
            .args(["regedit", "/S", "C:\\dbox-vcruntime.reg"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        let names: Vec<&str> = new.iter().map(|(e, _)| e.as_str()).collect();
        dlog::info("compat", &format!("dùng VC++ runtime đi kèm app (native) cho {} (ok={ok})", names.join(", ")));
    }
    let _ = std::fs::remove_file(&file);
}

/// File cấu hình game cần ép dạng cửa sổ (tìm khi quét ổ C:, xem importer::WINDOWED_RULES).
static WINDOWED_CONFIGS: std::sync::Mutex<Vec<(PathBuf, &'static str, &'static str)>> = std::sync::Mutex::new(vec![]);

/// Quét nền khi mở app, nhưng không quá một lần mỗi 30 giây và không chạy chồng nhau: việc quét
/// duyệt sâu cả ổ C: ảo, không nên chạy lại cho mỗi lần bấm mở app.
fn rescan_later() {
    static BUSY: AtomicBool = AtomicBool::new(false);
    static LAST: std::sync::Mutex<Option<Instant>> = std::sync::Mutex::new(None);
    {
        let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
        if last.map(|t| t.elapsed() < Duration::from_secs(30)).unwrap_or(false) {
            // Quét vừa xong: chỉ đặt lại các file đã biết (vài file nhỏ).
            std::thread::spawn(enforce_windowed);
            return;
        }
        if BUSY.swap(true, Ordering::SeqCst) {
            return;
        }
        *last = Some(Instant::now());
    }
    std::thread::spawn(|| {
        ensure_vc_runtime_overrides();
        scan_windowed_configs();
        BUSY.store(false, Ordering::SeqCst);
    });
}

/// Quét lại ổ C: tìm file cấu hình của các game đã biết, rồi đặt chúng về dạng cửa sổ.
fn scan_windowed_configs() {
    let drive_c = prefix_dir().join("drive_c");
    let found = importer::windowed_configs(&drive_c);
    *WINDOWED_CONFIGS.lock().unwrap_or_else(|e| e.into_inner()) = found;
    enforce_windowed();
    // Cùng lượt quét: cấu hình hiệu năng DXMT theo game (dxmt.conf cạnh exe game).
    for (path, body) in importer::dxmt_configs(&drive_c) {
        if importer::write_dxmt_conf(&path, body) {
            dlog::info("compat", &format!("cấu hình DXMT cho game: {}", path.display()));
        }
    }
}

/// Đặt lại các file cấu hình đã biết về dạng cửa sổ (chỉ đọc vài file nhỏ: gọi định kỳ được).
fn enforce_windowed() {
    let list = WINDOWED_CONFIGS.lock().unwrap_or_else(|e| e.into_inner()).clone();
    for (path, key, val) in list {
        if importer::set_ini_value(&path, key, val) {
            dlog::info("compat", &format!("ép chạy dạng cửa sổ: {} {key}={val}", path.display()));
        }
    }
}

/// Đã có quyền Accessibility (để gắn cửa sổ Wine vào DBox) chưa.
/// prompt=true: hiện hộp thoại xin quyền của hệ thống.
#[tauri::command]
fn dock_trusted(prompt: bool) -> bool {
    #[cfg(target_os = "macos")]
    {
        return dock::trusted(prompt);
    }
    #[allow(unreachable_code)]
    {
        let _ = prompt;
        true
    }
}

/// UI báo đang mở/đóng lớp phủ (Start menu, hộp thoại...).
#[tauri::command]
fn set_overlay(open: bool) {
    dock::set_overlay(open);
}

/// UI báo chiều cao thật của vùng desktop và taskbar (điểm).
#[tauri::command]
fn set_viewport(view_h: f64, taskbar_h: f64) {
    dock::set_viewport(view_h, taskbar_h);
}

/// Danh sách cửa sổ Wine hiện có (taskbar gọi khi vừa mở; sau đó nghe sự kiện "wine-windows").
#[tauri::command]
fn wine_windows() -> Vec<dock::Task> {
    dock::tasks()
}

/// Bấm vào taskbar: đưa cửa sổ đó lên trước.
#[tauri::command(async)]
fn focus_window(pid: i32, id: usize) {
    dock::focus(pid, id);
}

/// Chương trình Windows còn đang chạy (cho hộp thoại thoát).
#[tauri::command(async)]
fn running_programs() -> Vec<String> {
    dock::user_programs()
}

/// Đã đồng ý thoát: lần đóng cửa sổ / Cmd+Q tiếp theo không hỏi lại nữa.
static QUIT_OK: AtomicBool = AtomicBool::new(false);

fn wine_cmd(bin: &str) -> Option<Command> {
    let dir = wine_bin()?.parent()?.to_path_buf();
    let mut c = Command::new(dir.join(bin));
    c.env("WINEPREFIX", prefix_dir()).env("WINEDEBUG", "-all");
    Some(c)
}

/// Tắt hẳn mọi tiến trình Wine của ổ C: này.
fn kill_wine() {
    if let Some(mut c) = wine_cmd("wineserver") {
        let _ = c.arg("-k").status();
    }
}

/// Thoát DBox cùng các chương trình Windows.
/// force=false: gửi WM_CLOSE tới cửa sổ của từng chương trình (`taskkill` không /f), giống
///   người dùng bấm nút X: chương trình tự hỏi lưu file nếu cần, rồi tự đóng. Chờ tối đa
///   8 giây; nếu vẫn còn chương trình (vd đang hỏi lưu) thì trả về danh sách và KHÔNG
///   thoát. UI theo dõi tiếp và thoát khi hết chương trình.
///   (Không dùng `wineboot -e`: nó hiện hộp thoại "Waiting for Program" của Wine đè lên
///   câu hỏi lưu file sau 5 giây, và tắt nó giữa chừng thì chương trình không đóng được.)
/// force=true: tắt ngay mọi tiến trình Wine rồi thoát.
#[tauri::command(async)]
fn quit_all(app: tauri::AppHandle, force: bool) -> Result<Vec<String>, String> {
    dlog::info("quit", &format!("thoát DBox (force={force}), đang chạy: {:?}", dock::user_programs()));
    apprun::mark_all_closing();
    if !force {
        let exes = dock::user_exes();
        if !exes.is_empty() {
            if let Some(mut c) = wine_cmd("wine") {
                c.arg("taskkill");
                for e in &exes {
                    c.args(["/im", e]);
                }
                let _ = c.stdout(Stdio::null()).stderr(Stdio::null()).status();
            }
            let deadline = Instant::now() + Duration::from_secs(8);
            while Instant::now() < deadline && !dock::user_programs().is_empty() {
                std::thread::sleep(Duration::from_millis(250));
            }
        }
        let left = dock::user_programs();
        if !left.is_empty() {
            return Ok(left);
        }
    }
    kill_wine();
    QUIT_OK.store(true, Ordering::SeqCst);
    app.exit(0);
    Ok(vec![])
}


/// Có chương trình Windows đang chạy và người dùng chưa đồng ý thoát:
/// chặn lại và hỏi qua UI (sự kiện "quit-requested").
fn should_block_quit(app: &tauri::AppHandle) -> bool {
    if QUIT_OK.load(Ordering::SeqCst) {
        return false;
    }
    let progs = dock::user_programs();
    if progs.is_empty() {
        return false;
    }
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
    let _ = app.emit("quit-requested", progs);
    true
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

/// Tên hiển thị: bản chạy từ repo (dev) thêm "(dev)" để không nhầm với bản đã cài.
fn app_title() -> &'static str {
    if paths::dev_root().is_some() { "DBox (dev)" } else { "DBox" }
}

/// Menu macOS của DBox. Mục Quit mặc định của Tauri tắt app ngay (không qua
/// ExitRequested), nên dùng mục Quit riêng để hỏi trước khi đóng chương trình Windows.
fn build_menu(app: &tauri::AppHandle) -> tauri::Result<Menu<tauri::Wry>> {
    let quit = MenuItem::with_id(app, "quit", "Thoát DBox", true, Some("CmdOrCtrl+Q"))?;
    let app_menu = Submenu::with_items(
        app,
        app_title(),
        true,
        &[
            &PredefinedMenuItem::about(app, Some("Giới thiệu DBox"), None)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::hide(app, Some("Ẩn DBox"))?,
            &PredefinedMenuItem::hide_others(app, Some("Ẩn các app khác"))?,
            &PredefinedMenuItem::show_all(app, Some("Hiện tất cả"))?,
            &PredefinedMenuItem::separator(app)?,
            &quit,
        ],
    )?;
    // Cần menu Edit để Cmd+C / Cmd+V hoạt động trong giao diện web.
    let edit = Submenu::with_items(
        app,
        "Edit",
        true,
        &[
            &PredefinedMenuItem::undo(app, None)?,
            &PredefinedMenuItem::redo(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::cut(app, None)?,
            &PredefinedMenuItem::copy(app, None)?,
            &PredefinedMenuItem::paste(app, None)?,
            &PredefinedMenuItem::select_all(app, None)?,
        ],
    )?;
    let window = Submenu::with_items(
        app,
        "Window",
        true,
        &[
            &PredefinedMenuItem::minimize(app, None)?,
            &PredefinedMenuItem::maximize(app, None)?,
        ],
    )?;
    Menu::with_items(app, &[&app_menu, &edit, &window])
}

fn main() {
    // Trước mọi luồng: cho script và tiến trình con biết các thư mục của DBox (paths.rs).
    paths::export_for_scripts(cx_wine().as_deref());
    // Chế độ dòng lệnh: bộ thử độ tương thích (không mở giao diện).
    if let Some((list, out)) = compat::args() {
        let Some(wine) = wine_bin() else {
            eprintln!("Chưa cài Wine.");
            std::process::exit(2);
        };
        apprun::set_dx11_supported(backend() == "cx");
        eprintln!("Bộ chạy: {} ({})", backend(), wine.display());
        let code = compat::run(&list, out.as_deref(), &paths::data_dir(), &wine, &prefix_dir(), &script("run-desktop.sh"));
        std::process::exit(code);
    }
    tauri::Builder::default()
        // Phải đăng ký đầu tiên. Hai bản DBox cùng chạy sẽ tranh cửa sổ Wine và bản này thoát
        // sẽ giết app của bản kia: mở lần hai chỉ đưa cửa sổ đang có lên trước.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.set_focus();
            }
        }))
        .menu(build_menu)
        .on_menu_event(|app, event| {
            if event.id() == "quit" && !should_block_quit(app) {
                app.exit(0);
            }
        })
        .setup(|_app| {
            if let Some(w) = _app.get_webview_window("main") {
                let _ = w.set_title(app_title());
            }
            dock::start(_app.handle().clone());
            dlog::info("dbox", &format!("khởi động DBox {} (ổ C: ảo {})", env!("CARGO_PKG_VERSION"), prefix_dir().display()));
            std::thread::spawn(|| {
                ensure_prefix_isolation();
                ensure_crash_config();
                ensure_vc_runtime_overrides();
                scan_windowed_configs();
            });
            let h = _app.handle().clone();
            std::thread::spawn(move || watch_orphans(h));
            // Chỉ bản dev: DBOX_AUTODROP="đường dẫn;đường dẫn" giả lập thả file vào DBox (đi qua
            // đúng luồng của giao diện: sự kiện "debug-drop" -> handleDrop trong main.js).
            #[cfg(debug_assertions)]
            if let Ok(spec) = std::env::var("DBOX_AUTODROP") {
                let h = _app.handle().clone();
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_secs(5));
                    let paths: Vec<String> = spec.split(';').filter(|x| !x.trim().is_empty()).map(String::from).collect();
                    let _ = h.emit("debug-drop", paths);
                });
            }
            // Chỉ bản dev: DBOX_AUTORUN="tên|exe|tham số;tên|exe|tham số" tự mở app khi khởi
            // động, để kiểm thử luồng báo lỗi mà không cần thao tác chuột.
            #[cfg(debug_assertions)]
            if let Ok(spec) = std::env::var("DBOX_AUTORUN") {
                let h = _app.handle().clone();
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_secs(4));
                    for item in spec.split(';').filter(|x| !x.trim().is_empty()) {
                        let mut p = item.splitn(3, '|');
                        let (n, exe) = (p.next().unwrap_or("app"), p.next().unwrap_or(""));
                        let args: Vec<String> = p.next().unwrap_or("").split_whitespace().map(String::from).collect();
                        let _ = start_app(h.clone(), n, exe, &args, None, false);
                        std::thread::sleep(Duration::from_millis(500));
                    }
                });
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            // Nút đỏ đóng cửa sổ DBox.
            if let WindowEvent::CloseRequested { api, .. } = event {
                if should_block_quit(window.app_handle()) {
                    api.prevent_close();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            wine_windows,
            recent_runs,
            open_log,
            import_drop,
            importplan::import_plan,
            importplan::import_execute,
            importplan::import_cancel,
            importplan::import_pick,
            get_backend,
            set_backend,
            export_report,
            ui_log,
            kill_orphans,
            set_viewport,
            set_overlay,
            focus_window,
            running_programs,
            quit_all,
            dock_trusted,
            app_status,
            list_apps,
            setup_wine,
            create_prefix,
            provision,
            preflight,
            open_accessibility_settings,
            reset_accessibility,
            restart_app,
            reset_prefix,
            open_desktop,
            open_app,
            open_c_drive,
            fs_browse::list_dir,
            fs_browse::fm_info,
            fs_browse::open_path,
            fs_browse::reveal_in_finder,
            shortcuts::rename_shortcut,
            shortcuts::delete_shortcut,
            shortcuts::count_broken_shortcuts,
            shortcuts::clean_broken_shortcuts,
        ])
        .build(tauri::generate_context!())
        .expect("Lỗi khởi chạy DBox")
        .run(|app, event| match event {
            // Thoát do hệ thống yêu cầu (vd đóng cửa sổ cuối cùng). code = Some(..) là do
            // chính DBox gọi app.exit() sau khi đã hỏi, nên không chặn lại.
            RunEvent::ExitRequested { code: None, api, .. } => {
                if should_block_quit(app) {
                    api.prevent_exit();
                }
            }
            // Không để Wine chạy ngầm sau khi DBox đã thoát.
            RunEvent::Exit => kill_wine(),
            _ => {}
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bo_ma_mau_ansi() {
        assert_eq!(strip_ansi("\u{1b}[1;31m[DBox]\u{1b}[0m lỗi tiếng Việt"), "[DBox] lỗi tiếng Việt");
        assert_eq!(strip_ansi("không có mã màu"), "không có mã màu");
    }

    #[test]
    fn dung_luong_trong_va_rosetta() {
        // Thư mục chưa tồn tại: đo ở thư mục cha gần nhất.
        assert!(free_gb(Path::new("/tmp/dbox-khong-ton-tai/a/b")) > 0.0);
        let _ = rosetta_ok(); // không panic; kết quả tuỳ máy
    }
}
