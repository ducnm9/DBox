// Drop a file/folder onto DBox: copy it into the virtual C: drive, then run it (DBox does not let the virtual C: drive
// see the Mac disk, so files the user wants to use must be copied in).
//
//   installer file (setup/install/installer.exe, .msi) -> C:\users\<user>\Downloads\DBox\ then run
//   plain .exe (app needs no install)                  -> Windows Desktop (as an icon) then run
//   .zip                                               -> extract to Downloads\DBox\<name>\; run the installer /
//                                                         the only .exe inside, otherwise open the folder
//   folder                                             -> Windows Desktop; if it has an installer, run it
//
// Copied with `cp -c` (APFS clone: instant, uses no extra space on the same volume).
use std::path::{Path, PathBuf};

use serde::Serialize;

/// What to do after copying: what to open, with which arguments.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Launch {
    pub name: String,
    /// A built-in Wine command (e.g. "msiexec", "winefile") or a Unix path to an .exe.
    pub target: String,
    pub args: Vec<String>,
    /// Treat the windows of ANY new Windows process as belonging to this run. Used for installers:
    /// many installers (Inno Setup, NSIS) open their window in a child process with a different name.
    pub loose: bool,
}

#[derive(Serialize, Clone, Debug)]
pub struct Imported {
    pub source: String,
    /// installer | msi | app | zip | folder | unsupported
    pub kind: String,
    /// Path inside the virtual C: drive (Unix) and its Windows form (C:\...).
    pub dest: String,
    pub win_path: String,
    pub launch: Option<Launch>,
    pub message: String,
}

pub(crate) fn user_dir(prefix: &Path) -> PathBuf {
    let user = std::env::var("USER").unwrap_or_else(|_| "user".into());
    prefix.join("drive_c/users").join(user)
}

/// Unix path inside drive_c -> Windows form "C:\...". None if it is outside the C: drive.
pub fn to_windows(prefix: &Path, p: &Path) -> Option<String> {
    let rel = p.strip_prefix(prefix.join("drive_c")).ok()?;
    let s = rel.to_string_lossy().replace('/', "\\");
    Some(format!("C:\\{s}"))
}

/// Windows path "C:\..." -> Unix path in the virtual C: drive. Case-insensitive (like
/// Windows): if the exact name is missing, look for a name that matches ignoring case.
pub fn from_windows(prefix: &Path, win: &str) -> Option<PathBuf> {
    let rest = win.strip_prefix("C:\\").or_else(|| win.strip_prefix("c:\\"))?;
    let mut p = prefix.join("drive_c");
    for part in rest.split('\\').filter(|s| !s.is_empty()) {
        let exact = p.join(part);
        p = if exact.exists() {
            exact
        } else {
            std::fs::read_dir(&p)
                .ok()?
                .flatten()
                .map(|e| e.path())
                .find(|c| c.file_name().map(|n| n.to_string_lossy().eq_ignore_ascii_case(part)).unwrap_or(false))?
        };
    }
    Some(p)
}

/// Compatibility arguments for an .exe, with the reason (written to the log).
/// - App embeds a CEF browser (libcef.dll in its folder, at most 3 levels deep): disable CEF's GPU.
///   On Wine/macOS, CEF renders on the GPU in a separate process and shares textures with the
///   display process; that sharing does not work, so the content frame is black. Verified:
///   Garena 2.0.1909 (FC Online) on Wine CrossOver + DXMT: black -> full content shown.
pub fn compat_args(exe: &Path) -> (Vec<String>, Option<String>) {
    fn has_cef(d: &Path, depth: u32) -> bool {
        let Ok(rd) = std::fs::read_dir(d) else { return false };
        for e in rd.flatten() {
            let p = e.path();
            if p.file_name().map(|n| n.to_string_lossy().eq_ignore_ascii_case("libcef.dll")).unwrap_or(false) {
                return true;
            }
            if depth > 0 && p.is_dir() && !p.is_symlink() && has_cef(&p, depth - 1) {
                return true;
            }
        }
        false
    }
    match exe.parent() {
        Some(dir) if has_cef(dir, 3) => (
            vec!["--disable-gpu".into(), "--disable-gpu-compositing".into()],
            Some("app dùng trình duyệt nhúng CEF: tắt GPU của CEF (tránh khung nội dung đen)".into()),
        ),
        _ => (vec![], None),
    }
}

/// VC++ runtime (Microsoft) DLLs that apps often ship next to the .exe file.
const VC_RUNTIME_DLLS: &[&str] = &[
    "vcruntime140", "vcruntime140_1", "msvcp140", "msvcp140_1", "msvcp140_2",
    "msvcp140_atomic_wait", "msvcp140_codecvt_ids", "concrt140", "vccorlib140",
];

/// Find .exe files that ship with a real VC++ runtime in the same folder: returns (lowercase exe name, those DLLs).
/// By default Wine uses its builtin version in place of these DLLs (even when the app ships the real ones).
/// Protection software such as Themida checks the runtime DLLs and breaks on the builtin version: FC Online
/// (fclauncher.exe) spins at 99% CPU and shows no window. Using the app's own ("native") DLLs works.
/// Skips C:\windows; does not follow symlinks.
pub fn bundled_vc_runtime(drive_c: &Path) -> Vec<(String, Vec<String>)> {
    fn walk(d: &Path, depth: u32, out: &mut Vec<(String, Vec<String>)>) {
        let Ok(rd) = std::fs::read_dir(d) else { return };
        let mut exes = vec![];
        let mut dlls = vec![];
        let mut subdirs = vec![];
        for e in rd.flatten() {
            let Ok(ft) = e.file_type() else { continue };
            let name = e.file_name().to_string_lossy().to_ascii_lowercase();
            if ft.is_dir() {
                if depth > 0 && name != "windows" {
                    subdirs.push(e.path());
                }
            } else if ft.is_file() {
                if let Some(stem) = name.strip_suffix(".dll") {
                    if VC_RUNTIME_DLLS.contains(&stem) {
                        dlls.push(stem.to_string());
                    }
                } else if name.ends_with(".exe") {
                    exes.push(name);
                }
            }
        }
        if dlls.iter().any(|d| d == "vcruntime140") {
            dlls.sort();
            for x in exes {
                out.push((x, dlls.clone()));
            }
        }
        for s in subdirs {
            walk(&s, depth - 1, out);
        }
    }
    let mut out = vec![];
    walk(drive_c, 8, &mut out);
    out.sort();
    out.dedup_by(|a, b| a.0 == b.0);
    out
}

/// Content of a .reg file that sets DllOverrides "native,builtin" per exe (HKCU\Software\Wine\AppDefaults).
pub fn vc_runtime_reg(items: &[(String, Vec<String>)]) -> String {
    let mut s = String::from("Windows Registry Editor Version 5.00\r\n");
    for (exe, dlls) in items {
        let exe = exe.replace(['\\', '"', ']', '['], "");
        s.push_str(&format!("\r\n[HKEY_CURRENT_USER\\Software\\Wine\\AppDefaults\\{exe}\\DllOverrides]\r\n"));
        for d in dlls {
            s.push_str(&format!("\"{d}\"=\"native,builtin\"\r\n"));
        }
    }
    s
}

/// Rules that force windowed mode: (exe identifying the game, config file in the same folder, key, windowed
/// value). Fullscreen games on Wine/macOS cover the whole Mac screen, sit above every window and often
/// go black; in windowed mode DBox can attach them to the frame. The game rewrites the fullscreen value itself
/// (e.g. after clicking PLAY), so DBox resets it before each launch (see main::enforce_windowed).
pub const WINDOWED_RULES: &[(&str, &str, &str, &str)] = &[
    // FC Online (Garena): mojitodata\customoptions.ini, FULLSCREEN=1 means fullscreen.
    ("fczf.exe", "customoptions.ini", "FULLSCREEN", "0"),
];

/// Find config files matching WINDOWED_RULES: (file path, key, windowed value).
pub fn windowed_configs(drive_c: &Path) -> Vec<(PathBuf, &'static str, &'static str)> {
    fn walk(d: &Path, depth: u32, out: &mut Vec<(PathBuf, &'static str, &'static str)>) {
        let Ok(rd) = std::fs::read_dir(d) else { return };
        let mut names = std::collections::HashMap::new();
        let mut subdirs = vec![];
        for e in rd.flatten() {
            let Ok(ft) = e.file_type() else { continue };
            let name = e.file_name().to_string_lossy().to_ascii_lowercase();
            if ft.is_dir() {
                if depth > 0 && name != "windows" {
                    subdirs.push(e.path());
                }
            } else if ft.is_file() {
                names.insert(name, e.path());
            }
        }
        for (marker, file, key, val) in WINDOWED_RULES {
            if let (true, Some(p)) = (names.contains_key(*marker), names.get(*file)) {
                out.push((p.clone(), *key, *val));
            }
        }
        for s in subdirs {
            walk(&s, depth - 1, out);
        }
    }
    let mut out = vec![];
    walk(drive_c, 8, &mut out);
    out
}

/// Companion processes of a game (anti-cheat): (game or launcher that owns them, companion process).
/// When no owner process is running any more, the companion is a leftover of a dead session
/// (e.g. the game was force-killed while hung). DBox reports it and offers to close it (orphan::find_leftovers).
pub const LEFTOVER_RULES: &[(&[&str], &[&str])] = &[
    // FC Online: a leftover XIGNCODE3 makes the next launch report E0191014 "Blocked due to the game client
    // being run multiple times" (2026-12-05).
    (&["fczf.exe", "fclauncher.exe"], &["xcoronahost.xem", "xxd-0.xem"]),
];

/// First line of a dxmt.conf file created by DBox. A file without this line belongs to the user: do not overwrite.
pub const DXMT_CONF_MARK: &str = "# DBox: file này do DBox tạo. Xoá dòng này để DBox không ghi đè.";

/// Per-game DXMT config: (exe identifying the game, dxmt.conf content). DXMT reads `dxmt.conf`
/// in the process working directory (src/util/config/config.cpp, DXMT v0.80); the game is started by a
/// launcher so DXMT_* environment variables may not reach the game, while the file always does.
/// An `[exe]` section limits the config to that exe only.
pub const DXMT_RULES: &[(&str, &str)] = &[
    // FC Online: the game has no FPS limit (FRAMELIMIT=0) and is CPU-bound (Rosetta), so frame time
    // fluctuates. Let Metal (CoreAnimation) pace at 60 frames/second: even frames, less stutter.
    // 60 divides 120 Hz (MacBook display) and 60 Hz (external display) as DXMT requires.
    // shaderMetalVersion=310: compile shaders to Metal 3.1 instead of 3.2 (default on macOS 15+).
    // Experimental: FC Online leaves the GPU stuck on a command buffer that never finishes (GPU at 99% until the
    // game is killed, 2026-12-05); change the shader Metal version to see whether it avoids the faulty shader.
    ("fczf.exe", "[fczf.exe]\nd3d11.preferredMaxFrameRate = 60\ndxmt.shaderMetalVersion = 310\n"),
];

/// Find game folders matching DXMT_RULES: (dxmt.conf path, desired content).
pub fn dxmt_configs(drive_c: &Path) -> Vec<(PathBuf, &'static str)> {
    fn walk(d: &Path, depth: u32, out: &mut Vec<(PathBuf, &'static str)>) {
        let Ok(rd) = std::fs::read_dir(d) else { return };
        let mut names = std::collections::HashSet::new();
        let mut subdirs = vec![];
        for e in rd.flatten() {
            let Ok(ft) = e.file_type() else { continue };
            let name = e.file_name().to_string_lossy().to_ascii_lowercase();
            if ft.is_dir() {
                if depth > 0 && name != "windows" {
                    subdirs.push(e.path());
                }
            } else if ft.is_file() {
                names.insert(name);
            }
        }
        for (marker, body) in DXMT_RULES {
            if names.contains(*marker) {
                out.push((d.join("dxmt.conf"), *body));
            }
        }
        for s in subdirs {
            walk(&s, depth - 1, out);
        }
    }
    let mut out = vec![];
    walk(drive_c, 8, &mut out);
    out
}

/// Write dxmt.conf if missing, or if it is a DBox-created file whose content is outdated.
/// Does not touch user-written files (missing the DXMT_CONF_MARK line). Returns true if written.
pub fn write_dxmt_conf(path: &Path, body: &str) -> bool {
    let want = format!("{DXMT_CONF_MARK}\n{body}");
    match std::fs::read_to_string(path) {
        Ok(cur) if cur == want || !cur.starts_with(DXMT_CONF_MARK) => false,
        _ => std::fs::write(path, want).is_ok(),
    }
}

/// Set `key=val` in an ini-style file (keeps the other lines and the line-ending style).
/// Returns true if the file was modified.
pub fn set_ini_value(path: &Path, key: &str, val: &str) -> bool {
    let Ok(txt) = std::fs::read_to_string(path) else { return false };
    let mut changed = false;
    let out: String = txt
        .split_inclusive('\n')
        .map(|line| {
            let body = line.trim_end_matches(['\r', '\n']);
            let eol = &line[body.len()..];
            match body.split_once('=') {
                Some((k, v)) if k.trim().eq_ignore_ascii_case(key) && v.trim() != val => {
                    changed = true;
                    format!("{}={val}{eol}", k)
                }
                _ => line.to_string(),
            }
        })
        .collect();
    changed && std::fs::write(path, out).is_ok()
}

fn is_installer_name(stem: &str) -> bool {
    let s = stem.to_ascii_lowercase();
    ["setup", "install", "installer", "cai-dat", "caidat"].iter().any(|k| s.contains(k))
}

/// Signatures of common installer builders, searched in the first part of the .exe file.
/// Verified: Notepad++ (NSIS) has "NullsoftInst", Firefox (7-Zip SFX) has "7zS.sfx".
const INSTALLER_MARKS: &[&[u8]] = &[
    b"NullsoftInst",          // NSIS
    b"Inno Setup Setup Data", // Inno Setup
    b"InstallShield",
    b".wixburn",              // WiX Burn bundle
    b"7zS.sfx",               // 7-Zip SFX (e.g. the Firefox installer)
    b"7zSD.sfx",
    b"Setup Factory",
    b"InstallAware",
    b"SquirrelSetup",
];

/// Whether it is an installer: by file name, or by signatures in the first 4 MB.
pub fn looks_like_installer(p: &Path) -> bool {
    if is_installer_name(&stem_of(p)) {
        return true;
    }
    use std::io::Read;
    let Ok(f) = std::fs::File::open(p) else { return false };
    let mut buf = Vec::new();
    if f.take(4 * 1024 * 1024).read_to_end(&mut buf).is_err() {
        return false;
    }
    INSTALLER_MARKS.iter().any(|m| buf.windows(m.len()).any(|w| w == *m))
}

pub(crate) fn ext_of(p: &Path) -> String {
    p.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default()
}

pub(crate) fn stem_of(p: &Path) -> String {
    p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "app".into())
}

/// Destination name that does not exist yet: "x.exe", then "x (2).exe", "x (3).exe"...
pub(crate) fn unique(dir: &Path, name: &str) -> PathBuf {
    let p = dir.join(name);
    if !p.exists() {
        return p;
    }
    let path = Path::new(name);
    let (stem, ext) = (stem_of(path), path.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default());
    (2..1000).map(|i| dir.join(format!("{stem} ({i}){ext}"))).find(|p| !p.exists()).unwrap_or(p)
}

/// The .exe files in a folder (at most 2 levels deep), installers first.
fn exes_in(dir: &Path) -> Vec<PathBuf> {
    fn walk(d: &Path, depth: u32, out: &mut Vec<PathBuf>) {
        let Ok(rd) = std::fs::read_dir(d) else { return };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_symlink() {
                continue;
            }
            if p.is_dir() && depth > 0 {
                walk(&p, depth - 1, out);
            } else if ext_of(&p) == "exe" {
                out.push(p);
            }
        }
    }
    let mut v = vec![];
    walk(dir, 2, &mut v);
    v.sort_by_key(|p| (!is_installer_name(&stem_of(p)), p.components().count(), p.clone()));
    v
}

pub(crate) fn run_exe(p: &Path, loose: bool) -> Launch {
    Launch { name: stem_of(p), target: p.display().to_string(), args: vec![], loose }
}

/// Open a folder in the virtual C: drive with DBox's File Manager (open_app target "filemanager").
fn open_folder(prefix: &Path, p: &Path) -> Option<Launch> {
    Some(Launch { name: format!("Thư mục {}", stem_of(p)), target: "filemanager".into(), args: vec![to_windows(prefix, p)?], loose: false })
}

/// After copying/extracting a folder: run the installer, or the only .exe, otherwise open the folder.
pub(crate) fn launch_for_dir(prefix: &Path, dir: &Path) -> (Option<Launch>, String) {
    let exes = exes_in(dir);
    if let Some(i) = exes.iter().find(|p| looks_like_installer(p)) {
        return (Some(run_exe(i, true)), format!("Chạy trình cài đặt {}", i.file_name().unwrap_or_default().to_string_lossy()));
    }
    if exes.len() == 1 {
        return (Some(run_exe(&exes[0], false)), format!("Chạy {}", exes[0].file_name().unwrap_or_default().to_string_lossy()));
    }
    (open_folder(prefix, dir), format!("Có {} file .exe: mở thư mục để chọn", exes.len()))
}

/// Import a path (plan then execute immediately, no progress). The import path with confirmation
/// and progress is in importplan.rs.
pub fn import(prefix: &Path, src: &Path) -> Result<Imported, String> {
    crate::importplan::import_one(prefix, src)
}

/// Open a shortcut: read the .lnk to run the target .exe directly (the right process can be tracked, and
/// compatibility arguments can be added). If it cannot be read, ask start.exe to open it (loose: the real program
/// runs in another process).
pub(crate) fn lnk_launch(prefix: &Path, p: &Path) -> Option<Launch> {
    if let Some(l) = crate::lnk::read(p) {
        if let Some(exe) = from_windows(prefix, &l.target).filter(|e| e.is_file() && ext_of(e) == "exe") {
            return Some(Launch { name: stem_of(p), target: exe.display().to_string(), args: crate::lnk::split_args(&l.args), loose: true });
        }
    }
    let w = to_windows(prefix, p)?;
    Some(Launch { name: stem_of(p), target: "start".into(), args: vec![w], loose: true })
}

/// An icon taken from the Windows Desktop / Start Menu.
#[derive(Clone, Debug)]
pub struct DesktopItem {
    pub name: String,
    pub launch: Launch,
    /// "lnk" | "exe" | "folder"
    pub icon: &'static str,
    /// Unix path of the .lnk/.exe/root folder (for renaming, deleting).
    pub path: String,
    /// Shortcut whose target (in the C: drive) no longer exists.
    pub broken: bool,
    /// Uninstall command if found (unins000.exe next to the target, or an "Uninstall" shortcut in the same Start Menu folder).
    pub uninstall: Option<Launch>,
    /// Folder containing the target, in Windows form "C:\..." (for "Open file location"). Empty if unknown.
    pub location: String,
}

const UNINSTALL_WORDS: [&str; 4] = ["uninstall", "gỡ", "go cai", "remove"];

/// A .lnk whose target is in the C: drive but no longer exists is considered broken. A target outside the C: drive (cannot be
/// checked) or in C:\windows (managed by Wine) is not considered broken.
pub(crate) fn lnk_is_broken(prefix: &Path, lnk: &Path) -> bool {
    let Some(l) = crate::lnk::read(lnk) else { return false };
    let t = l.target.trim();
    let lower = t.to_ascii_lowercase();
    if !lower.starts_with("c:\\") || lower.starts_with("c:\\windows\\") || lower == "c:\\windows" {
        return false;
    }
    from_windows(prefix, t).is_none()
}

fn find_uninstall(prefix: &Path, lnk: &Path, target: Option<&Path>) -> Option<Launch> {
    if let Some(dir) = target.and_then(|t| t.parent()) {
        if let Ok(rd) = std::fs::read_dir(dir) {
            let mut v: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
            v.sort();
            if let Some(u) = v.into_iter().find(|p| {
                let n = p.file_name().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default();
                ext_of(p) == "exe" && (n.starts_with("unins") || n == "uninstall.exe")
            }) {
                return Some(run_exe(&u, true));
            }
        }
    }
    // "Uninstall" shortcut next to this shortcut, in a Start Menu subfolder.
    let dir = lnk.parent()?;
    if !dir.to_string_lossy().contains("Start Menu/Programs/") {
        return None;
    }
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).collect();
    v.sort();
    v.into_iter()
        .filter(|p| ext_of(p) == "lnk")
        .find(|p| {
            let n = stem_of(p).to_lowercase();
            UNINSTALL_WORDS.iter().any(|k| n.contains(k))
        })
        .and_then(|p| lnk_launch(prefix, &p))
}

fn lnk_item(prefix: &Path, p: &Path) -> Option<DesktopItem> {
    let launch = lnk_launch(prefix, p)?;
    let target = crate::lnk::read(p).and_then(|l| from_windows(prefix, &l.target));
    let location = target
        .as_ref()
        .and_then(|t| if t.is_dir() { Some(t.clone()) } else { t.parent().map(|d| d.to_path_buf()) })
        .and_then(|d| to_windows(prefix, &d))
        .unwrap_or_default();
    Some(DesktopItem {
        name: stem_of(p),
        launch,
        icon: "lnk",
        path: p.display().to_string(),
        broken: lnk_is_broken(prefix, p),
        uninstall: find_uninstall(prefix, p, target.as_deref()),
        location,
    })
}

/// Shortcuts in the Start Menu (installers usually create them only here, not on the Desktop). Skips uninstall
/// entries, help and web pages.
fn start_menu_items(prefix: &Path) -> Vec<DesktopItem> {
    let skip = ["uninstall", "gỡ", "go cai", "remove", "readme", "help", "website", "manual", "hướng dẫn"];
    let mut files = vec![];
    for d in start_menu_dirs(prefix) {
        walk_lnk(&d, 3, &mut files);
    }
    files.sort();
    files
        .into_iter()
        .filter(|p| {
            let n = stem_of(p).to_lowercase();
            !skip.iter().any(|k| n.contains(k))
        })
        .filter_map(|p| lnk_item(prefix, &p))
        .collect()
}

pub(crate) fn start_menu_dirs(prefix: &Path) -> [PathBuf; 2] {
    [
        prefix.join("drive_c/ProgramData/Microsoft/Windows/Start Menu/Programs"),
        user_dir(prefix).join("AppData/Roaming/Microsoft/Windows/Start Menu/Programs"),
    ]
}

pub(crate) fn desktop_dirs(prefix: &Path) -> [PathBuf; 2] {
    [user_dir(prefix).join("Desktop"), prefix.join("drive_c/users/Public/Desktop")]
}

pub(crate) fn walk_lnk(d: &Path, depth: u32, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(d) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() && depth > 0 {
            walk_lnk(&p, depth - 1, out);
        } else if ext_of(&p) == "lnk" {
            out.push(p);
        }
    }
}

/// Icons on the DBox desktop taken from the Windows Desktop (user and Public): shortcuts
/// (.lnk created by installers), .exe files, folders; then the Start Menu.
pub fn desktop_items(prefix: &Path) -> Vec<DesktopItem> {
    let mut v = vec![];
    for dir in desktop_dirs(prefix) {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        let mut entries: Vec<_> = rd.flatten().map(|e| e.path()).collect();
        entries.sort();
        for p in entries {
            let n = p.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            if n.starts_with('.') || n.eq_ignore_ascii_case("desktop.ini") {
                continue;
            }
            let plain = |name: String, launch: Launch, icon: &'static str, location: String| DesktopItem {
                name,
                launch,
                icon,
                path: p.display().to_string(),
                broken: false,
                uninstall: None,
                location,
            };
            match ext_of(&p).as_str() {
                "lnk" => {
                    if let Some(it) = lnk_item(prefix, &p) {
                        v.push(it);
                    }
                }
                "exe" => {
                    let loc = p.parent().and_then(|d| to_windows(prefix, d)).unwrap_or_default();
                    v.push(plain(stem_of(&p), run_exe(&p, false), "exe", loc));
                }
                _ if p.is_dir() => {
                    if let Some(l) = open_folder(prefix, &p) {
                        let loc = to_windows(prefix, &p).unwrap_or_default();
                        v.push(plain(n.clone(), l, "folder", loc));
                    }
                }
                _ => {}
            }
        }
    }
    v.extend(start_menu_items(prefix));
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ep_dang_cua_so() {
        let c = std::env::temp_dir().join(format!("dbox-win-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&c);
        let game = c.join("Garena/Games/32837/mojitodata");
        std::fs::create_dir_all(&game).unwrap();
        std::fs::write(game.join("fczf.exe"), b"x").unwrap();
        let ini = game.join("customoptions.ini");
        std::fs::write(&ini, "FULLSCREEN=1\r\nSCREEN_WIDTH=1280\r\nACTIVATED_FULLSCREEN_DISPLAY=0\r\n").unwrap();
        // Same file name but no identifying exe: leave untouched.
        std::fs::create_dir_all(c.join("Other")).unwrap();
        std::fs::write(c.join("Other/customoptions.ini"), "FULLSCREEN=1\n").unwrap();
        let found = windowed_configs(&c);
        assert_eq!(found, vec![(ini.clone(), "FULLSCREEN", "0")]);
        assert!(set_ini_value(&ini, "FULLSCREEN", "0"));
        assert_eq!(
            std::fs::read_to_string(&ini).unwrap(),
            "FULLSCREEN=0\r\nSCREEN_WIDTH=1280\r\nACTIVATED_FULLSCREEN_DISPLAY=0\r\n"
        );
        assert!(!set_ini_value(&ini, "FULLSCREEN", "0")); // already correct: not written again
        let _ = std::fs::remove_dir_all(&c);
    }

    #[test]
    fn cau_hinh_dxmt_theo_game() {
        let c = std::env::temp_dir().join(format!("dbox-dxmt-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&c);
        let game = c.join("Garena/Games/32837/mojitodata");
        std::fs::create_dir_all(&game).unwrap();
        std::fs::write(game.join("fczf.exe"), b"x").unwrap();
        std::fs::create_dir_all(c.join("Other")).unwrap();
        std::fs::write(c.join("Other/game.exe"), b"x").unwrap();
        let found = dxmt_configs(&c);
        let conf = game.join("dxmt.conf");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].0, conf);
        let body = found[0].1;
        assert!(write_dxmt_conf(&conf, body));
        let txt = std::fs::read_to_string(&conf).unwrap();
        assert!(txt.starts_with(DXMT_CONF_MARK) && txt.contains("[fczf.exe]"));
        assert!(!write_dxmt_conf(&conf, body)); // already correct: not written again
        assert!(write_dxmt_conf(&conf, "[fczf.exe]\nd3d11.preferredMaxFrameRate = 30\n")); // DBox-created, outdated: updated
        std::fs::write(&conf, "d3d11.preferredMaxFrameRate = 120\n").unwrap(); // written by the user
        assert!(!write_dxmt_conf(&conf, body));
        assert_eq!(std::fs::read_to_string(&conf).unwrap(), "d3d11.preferredMaxFrameRate = 120\n");
        let _ = std::fs::remove_dir_all(&c);
    }

    #[test]
    fn tim_vc_runtime_di_kem() {
        let c = std::env::temp_dir().join(format!("dbox-vcrt-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&c);
        let game = c.join("Garena/Games/32837/mojitodata");
        std::fs::create_dir_all(&game).unwrap();
        std::fs::create_dir_all(c.join("windows/system32")).unwrap();
        for f in ["fclauncher.exe", "fczf.exe", "VCRUNTIME140.dll", "msvcp140.dll", "other.dll"] {
            std::fs::write(game.join(f), b"x").unwrap();
        }
        // C:\windows is skipped; a folder with only msvcp140 (no vcruntime140) does not count.
        std::fs::write(c.join("windows/system32/vcruntime140.dll"), b"x").unwrap();
        std::fs::write(c.join("windows/system32/a.exe"), b"x").unwrap();
        std::fs::create_dir_all(c.join("App")).unwrap();
        std::fs::write(c.join("App/app.exe"), b"x").unwrap();
        std::fs::write(c.join("App/msvcp140.dll"), b"x").unwrap();
        let got = bundled_vc_runtime(&c);
        let dlls = vec!["msvcp140".to_string(), "vcruntime140".to_string()];
        assert_eq!(got, vec![("fclauncher.exe".into(), dlls.clone()), ("fczf.exe".into(), dlls)]);
        let reg = vc_runtime_reg(&got[..1]);
        assert!(reg.contains("[HKEY_CURRENT_USER\\Software\\Wine\\AppDefaults\\fclauncher.exe\\DllOverrides]"));
        assert!(reg.contains("\"vcruntime140\"=\"native,builtin\""));
        let _ = std::fs::remove_dir_all(&c);
    }

    fn fake_prefix() -> PathBuf {
        let p = std::env::temp_dir().join(format!("dbox-import-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(user_dir(&p).join("Desktop")).unwrap();
        p
    }

    #[test]
    fn nhan_dien_trinh_cai_dat_that() {
        // Real file in dl/ (skipped if missing).
        let dl = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../dl");
        for (f, want) in [("notepadpp.exe", true), ("firefox.exe", true)] {
            let p = dl.join(f);
            if p.exists() {
                assert_eq!(looks_like_installer(&p), want, "{f}");
            }
        }
        let dx = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/dx/dxtest.exe");
        if dx.exists() {
            assert!(!looks_like_installer(&dx), "dxtest.exe không phải trình cài");
        }
    }

    #[test]
    fn duong_dan_windows() {
        let p = Path::new("/x/prefix");
        assert_eq!(to_windows(p, Path::new("/x/prefix/drive_c/users/a/Desktop/b.exe")).as_deref(), Some("C:\\users\\a\\Desktop\\b.exe"));
        assert_eq!(to_windows(p, Path::new("/Users/a/b.exe")), None);
    }

    #[test]
    fn phan_loai_file_tha_vao() {
        let pre = fake_prefix();
        let src = std::env::temp_dir().join(format!("dbox-src-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&src);
        std::fs::create_dir_all(src.join("Game/data")).unwrap();
        for f in ["MyApp.exe", "TeamViewer_Setup.exe", "office.msi", "readme.txt", "Game/game.exe", "Game/data/x.dat"] {
            std::fs::write(src.join(f), b"MZ").unwrap();
        }
        std::fs::create_dir_all(src.join("Tool")).unwrap();
        std::fs::write(src.join("Tool/setup.exe"), b"MZ").unwrap();
        std::fs::write(src.join("Tool/other.exe"), b"MZ").unwrap();

        let r = import(&pre, &src.join("MyApp.exe")).unwrap();
        assert_eq!(r.kind, "app");
        assert!(r.win_path.ends_with("\\Desktop\\MyApp.exe"), "{}", r.win_path);
        assert!(!r.launch.as_ref().unwrap().loose);
        // Dropping the same file again: no overwrite.
        let r2 = import(&pre, &src.join("MyApp.exe")).unwrap();
        assert!(r2.win_path.ends_with("MyApp (2).exe"), "{}", r2.win_path);

        let r = import(&pre, &src.join("TeamViewer_Setup.exe")).unwrap();
        assert_eq!(r.kind, "installer");
        assert!(r.win_path.contains("\\Downloads\\DBox\\"), "{}", r.win_path);
        assert!(r.launch.unwrap().loose);

        let r = import(&pre, &src.join("office.msi")).unwrap();
        assert_eq!(r.kind, "msi");
        let l = r.launch.unwrap();
        assert_eq!((l.target.as_str(), l.args[0].as_str()), ("msiexec", "/i"));
        assert!(l.args[1].starts_with("C:\\users\\"), "{}", l.args[1]);

        assert_eq!(import(&pre, &src.join("readme.txt")).unwrap().kind, "unsupported");

        // Game folder without an installer: becomes a folder icon, does not run automatically.
        let r = import(&pre, &src.join("Game")).unwrap();
        assert_eq!(r.kind, "folder");
        assert!(r.launch.is_none());
        assert!(Path::new(&r.dest).join("data/x.dat").exists(), "chép thiếu file con");
        // Folder with setup.exe: run the installer.
        let r = import(&pre, &src.join("Tool")).unwrap();
        assert!(r.launch.unwrap().target.ends_with("Tool/setup.exe"));

        let items = desktop_items(&pre);
        let names: Vec<_> = items.iter().map(|i| format!("{}:{}", i.name, i.icon)).collect();
        assert!(names.contains(&"MyApp:exe".to_string()) && names.contains(&"Game:folder".to_string()), "{names:?}");
        let _ = std::fs::remove_dir_all(&pre);
        let _ = std::fs::remove_dir_all(&src);
    }
}
