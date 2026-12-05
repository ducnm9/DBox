// In-app File Manager: browse the virtual C: drive (drive_c) inside the DBox UI, without starting Wine.
//
// SAFETY: every path from the UI goes through `resolve`: it accepts only Windows form "C:\...",
// rejects "..", then canonicalizes (following symlinks) and requires the result to be inside drive_c.
// It never touches Mac files outside drive_c. This stage is read-only; nothing is written.
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::Serialize;
use tauri::Emitter;

use crate::importer;

#[derive(Serialize, Clone, Debug)]
pub struct DirEntry {
    pub name: String,
    pub win_path: String,
    pub is_dir: bool,
    pub size: u64,
    /// Modified time (seconds since 1970); 0 if unreadable.
    pub mtime: i64,
    pub ext: String,
    /// exe | lnk | zip | img | dll | folder | file
    pub kind: String,
    /// System or hidden folder/file: the UI dims it and hides it behind a toggle.
    pub system: bool,
}

#[derive(Serialize, Clone, Debug)]
pub struct FmInfo {
    pub user: String,
    pub total_gb: f64,
    pub free_gb: f64,
}

/// Root directory of the current backend's virtual C: drive.
fn drive_c() -> PathBuf {
    crate::prefix_dir().join("drive_c")
}

/// "C:\a\b" -> ["a","b"]. Rejects other drives, "..", and odd characters.
fn win_parts(win: &str) -> Result<Vec<&str>, String> {
    let bad = || "Đường dẫn không hợp lệ hoặc nằm ngoài ổ C: ảo.".to_string();
    let rest = win.strip_prefix("C:").or_else(|| win.strip_prefix("c:")).ok_or_else(bad)?;
    if !rest.is_empty() && !rest.starts_with('\\') {
        return Err(bad());
    }
    let mut parts = vec![];
    for p in rest.split('\\').filter(|s| !s.is_empty()) {
        if p == ".." || p == "." || p.contains('/') || p.contains('\0') {
            return Err(bad());
        }
        parts.push(p);
    }
    Ok(parts)
}

/// Windows path -> REAL Unix path under `root` (drive_c), canonicalized and checked to be
/// inside `root`. Names match case-insensitively, like Windows.
pub fn resolve_in(root: &Path, win: &str) -> Result<PathBuf, String> {
    let bad = || "Đường dẫn không hợp lệ hoặc nằm ngoài ổ C: ảo.".to_string();
    let root_real = std::fs::canonicalize(root).map_err(|e| format!("Chưa có ổ C: ảo: {e}"))?;
    let mut p = root_real.clone();
    for part in win_parts(win)? {
        let exact = p.join(part);
        p = if std::fs::symlink_metadata(&exact).is_ok() {
            exact
        } else {
            std::fs::read_dir(&p)
                .map_err(|_| bad())?
                .flatten()
                .map(|e| e.path())
                .find(|c| c.file_name().map(|n| n.to_string_lossy().eq_ignore_ascii_case(part)).unwrap_or(false))
                .ok_or_else(|| "Không tìm thấy đường dẫn này.".to_string())?
        };
    }
    let real = std::fs::canonicalize(&p).map_err(|_| "Không tìm thấy đường dẫn này.".to_string())?;
    if !real.starts_with(&root_real) {
        return Err(bad());
    }
    Ok(real)
}

fn resolve(win: &str) -> Result<PathBuf, String> {
    resolve_in(&drive_c(), win)
}

fn join_win(parent: &str, name: &str) -> String {
    if parent.ends_with('\\') { format!("{parent}{name}") } else { format!("{parent}\\{name}") }
}

fn kind_of(is_dir: bool, ext: &str) -> &'static str {
    if is_dir {
        return "folder";
    }
    match ext {
        "exe" | "msi" | "bat" | "com" => "exe",
        "lnk" => "lnk",
        "zip" => "zip",
        "png" | "jpg" | "jpeg" | "gif" | "bmp" | "webp" | "ico" => "img",
        "dll" | "sys" | "drv" | "ocx" => "dll",
        _ => "file",
    }
}

fn is_system(name: &str, at_root: bool) -> bool {
    let l = name.to_ascii_lowercase();
    l.starts_with('.')
        || l == "desktop.ini"
        || l == "thumbs.db"
        || l.starts_with("ntuser.")
        || (at_root && matches!(l.as_str(), "windows" | "programdata" | "program files" | "program files (x86)"))
}

/// Lists one directory (already resolved). `dir_win` is its own Windows form, used to build child paths.
fn list_in(root: &Path, dir: &Path, dir_win: &str) -> Result<Vec<DirEntry>, String> {
    let root_real = std::fs::canonicalize(root).map_err(|e| e.to_string())?;
    let at_root = dir == root_real;
    let rd = std::fs::read_dir(dir).map_err(|e| format!("Không đọc được thư mục: {e}"))?;
    let mut out = vec![];
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        // Symlink pointing outside drive_c: hide it entirely, do not even reveal that it exists.
        let Ok(real) = std::fs::canonicalize(e.path()) else { continue };
        if !real.starts_with(&root_real) {
            continue;
        }
        let Ok(meta) = std::fs::metadata(&real) else { continue };
        let is_dir = meta.is_dir();
        let ext = if is_dir {
            String::new()
        } else {
            Path::new(&name).extension().map(|x| x.to_string_lossy().to_ascii_lowercase()).unwrap_or_default()
        };
        let mtime = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        out.push(DirEntry {
            win_path: join_win(dir_win, &name),
            is_dir,
            size: if is_dir { 0 } else { meta.len() },
            mtime,
            kind: kind_of(is_dir, &ext).into(),
            system: is_system(&name, at_root),
            ext,
            name,
        });
    }
    // Folders first, then by name, case-insensitive.
    out.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    Ok(out)
}

/// Normalizes for display: "C:" -> "C:\", strips the trailing "\".
fn normalize(win: &str) -> Result<String, String> {
    let parts = win_parts(win)?;
    Ok(if parts.is_empty() { "C:\\".into() } else { format!("C:\\{}", parts.join("\\")) })
}

#[tauri::command(async)]
pub fn list_dir(win_path: Option<String>) -> Result<Vec<DirEntry>, String> {
    let win = normalize(win_path.as_deref().unwrap_or("C:\\"))?;
    let dir = resolve(&win)?;
    if !dir.is_dir() {
        return Err("Đây không phải thư mục.".into());
    }
    list_in(&drive_c(), &dir, &win)
}

/// Windows user name (for "Quick access") and the free space of the disk holding the virtual C: drive.
#[tauri::command(async)]
pub fn fm_info() -> FmInfo {
    let dc = drive_c();
    let user = std::env::var("USER").unwrap_or_else(|_| "user".into());
    FmInfo { user, total_gb: total_gb(&dc), free_gb: crate::free_gb(&dc) }
}

fn total_gb(p: &Path) -> f64 {
    let mut d = p;
    while !d.exists() {
        match d.parent() {
            Some(x) => d = x,
            None => return 0.0,
        }
    }
    let out = Command::new("/bin/df").args(["-k"]).arg(d).output();
    let Ok(out) = out else { return 0.0 };
    // Second line: Filesystem 1K-blocks Used Available ...
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .nth(1)
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|n| n.parse::<f64>().ok())
        .map(|k| k / 1024.0 / 1024.0)
        .unwrap_or(0.0)
}

fn unique_dir(parent: &Path, stem: &str) -> PathBuf {
    let mut p = parent.join(stem);
    let mut i = 2;
    while p.exists() {
        p = parent.join(format!("{stem} ({i})"));
        i += 1;
    }
    p
}

/// Opens an item. Folder: the UI navigates itself (this command refuses). exe/lnk: go through open_app
/// (with compat). zip: extract into a same-named folder next to it, return its Windows path.
/// Other types: `wine start`. Returns Some(win_path) when the UI should navigate there.
#[tauri::command(async)]
pub fn open_path(app: tauri::AppHandle, win_path: String) -> Result<Option<String>, String> {
    let p = resolve(&win_path)?;
    if p.is_dir() {
        return Err("Đây là thư mục.".into());
    }
    let root = drive_c();
    let ext = p.extension().map(|x| x.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    let stem = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let prefix = crate::prefix_dir();
    match ext.as_str() {
        "exe" => {
            crate::start_app(app, &stem, &p.display().to_string(), &[], None, false)?;
            Ok(None)
        }
        "lnk" => {
            let l = importer::lnk_launch(&prefix, &p).ok_or("Không đọc được shortcut.")?;
            crate::start_app(app, &l.name, &l.target, &l.args, None, l.loose)?;
            Ok(None)
        }
        "zip" => {
            let parent = p.parent().ok_or("Đường dẫn lạ")?;
            let dest = unique_dir(parent, &stem);
            std::fs::create_dir_all(&dest).map_err(|e| e.to_string())?;
            let ok = Command::new("/usr/bin/ditto")
                .args(["-x", "-k"])
                .arg(&p)
                .arg(&dest)
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
            if !ok {
                return Err(format!("Không giải nén được {stem}.zip"));
            }
            // Extraction may create symlinks that escape: remove every symlink pointing outside drive_c.
            prune_escaping_links(&dest, &root);
            let w = importer::to_windows(&prefix, &dest).ok_or("đích nằm ngoài ổ C:")?;
            Ok(Some(w))
        }
        _ => {
            let w = importer::to_windows(&prefix, &p).ok_or("đường dẫn nằm ngoài ổ C:")?;
            crate::start_app(app, &stem, "start", &[w], None, true)?;
            Ok(None)
        }
    }
}

fn prune_escaping_links(dir: &Path, root: &Path) {
    let Ok(root_real) = std::fs::canonicalize(root) else { return };
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        let Ok(m) = std::fs::symlink_metadata(&p) else { continue };
        if m.file_type().is_symlink() {
            if std::fs::canonicalize(&p).map(|r| !r.starts_with(&root_real)).unwrap_or(true) {
                let _ = std::fs::remove_file(&p);
            }
        } else if m.is_dir() {
            prune_escaping_links(&p, root);
        }
    }
}

/// Fallback: reveal the item in Finder. For a folder, open the folder directly.
#[tauri::command(async)]
pub fn reveal_in_finder(win_path: String) -> Result<(), String> {
    let p = resolve(&win_path)?;
    let mut c = Command::new("open");
    if p.is_dir() {
        c.arg(&p);
    } else {
        c.arg("-R").arg(&p);
    }
    c.spawn().map(|_| ()).map_err(|e| e.to_string())
}

/// open_app with target "filemanager" (e.g. a folder dropped onto DBox): tell the UI to open File Manager.
pub fn open_in_manager(app: &tauri::AppHandle, win_path: Option<&str>) {
    let _ = app.emit("open-filemanager", win_path.map(|s| s.to_string()));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Temp dir: <tmp>/dbox-fs-<name>-<pid>/{drive_c/{a/b.txt,Users}, outside/secret.txt}
    fn sandbox(name: &str) -> (PathBuf, PathBuf, PathBuf) {
        let base = std::env::temp_dir().join(format!("dbox-fs-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let c = base.join("drive_c");
        std::fs::create_dir_all(c.join("a")).unwrap();
        std::fs::create_dir_all(c.join("Users")).unwrap();
        std::fs::write(c.join("a/b.txt"), b"hi").unwrap();
        let out = base.join("outside");
        std::fs::create_dir_all(&out).unwrap();
        std::fs::write(out.join("secret.txt"), b"x").unwrap();
        (base, c, out)
    }

    #[test]
    fn chap_nhan_duong_dan_trong_o_c() {
        let (base, c, _) = sandbox("ok");
        let real = std::fs::canonicalize(&c).unwrap();
        assert_eq!(resolve_in(&c, "C:\\").unwrap(), real);
        assert_eq!(resolve_in(&c, "C:").unwrap(), real);
        assert_eq!(resolve_in(&c, "C:\\a\\b.txt").unwrap(), real.join("a/b.txt"));
        // case-insensitive like Windows
        assert_eq!(resolve_in(&c, "c:\\A\\B.TXT").unwrap(), real.join("a/b.txt"));
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn tu_choi_cham_len_tren() {
        let (base, c, _) = sandbox("dotdot");
        assert!(resolve_in(&c, "C:\\..").is_err());
        assert!(resolve_in(&c, "C:\\a\\..\\..\\outside\\secret.txt").is_err());
        assert!(resolve_in(&c, "C:\\a\\../..").is_err());
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn tu_choi_duong_dan_tuyet_doi_ngoai_o_c() {
        let (base, c, out) = sandbox("abs");
        assert!(resolve_in(&c, "/etc/passwd").is_err());
        assert!(resolve_in(&c, &out.join("secret.txt").display().to_string()).is_err());
        assert!(resolve_in(&c, "D:\\x").is_err());
        assert!(resolve_in(&c, "Z:\\").is_err());
        assert!(resolve_in(&c, "C:/etc").is_err());
        assert!(resolve_in(&c, "C:foo").is_err());
        assert!(resolve_in(&c, "").is_err());
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn tu_choi_symlink_thoat_ra_ngoai() {
        let (base, c, out) = sandbox("symlink");
        std::os::unix::fs::symlink(&out, c.join("escape")).unwrap();
        std::os::unix::fs::symlink(out.join("secret.txt"), c.join("a/link.txt")).unwrap();
        std::os::unix::fs::symlink("/", c.join("z")).unwrap();
        assert!(resolve_in(&c, "C:\\escape").is_err());
        assert!(resolve_in(&c, "C:\\escape\\secret.txt").is_err());
        assert!(resolve_in(&c, "C:\\a\\link.txt").is_err());
        assert!(resolve_in(&c, "C:\\z\\etc").is_err());
        // a symlink pointing inside is allowed
        std::os::unix::fs::symlink(c.join("a"), c.join("inside")).unwrap();
        assert!(resolve_in(&c, "C:\\inside\\b.txt").is_ok());
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn liet_ke_thu_muc_truoc_va_giau_symlink_ngoai() {
        let (base, c, out) = sandbox("list");
        std::os::unix::fs::symlink(&out, c.join("escape")).unwrap();
        std::fs::write(c.join("Zeta.exe"), b"MZ").unwrap();
        std::fs::create_dir_all(c.join("Windows")).unwrap();
        let dir = resolve_in(&c, "C:\\").unwrap();
        let v = list_in(&c, &dir, "C:\\").unwrap();
        let names: Vec<&str> = v.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["a", "Users", "Windows", "Zeta.exe"]);
        assert!(!names.contains(&"escape"));
        assert!(v.iter().find(|e| e.name == "Windows").unwrap().system);
        assert_eq!(v.last().unwrap().kind, "exe");
        assert_eq!(v[0].win_path, "C:\\a");
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn chuan_hoa_duong_dan() {
        assert_eq!(normalize("C:").unwrap(), "C:\\");
        assert_eq!(normalize("c:\\a\\b\\").unwrap(), "C:\\a\\b");
        assert!(normalize("C:\\a\\..").is_err());
    }
}
