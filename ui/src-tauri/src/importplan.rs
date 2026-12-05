// Import files into DBox in two steps: PLAN (classify, no disk access) then EXECUTE
// (copy/extract, with progress and cancel). The UI shows the plan so the user can confirm/change the action
// between the two steps (ui/src/import-dialog.js).
//
// Action for each item:
//   install  copy into Downloads\DBox then run as an installer
//   run      copy into Downloads\DBox then run (no icon on the desktop)
//   desktop  copy to the Desktop (as an icon); an .exe is also run
//   extract  extract the .zip into Downloads\DBox\<name>\
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::Emitter;

use crate::importer::{ext_of, launch_for_dir, looks_like_installer, run_exe, stem_of, to_windows, unique, user_dir, Imported, Launch};

/// Maximum number of items per import.
pub const MAX_ITEMS: usize = 20;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct PlanItem {
    pub source: String,
    pub name: String,
    /// installer | msi | app | zip | folder | script | unsupported
    pub kind: String,
    /// The selected action (one of `options`).
    pub action: String,
    /// Actions allowed for this kind.
    pub options: Vec<String>,
    /// Destination folder in the virtual C: drive, Windows form, for each action in `options`.
    pub dests: Vec<String>,
    /// Size (bytes); for a folder, the total of the files inside.
    pub size: u64,
    /// Skip this item when executing (on by default for unsupported files and .bat/.cmd).
    pub skip: bool,
    pub warning: Option<String>,
    pub error: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Plan {
    pub items: Vec<PlanItem>,
    /// Number of items dropped because they exceed the MAX_ITEMS limit.
    pub dropped: usize,
    pub max: usize,
}

#[derive(Serialize, Clone, Debug)]
pub struct ItemResult {
    pub source: String,
    pub name: String,
    /// ok | error | cancelled | skipped
    pub state: String,
    pub imported: Option<Imported>,
    pub error: Option<String>,
}

fn dir_size(p: &Path) -> u64 {
    let Ok(m) = std::fs::symlink_metadata(p) else { return 0 };
    if m.is_dir() {
        std::fs::read_dir(p).map(|rd| rd.flatten().map(|e| dir_size(&e.path())).sum()).unwrap_or(0)
    } else {
        m.len()
    }
}

/// Destination folder (Unix) of an action.
fn dest_dir(prefix: &Path, action: &str) -> PathBuf {
    let home = user_dir(prefix);
    match action {
        "desktop" => home.join("Desktop"),
        _ => home.join("Downloads/DBox"),
    }
}

fn win_dir(prefix: &Path, action: &str) -> String {
    let d = dest_dir(prefix, action);
    format!("{}\\", to_windows(prefix, &d).unwrap_or_default())
}

/// Classify a path. Read-only, writes nothing.
pub fn classify(prefix: &Path, src: &Path) -> PlanItem {
    let src = match std::fs::symlink_metadata(src) {
        Ok(m) if m.file_type().is_symlink() => std::fs::canonicalize(src).unwrap_or_else(|_| src.to_path_buf()),
        _ => src.to_path_buf(),
    };
    let source = src.display().to_string();
    let name = src.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| source.clone());
    let mut it = PlanItem {
        source,
        name: name.clone(),
        kind: "unsupported".into(),
        action: String::new(),
        options: vec![],
        dests: vec![],
        size: 0,
        skip: true,
        warning: None,
        error: None,
    };
    let meta = match std::fs::metadata(&src) {
        Ok(m) => m,
        Err(e) => {
            it.error = Some(format!("Không đọc được {name}: {e}"));
            return it;
        }
    };
    it.size = if meta.is_dir() { dir_size(&src) } else { meta.len() };
    let ext = ext_of(&src);
    let (kind, default, options): (&str, &str, &[&str]) = if meta.is_dir() {
        ("folder", "desktop", &["desktop"])
    } else if ext == "msi" {
        ("msi", "install", &["install"])
    } else if ext == "exe" {
        if looks_like_installer(&src) {
            ("installer", "install", &["install", "run", "desktop"])
        } else {
            ("app", "desktop", &["desktop", "run", "install"])
        }
    } else if ext == "zip" {
        ("zip", "extract", &["extract", "desktop"])
    } else if ext == "bat" || ext == "cmd" {
        ("script", "run", &["run"])
    } else {
        it.error = Some(format!("{name}: DBox chỉ nhận file .exe, .msi, .zip, .bat/.cmd hoặc thư mục."));
        return it;
    };
    it.kind = kind.into();
    it.action = default.into();
    it.options = options.iter().map(|s| s.to_string()).collect();
    it.dests = options.iter().map(|a| win_dir(prefix, a)).collect();
    it.skip = false;
    if kind == "script" {
        it.skip = true; // must be turned on deliberately
        it.warning = Some("File .bat/.cmd có thể chạy lệnh bất kỳ trong ổ C: ảo. Chỉ chạy nếu bạn tin nguồn của file.".into());
    }
    it
}

/// Plan the dropped/selected paths. No side effects.
pub fn plan(prefix: &Path, paths: &[String]) -> Plan {
    let items = paths.iter().take(MAX_ITEMS).map(|p| classify(prefix, Path::new(p))).collect();
    Plan { items, dropped: paths.len().saturating_sub(MAX_ITEMS), max: MAX_ITEMS }
}

pub enum Outcome {
    Cancelled,
    Failed(String),
}

/// Ensure `p` is inside the prefix's drive_c (the nearest existing part is canonicalized).
fn ensure_in_drive_c(prefix: &Path, p: &Path) -> Result<(), String> {
    let root = std::fs::canonicalize(prefix.join("drive_c")).map_err(|e| e.to_string())?;
    let mut probe = p;
    let real = loop {
        if let Ok(c) = std::fs::canonicalize(probe) {
            break c;
        }
        probe = probe.parent().ok_or("Đường dẫn đích không hợp lệ")?;
    };
    if real.starts_with(&root) {
        Ok(())
    } else {
        Err("Đích nằm ngoài ổ C: ảo.".into())
    }
}

/// Run `cmd` and track progress by measuring the size of `watch`. On cancel, kill the process.
fn run_watched(
    mut cmd: Command,
    watch: &Path,
    cancel: &AtomicBool,
    on_progress: &dyn Fn(u64),
) -> Result<bool, Outcome> {
    let mut child = cmd.stdout(Stdio::null()).stderr(Stdio::null()).spawn().map_err(|e| Outcome::Failed(e.to_string()))?;
    let mut last = std::time::Instant::now() - Duration::from_secs(1);
    loop {
        if cancel.load(Ordering::SeqCst) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(Outcome::Cancelled);
        }
        match child.try_wait() {
            Ok(Some(st)) => return Ok(st.success()),
            Ok(None) => {}
            Err(e) => return Err(Outcome::Failed(e.to_string())),
        }
        if last.elapsed() >= Duration::from_millis(300) {
            on_progress(dir_size(watch));
            last = std::time::Instant::now();
        }
        std::thread::sleep(Duration::from_millis(60));
    }
}

fn remove_path(p: &Path) {
    if p.is_dir() && !p.is_symlink() {
        let _ = std::fs::remove_dir_all(p);
    } else {
        let _ = std::fs::remove_file(p);
    }
}

/// Copy (APFS clone if possible). On cancel or error, delete the partial copy.
fn copy_watched(src: &Path, dest: &Path, cancel: &AtomicBool, on_progress: &dyn Fn(u64)) -> Result<(), Outcome> {
    if let Some(d) = dest.parent() {
        std::fs::create_dir_all(d).map_err(|e| Outcome::Failed(e.to_string()))?;
    }
    for clone in [true, false] {
        let mut c = Command::new("/bin/cp");
        if clone {
            c.arg("-c");
        }
        c.arg("-R").arg(src).arg(dest);
        match run_watched(c, dest, cancel, on_progress) {
            Ok(true) => return Ok(()),
            Ok(false) => remove_path(dest),
            Err(o) => {
                remove_path(dest);
                return Err(o);
            }
        }
    }
    Err(Outcome::Failed(format!("Không chép được {}", src.display())))
}

/// Execute a planned item. `on_progress(bytes_done)`; the total is `item.size`.
pub fn execute_item(prefix: &Path, item: &PlanItem, cancel: &AtomicBool, on_progress: &dyn Fn(u64)) -> Result<Imported, Outcome> {
    // Classify again: do not trust the plan from the UI, only take the action if this kind allows it.
    let fresh = classify(prefix, Path::new(&item.source));
    if let Some(e) = fresh.error {
        return Err(Outcome::Failed(e));
    }
    if !fresh.options.contains(&item.action) {
        return Err(Outcome::Failed(format!("Hành động '{}' không áp dụng cho {}", item.action, fresh.name)));
    }
    let src = PathBuf::from(&fresh.source);
    let name = fresh.name.clone();
    let action = item.action.as_str();
    let dir = dest_dir(prefix, action);
    ensure_in_drive_c(prefix, &dir).map_err(Outcome::Failed)?;
    let fail = |m: &str| Outcome::Failed(m.to_string());

    let (kind, dest, launch, message): (&str, PathBuf, Option<Launch>, String) = match (fresh.kind.as_str(), action) {
        ("folder", _) | ("zip", "desktop") => {
            let is_zip = fresh.kind == "zip";
            let dest = unique(&dir, &if is_zip { stem_of(&src) } else { name.clone() });
            if is_zip {
                extract_watched(&src, &dest, cancel, on_progress)?;
            } else {
                copy_watched(&src, &dest, cancel, on_progress)?;
            }
            let (l, m) = launch_for_dir(prefix, &dest);
            // No installer: leave it on the Desktop as an icon, do not open it.
            let installer = l.as_ref().map(|l| l.loose).unwrap_or(false);
            let msg = if installer { m } else { "Đã thêm vào màn hình".into() };
            (if is_zip { "zip" } else { "folder" }, dest, if installer { l } else { None }, msg)
        }
        ("zip", _) => {
            let dest = unique(&dir, &stem_of(&src));
            extract_watched(&src, &dest, cancel, on_progress)?;
            let (l, m) = launch_for_dir(prefix, &dest);
            ("zip", dest, l, m)
        }
        ("msi", _) => {
            let dest = unique(&dir, &name);
            copy_watched(&src, &dest, cancel, on_progress)?;
            let w = to_windows(prefix, &dest).ok_or_else(|| fail("đích nằm ngoài ổ C:"))?;
            let l = Launch { name: stem_of(&src), target: "msiexec".into(), args: vec!["/i".into(), w], loose: true };
            ("msi", dest, Some(l), "Chạy trình cài đặt .msi".into())
        }
        ("script", _) => {
            let dest = unique(&dir, &name);
            copy_watched(&src, &dest, cancel, on_progress)?;
            let w = to_windows(prefix, &dest).ok_or_else(|| fail("đích nằm ngoài ổ C:"))?;
            let l = Launch { name: stem_of(&src), target: "cmd".into(), args: vec!["/c".into(), w], loose: false };
            ("script", dest, Some(l), "Chạy script".into())
        }
        (_, act) => {
            // .exe: installer | app
            let dest = unique(&dir, &name);
            copy_watched(&src, &dest, cancel, on_progress)?;
            let (loose, msg) = match act {
                "install" => (true, "Chạy trình cài đặt"),
                "run" => (false, "Đã chép và mở"),
                _ => (false, "Đã thêm vào màn hình và mở"),
            };
            (fresh.kind.as_str(), dest.clone(), Some(run_exe(&dest, loose)), msg.into())
        }
    };
    crate::dlog::info("import", &format!("{kind}/{action}: {} -> {}", src.display(), dest.display()));
    Ok(Imported {
        source: fresh.source,
        kind: kind.into(),
        win_path: to_windows(prefix, &dest).unwrap_or_default(),
        dest: dest.display().to_string(),
        launch,
        message,
    })
}

fn extract_watched(src: &Path, dest: &Path, cancel: &AtomicBool, on_progress: &dyn Fn(u64)) -> Result<(), Outcome> {
    std::fs::create_dir_all(dest).map_err(|e| Outcome::Failed(e.to_string()))?;
    let mut c = Command::new("/usr/bin/ditto");
    c.args(["-x", "-k"]).arg(src).arg(dest);
    match run_watched(c, dest, cancel, on_progress) {
        Ok(true) => Ok(()),
        Ok(false) => {
            remove_path(dest);
            Err(Outcome::Failed(format!("Không giải nén được {}", src.file_name().unwrap_or_default().to_string_lossy())))
        }
        Err(o) => {
            remove_path(dest);
            Err(o)
        }
    }
}

/// Version without progress or cancel: for the old import path (importer::import).
pub fn import_one(prefix: &Path, src: &Path) -> Result<Imported, String> {
    let mut it = classify(prefix, src);
    if let Some(e) = it.error.take() {
        // Keep the old behavior: an unsupported file returns Ok(kind "unsupported"), a missing one returns Err.
        if it.kind == "unsupported" && src.exists() {
            return Ok(Imported { source: it.source, kind: "unsupported".into(), dest: String::new(), win_path: String::new(), launch: None, message: e });
        }
        return Err(e);
    }
    let cancel = AtomicBool::new(false);
    execute_item(prefix, &it, &cancel, &|_| {}).map_err(|o| match o {
        Outcome::Cancelled => "Đã huỷ".to_string(),
        Outcome::Failed(e) => e,
    })
}

// ---- Tauri commands ---------------------------------------------------------------

static CANCEL: AtomicBool = AtomicBool::new(false);
static RUNNING: AtomicBool = AtomicBool::new(false);

#[tauri::command(async)]
pub fn import_plan(paths: Vec<String>) -> Plan {
    plan(&crate::prefix_dir(), &paths)
}

/// Report progress ("import-progress" event).
fn emit(app: &tauri::AppHandle, index: usize, total: usize, name: &str, state: &str, done: u64, bytes: u64) {
    let _ = app.emit(
        "import-progress",
        serde_json::json!({ "index": index, "total": total, "name": name, "state": state, "done": done, "bytes": bytes }),
    );
}

#[tauri::command(async)]
pub fn import_execute(app: tauri::AppHandle, plan: Plan) -> Result<Vec<ItemResult>, String> {
    if RUNNING.swap(true, Ordering::SeqCst) {
        return Err("Đang có một lần nhập khác chạy.".into());
    }
    CANCEL.store(false, Ordering::SeqCst);
    let prefix = crate::prefix_dir();
    let todo: Vec<&PlanItem> = plan.items.iter().take(MAX_ITEMS).collect();
    let total = todo.len();
    let mut out = vec![];
    for (i, item) in todo.iter().enumerate() {
        let mk = |state: &str, imported: Option<Imported>, error: Option<String>| ItemResult {
            source: item.source.clone(),
            name: item.name.clone(),
            state: state.into(),
            imported,
            error,
        };
        if item.skip {
            out.push(mk("skipped", None, None));
            continue;
        }
        if CANCEL.load(Ordering::SeqCst) {
            out.push(mk("cancelled", None, None));
            continue;
        }
        emit(&app, i, total, &item.name, "running", 0, item.size);
        let prog = |done: u64| emit(&app, i, total, &item.name, "running", done, item.size);
        match execute_item(&prefix, item, &CANCEL, &prog) {
            Ok(imp) => {
                emit(&app, i, total, &item.name, "ok", item.size, item.size);
                out.push(mk("ok", Some(imp), None));
            }
            Err(Outcome::Cancelled) => {
                emit(&app, i, total, &item.name, "cancelled", 0, item.size);
                out.push(mk("cancelled", None, None));
            }
            Err(Outcome::Failed(e)) => {
                crate::dlog::error("import", &format!("{}: {e}", item.source));
                emit(&app, i, total, &item.name, "error", 0, item.size);
                out.push(mk("error", None, Some(e)));
            }
        }
    }
    RUNNING.store(false, Ordering::SeqCst);
    Ok(out)
}

#[tauri::command]
pub fn import_cancel() {
    CANCEL.store(true, Ordering::SeqCst);
}

/// macOS file picker ("Open file…"). Returns the list of paths; returns empty on cancel.
#[tauri::command(async)]
pub fn import_pick() -> Vec<String> {
    let script = r#"set fs to choose file with prompt "Chọn file hoặc .zip để nhập vào DBox" with multiple selections allowed
set out to ""
repeat with f in fs
  set out to out & POSIX path of f & linefeed
end repeat
return out"#;
    match Command::new("/usr/bin/osascript").arg("-e").arg(script).output() {
        Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout).lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect(),
        _ => vec![], // the user clicked Cancel (code -128) or it could not be opened
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("dbox-importplan-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("prefix/drive_c/users")).unwrap();
        d
    }

    #[test]
    fn phan_loai_theo_duoi_file() {
        let d = tmp("kinds");
        let prefix = d.join("prefix");
        let mk = |n: &str, body: &[u8]| {
            let p = d.join(n);
            std::fs::write(&p, body).unwrap();
            classify(&prefix, &p)
        };
        let a = mk("Setup.exe", b"MZ");
        assert_eq!((a.kind.as_str(), a.action.as_str()), ("installer", "install"));
        let b = mk("game.exe", b"MZ plain");
        assert_eq!((b.kind.as_str(), b.action.as_str()), ("app", "desktop"));
        assert!(b.options.contains(&"run".to_string()) && b.options.contains(&"install".to_string()));
        let c = mk("x.msi", b"");
        assert_eq!((c.kind.as_str(), c.action.as_str()), ("msi", "install"));
        let z = mk("pack.zip", b"PK");
        assert_eq!((z.kind.as_str(), z.action.as_str()), ("zip", "extract"));
        let s = mk("run.BAT", b"echo");
        assert_eq!(s.kind, "script");
        assert!(s.skip && s.warning.is_some());
        let u = mk("note.txt", b"hi");
        assert_eq!(u.kind, "unsupported");
        assert!(u.skip && u.error.is_some() && u.options.is_empty());
        let f = classify(&prefix, &d);
        assert_eq!(f.kind, "folder");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn dich_va_dung_luong() {
        let d = tmp("dest");
        let prefix = d.join("prefix");
        let p = d.join("a.exe");
        std::fs::write(&p, vec![0u8; 1234]).unwrap();
        let it = classify(&prefix, &p);
        assert_eq!(it.size, 1234);
        let i = it.options.iter().position(|o| o == "desktop").unwrap();
        assert!(it.dests[i].starts_with("C:\\users\\") && it.dests[i].ends_with("\\Desktop\\"), "{}", it.dests[i]);
        let i = it.options.iter().position(|o| o == "install").unwrap();
        assert!(it.dests[i].ends_with("\\Downloads\\DBox\\"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn gioi_han_20_muc_duoc_bao() {
        let d = tmp("limit");
        let paths: Vec<String> = (0..23).map(|i| d.join(format!("f{i}.txt")).display().to_string()).collect();
        let pl = plan(&d.join("prefix"), &paths);
        assert_eq!((pl.items.len(), pl.dropped, pl.max), (20, 3, 20));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn thuc_hien_chep_roi_huy_thi_don() {
        let d = tmp("exec");
        let prefix = d.join("prefix");
        let p = d.join("tool.exe");
        std::fs::write(&p, b"MZ plain").unwrap();
        let it = classify(&prefix, &p);
        let ok = execute_item(&prefix, &it, &AtomicBool::new(false), &|_| {});
        let imp = ok.ok().expect("chép được");
        assert!(Path::new(&imp.dest).is_file() && imp.dest.contains("drive_c"));
        assert_eq!(imp.launch.unwrap().loose, false);
        // Invalid action is rejected.
        let mut bad = it.clone();
        bad.action = "extract".into();
        assert!(matches!(execute_item(&prefix, &bad, &AtomicBool::new(false), &|_| {}), Err(Outcome::Failed(_))));
        // Cancel immediately: leave no partial file on the Desktop.
        let before = std::fs::read_dir(prefix.join("drive_c/users")).unwrap().count();
        let r = execute_item(&prefix, &it, &AtomicBool::new(true), &|_| {});
        assert!(matches!(r, Err(Outcome::Cancelled)));
        let desk: Vec<_> = walk(&prefix.join("drive_c")).into_iter().filter(|p| p.to_string_lossy().contains("tool (2)")).collect();
        assert!(desk.is_empty(), "{desk:?} ({before})");
        let _ = std::fs::remove_dir_all(&d);
    }

    fn walk(d: &Path) -> Vec<PathBuf> {
        let mut v = vec![];
        if let Ok(rd) = std::fs::read_dir(d) {
            for e in rd.flatten() {
                v.push(e.path());
                if e.path().is_dir() {
                    v.extend(walk(&e.path()));
                }
            }
        }
        v
    }
}
