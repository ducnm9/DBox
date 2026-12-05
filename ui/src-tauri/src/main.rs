// DBox - Rust layer connecting the UI to the engine scripts (scripts/*.sh).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

// DBox only runs on macOS (Wine Cocoa driver + Accessibility API).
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

/// Find the repo root directory (contains scripts/config.sh).
fn script(name: &str) -> PathBuf {
    paths::resources().join("scripts").join(name)
}

/// Run a script, wait for it to finish, return stdout+stderr. Errors if exit != 0.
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

/// Strip ANSI color codes (ESC [ ... m) from script output: the UI doesn't understand them and shows garbage.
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

/// Run a script in the background (for the long Wine install step), write a log, return immediately.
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
    /// Running from the repo (dev): manual buttons like "Cài Wine" are still available. The DBox.app build ships with Wine.
    dev: bool,
}

/// The selected Wine backend: "staging" (Wine Staging) or "cx" (Wine built from CrossOver source
/// + DXMT, with D3D10/11). The choice is stored in runtime/backend; DBOX_BACKEND overrides it. If the selected backend is
/// missing, the other one is used; if none is selected, cx is preferred (the release build only ships cx). Same as scripts/config.sh.
fn backend() -> String {
    resolved().backend
}

/// Wine selection result, cached for a few seconds: backend(), prefix_dir(), wine_bin() are called very often
/// (every command, every monitoring loop) and each call reads files + walks directories. Cleared when the backend changes.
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

/// Latest built CrossOver Wine (runtime/wine-cx-<version>/bin/wine).
fn cx_wine() -> Option<PathBuf> {
    resolved().cx
}

fn find_cx_wine() -> Option<PathBuf> {
    // Dev build: the repo's runtime/. Release build: the runtime/ bundled in DBox.app.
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

/// Wine Staging (Gcenx build): runtime/wine-staging (scripts/setup-wine.sh) or already installed on the machine.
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
    /// Whether a built CrossOver Wine is available to switch to.
    cx_available: bool,
    /// Whether both backends are available to switch between (the release build only ships cx).
    can_switch: bool,
}

#[tauri::command]
fn get_backend() -> BackendInfo {
    let cx = cx_wine().is_some();
    BackendInfo { current: backend(), cx_available: cx, can_switch: cx && staging_wine().is_some() }
}

/// Switch backend. Only allowed when no Windows program is running (the two backends use two different virtual C: drives;
/// a running app belongs to the old virtual C: drive).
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
    // The new backend's virtual C: drive also must not see the whole Mac disk, and must not open the crash dialog.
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
    launch: String, // argument passed to open_app
    /// Extra arguments for the command (e.g. shortcut: start C:\...\x.lnk).
    args: Vec<String>,
    /// Treat the windows of every new Windows process as belonging to this launch (shortcut, installer).
    loose: bool,
    /// Icon type for desktop: "" | "lnk" | "exe" | "folder".
    icon: String,
    /// Unix path of the original shortcut/file (empty for built-in/catalog apps).
    path: String,
    /// Shortcut whose target no longer exists.
    broken: bool,
    /// Group in the Start menu: "tools" (Windows tools) | "mine" (My apps).
    group: String,
    /// Folder containing the target (C:\... form) for "Open file location". Empty if none.
    location: String,
    /// Uninstall command if found: (target, args).
    uninstall: Option<(String, Vec<String>)>,
}

const BUILTINS: &[(&str, &str)] = &[
    ("Notepad", "notepad"),
    ("WordPad", "wordpad"),
    ("Trình quản lý file Wine (nâng cao)", "winefile"),
    ("Control Panel", "control"),
    // wineconsole opens cmd in its own window; a bare "cmd" runs in the background (output goes to the log file).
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

    // Read the free app catalog.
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
            // Only treat as installed when an .exe is found in the C: drive. (Having an installer in dl/
            // does not mean installed: previously the icon looked installed but clicking it
            // opened File Manager because there was nothing to run.)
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
    // Icons from the Windows Desktop: shortcuts created by installers, .exe files, folders the user dropped in.
    // Skip entries with the same name as a built-in icon (e.g. Notepad.lnk, Firefox.lnk created by the Firefox installer).
    // "My Computer" is the display name of File Manager on the desktop.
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

/// Find the .exe path (unix path) of a catalog app if installed. None if not found.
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

/// Pre-use check result (first-run setup screen).
#[derive(Serialize)]
struct Preflight {
    /// Rosetta 2 can run (DBox's Wine is x86_64).
    rosetta: bool,
    /// Accessibility permission (to attach Windows windows to the DBox frame).
    accessibility: bool,
    /// Free disk space (GB) where the virtual C: drive lives, and the recommended amount.
    free_gb: f64,
    need_gb: f64,
    macos: String,
    /// macOS 28 or later: Rosetta no longer runs regular Intel apps (docs/rosetta.md).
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
    // Directory does not exist yet (C: drive not created): measure the nearest existing parent directory.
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

/// Open the Accessibility page in System Settings.
#[tauri::command]
fn open_accessibility_settings() {
    let _ = Command::new("open")
        .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility")
        .spawn();
}

/// Remove DBox's old Accessibility entry and request it again. Used when the list already has DBox enabled but it still reports
/// no permission: a new ad-hoc signed build has a different signature, and macOS keeps the old entry that does not match this build.
#[tauri::command(async)]
fn reset_accessibility(app: tauri::AppHandle) -> bool {
    let id = app.config().identifier.clone();
    let _ = Command::new("tccutil").args(["reset", "Accessibility", &id]).output();
    dlog::info("setup", &format!("đã đặt lại quyền Accessibility của {id}"));
    dock_trusted(true)
}

/// Restart DBox (a newly granted Accessibility permission sometimes only takes effect on the next launch).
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

/// Report setup progress to the UI (event "setup-progress": step, state, message).
fn emit_setup(app: &tauri::AppHandle, state: &str, message: &str) {
    let _ = app.emit("setup-progress", serde_json::json!({ "step": "prefix", "state": state, "message": message }));
}

/// Create the virtual C: drive. Runs off the main thread, reports progress; does not run twice concurrently.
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
    // The script has `|| true` steps: re-check the real result.
    let r = match r {
        Ok(out) if prefix_ready() => Ok(out),
        Ok(out) => Err(format!("Ổ C: ảo chưa được tạo (không thấy system.reg).\n{}", out.trim())),
        Err(e) => Err(e),
    };
    match &r {
        Ok(_) => {
            emit_setup(&app, "ok", "Đã tạo ổ C: ảo.");
            // Post-setup steps were skipped at startup because there was no C: drive yet (see prefix_ready).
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

/// "Recreate C:": rename the current virtual C: drive to `<name>.old-<time>` (not deleted, apps and files
/// inside remain so they can be recovered) then create a new one. Refused while a Windows program is running.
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
// async: runs off the main thread, so installing an app (can take minutes) does not freeze the UI.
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
    // Dropped folder / open folder: do not run Wine, tell the UI to open File Manager in the app.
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

/// Open an app and monitor it (log, errors, windows). target: a built-in Wine command or an .exe path.
fn start_app(app: tauri::AppHandle, name: &str, target: &str, args: &[String], diag: Option<&str>, loose: bool) -> Result<u64, String> {
    if target.trim().is_empty() {
        return Err("App này chưa được cài.".into());
    }
    let wine = wine_bin().ok_or("Chưa cài Wine.")?;
    apprun::set_dx11_supported(backend() == "cx");
    // Compatibility arguments per app type (e.g. disable GPU for apps using CEF).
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
    // Games installed after the startup scan (e.g. Garena downloading FC Online) are also configured before
    // the launcher opens them (the PLAY click happens after this app opens).
    rescan_later();
    // Has a window when the taskbar (dock.rs) sees a window with the same pid, or the same .exe file name
    // (a launcher usually opens the game in a child process; built-in commands run via start.exe). Only counts
    // windows of NEW processes: another instance of the same app may already be open.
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

/// Export an error report (zip in ~/Downloads) then reveal it in Finder. run_id: only that run.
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

/// The web UI writes to DBox's log (JavaScript errors, important events).
#[tauri::command]
fn ui_log(level: String, msg: String) {
    let msg: String = msg.chars().take(2000).collect();
    dlog::log(dlog::Level::parse(&level), "ui", &msg);
}

/// (pid, exe name) of Windows processes. The `ps` process does not give the exe name (fczf.exe opened by
/// Garena shows as "-garenaToken ..."), so it is named after the program file it maps.
fn wine_proc_list() -> Vec<(i32, String)> {
    let procs = dock::wine_procs();
    orphan::forget_exe_names(&procs.iter().map(|p| p.pid).collect::<Vec<_>>());
    procs
        .into_iter()
        .filter_map(|p| {
            let exe = if p.exe.is_empty() { orphan::exe_name(p.pid)? } else { p.exe };
            Some((p.pid, exe))
        })
        .collect()
}

/// Kill orphan Wine processes (wineserver lost) or leftover ones (game anti-cheat that has exited).
#[tauri::command(async)]
fn kill_orphans(pids: Vec<i32>) -> usize {
    let n = orphan::kill_all(&prefix_dir(), &wine_proc_list(), importer::LEFTOVER_RULES, &pids);
    dlog::warn("orphan", &format!("đã tắt {n} tiến trình mồ côi/còn sót {pids:?}"));
    n
}

/// Every 10 seconds: find orphan or leftover Wine processes, notify the UI (event "wine-orphans") when
/// the list changes.
fn watch_orphans(app: tauri::AppHandle) {
    let mut last: Vec<orphan::Orphan> = vec![];
    loop {
        std::thread::sleep(Duration::from_secs(10));
        // The game rewrites its fullscreen config itself (e.g. on exit): reset it before the next PLAY click.
        enforce_windowed();
        let now = orphan::find_all(&prefix_dir(), &wine_proc_list(), importer::LEFTOVER_RULES);
        if now != last {
            if !now.is_empty() {
                let names: Vec<String> = now.iter().map(|o| format!("{} (pid {}, {})", o.exe, o.pid, o.reason)).collect();
                dlog::warn("orphan", &format!("tiến trình mồ côi/còn sót: {}", names.join(", ")));
            }
            let _ = app.emit("wine-orphans", &now);
            last = now;
        }
    }
}

/// The user dropped files/folders into DBox: copy into the virtual C: drive, return what to do next for each item.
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

/// Recent app runs (newest first), with detected errors.
#[tauri::command]
fn recent_runs() -> Vec<apprun::Run> {
    apprun::recent()
}

/// Open a run's log file (only files in DBox's log directory are allowed).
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

/// Do not let the virtual C: drive see the whole Mac disk: remove every virtual drive pointing to "/" or the whole home directory.
/// Wine creates "z: -> /" when creating a new virtual C: drive (dlls/ntdll/unix/server.c), so every Windows
/// program (and file open dialogs, My Computer) can read/write all of the user's files. Files the user
/// wants to use should be dropped into DBox: DBox copies them into the virtual C: drive (see import_drop).
/// Note: Wine is not a security sandbox; a program can still deliberately call the system directly
/// via the \\?\unix\ path. This removes the usual access path; it does not replace a sandbox.
pub(crate) fn ensure_prefix_isolation() -> Vec<String> {
    let mut removed = vec![];
    if !prefix_ready() {
        return removed;
    }
    // The user folders must really exist in the virtual C: drive (installers create shortcuts on the Desktop; a virtual C: drive
    // created directly by wineboot may lack them). Do not create symlinks to real Mac folders.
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
        // Only consider drives of the form "x:" (skip "c:" and the raw device "x::" created by mountmgr).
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

/// Disable winedbg's crash dialog in the virtual C: drive (if not already disabled). When enabled, a crashed app hangs
/// forever waiting for a dialog that never appears in rootless mode. Runs in the background at DBox startup.
fn ensure_crash_config() {
    // No virtual C: drive yet means do not run wine: Wine would silently create a C: drive itself, racing with the "Tạo ổ C:" button.
    if !prefix_ready() {
        return;
    }
    let user_reg = prefix_dir().join("user.reg");
    let txt = std::fs::read_to_string(&user_reg).unwrap_or_default();
    // Do not let apps change the Mac's real resolution (apps only "think" it changed). Fullscreen games
    // changing display mode blacken the screen and scramble the windows of other Mac apps.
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

/// Let .exe files that ship a real VC++ runtime use it instead of Wine's builtin one (see
/// importer::bundled_vc_runtime). Written per exe name in the registry, so it also works when the exe is opened by a
/// different launcher (Garena opens fclauncher.exe). Only calls regedit when some exe is not yet set.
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

/// Game config files that need to be forced to windowed mode (found when scanning the C: drive, see importer::WINDOWED_RULES).
static WINDOWED_CONFIGS: std::sync::Mutex<Vec<(PathBuf, &'static str, &'static str)>> = std::sync::Mutex::new(vec![]);

/// Background scan when opening an app, but at most once per 30 seconds and not overlapping: the scan
/// walks the whole virtual C: drive deeply and should not rerun on every app open.
fn rescan_later() {
    static BUSY: AtomicBool = AtomicBool::new(false);
    static LAST: std::sync::Mutex<Option<Instant>> = std::sync::Mutex::new(None);
    {
        let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
        if last.map(|t| t.elapsed() < Duration::from_secs(30)).unwrap_or(false) {
            // Scan just finished: only reapply the known files (a few small files).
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

/// Rescan the C: drive for known games' config files, then set them to windowed mode.
fn scan_windowed_configs() {
    let drive_c = prefix_dir().join("drive_c");
    let found = importer::windowed_configs(&drive_c);
    *WINDOWED_CONFIGS.lock().unwrap_or_else(|e| e.into_inner()) = found;
    enforce_windowed();
    // Same scan pass: per-game DXMT performance config (dxmt.conf next to the game exe).
    for (path, body) in importer::dxmt_configs(&drive_c) {
        if importer::write_dxmt_conf(&path, body) {
            dlog::info("compat", &format!("cấu hình DXMT cho game: {}", path.display()));
        }
    }
}

/// Reapply the known config files to windowed mode (only reads a few small files: safe to call periodically).
fn enforce_windowed() {
    let list = WINDOWED_CONFIGS.lock().unwrap_or_else(|e| e.into_inner()).clone();
    for (path, key, val) in list {
        if importer::set_ini_value(&path, key, val) {
            dlog::info("compat", &format!("ép chạy dạng cửa sổ: {} {key}={val}", path.display()));
        }
    }
}

/// Whether Accessibility permission (to attach Wine windows to DBox) is granted.
/// prompt=true: show the system permission request dialog.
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

/// The UI reports opening/closing an overlay (Start menu, dialogs...).
#[tauri::command]
fn set_overlay(open: bool) {
    dock::set_overlay(open);
}

/// The UI reports the real height of the desktop area and taskbar (points).
#[tauri::command]
fn set_viewport(view_h: f64, taskbar_h: f64) {
    dock::set_viewport(view_h, taskbar_h);
}

/// List of current Wine windows (the taskbar calls it on open; afterwards it listens to the "wine-windows" event).
#[tauri::command]
fn wine_windows() -> Vec<dock::Task> {
    dock::tasks()
}

/// Click on the taskbar: bring that window to the front.
#[tauri::command(async)]
fn focus_window(pid: i32, id: usize) {
    dock::focus(pid, id);
}

/// Windows programs still running (for the quit dialog).
#[tauri::command(async)]
fn running_programs() -> Vec<String> {
    dock::user_programs()
}

/// Quit confirmed: the next window close / Cmd+Q does not ask again.
static QUIT_OK: AtomicBool = AtomicBool::new(false);

fn wine_cmd(bin: &str) -> Option<Command> {
    let dir = wine_bin()?.parent()?.to_path_buf();
    let mut c = Command::new(dir.join(bin));
    c.env("WINEPREFIX", prefix_dir()).env("WINEDEBUG", "-all");
    Some(c)
}

/// Kill every Wine process of this C: drive.
fn kill_wine() {
    if let Some(mut c) = wine_cmd("wineserver") {
        let _ = c.arg("-k").status();
    }
}

/// Quit DBox along with the Windows programs.
/// force=false: send WM_CLOSE to each program's windows (`taskkill` without /f), like the
///   user clicking the X button: the program asks to save files if needed, then closes itself. Waits at most
///   8 seconds; if programs remain (e.g. asking to save) return the list and do NOT
///   quit. The UI keeps monitoring and quits when no programs remain.
///   (Do not use `wineboot -e`: after 5 seconds it shows Wine's "Waiting for Program" dialog over the
///   save-file prompt, and killing it midway leaves the program unable to close.)
/// force=true: kill every Wine process immediately, then quit.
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


/// Windows programs are running and the user has not agreed to quit:
/// block and ask via the UI (event "quit-requested").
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
    // Open the virtual C: drive in Finder (the folder holding "Windows" files).
    let d = prefix_dir().join("drive_c");
    Command::new("open")
        .arg(&d)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Display name: the repo (dev) build adds "(dev)" to avoid confusion with the installed build.
fn app_title() -> &'static str {
    if paths::dev_root().is_some() { "DBox (dev)" } else { "DBox" }
}

/// DBox's macOS menu. Tauri's default Quit item exits the app immediately (without going through
/// ExitRequested), so use a custom Quit item to ask before closing Windows programs.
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
    // The Edit menu is needed for Cmd+C / Cmd+V to work in the web UI.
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
    // Before any thread: tell scripts and child processes DBox's directories (paths.rs).
    paths::export_for_scripts(cx_wine().as_deref());
    // Command-line mode: compatibility test suite (no UI).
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
        // Must be registered first. Two DBox instances running together would fight over Wine windows, and quitting this one
        // would kill the other's apps: a second launch only brings the existing window to the front.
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
            // Dev build only: DBOX_AUTODROP="path;path" simulates dropping files into DBox (goes through
            // the UI's exact flow: event "debug-drop" -> handleDrop in main.js).
            #[cfg(debug_assertions)]
            if let Ok(spec) = std::env::var("DBOX_AUTODROP") {
                let h = _app.handle().clone();
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_secs(5));
                    let paths: Vec<String> = spec.split(';').filter(|x| !x.trim().is_empty()).map(String::from).collect();
                    let _ = h.emit("debug-drop", paths);
                });
            }
            // Dev build only: DBOX_AUTORUN="name|exe|args;name|exe|args" auto-opens apps at startup,
            // to test the error reporting flow without mouse input.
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
            // The red button closes the DBox window.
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
            // Exit requested by the system (e.g. closing the last window). code = Some(..) means
            // DBox itself called app.exit() after asking, so do not block it.
            RunEvent::ExitRequested { code: None, api, .. } => {
                if should_block_quit(app) {
                    api.prevent_exit();
                }
            }
            // Do not leave Wine running in the background after DBox has exited.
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
        // Directory does not exist yet: measure the nearest parent directory.
        assert!(free_gb(Path::new("/tmp/dbox-khong-ton-tai/a/b")) > 0.0);
        let _ = rosetta_ok(); // does not panic; result depends on the machine
    }
}
