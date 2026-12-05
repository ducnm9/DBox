// Thả file/thư mục vào DBox: chép vào ổ C: ảo rồi chạy (DBox không cho ổ C: ảo nhìn thấy ổ cứng
// Mac, nên file người dùng muốn dùng phải được chép vào).
//
//   file cài (setup/install/installer.exe, .msi)  -> C:\users\<user>\Downloads\DBox\  rồi chạy
//   .exe thường (app không cần cài)              -> Desktop của Windows (thành icon) rồi chạy
//   .zip                                          -> giải nén vào Downloads\DBox\<tên>\; chạy file
//                                                    cài / .exe duy nhất bên trong, không thì mở thư mục
//   thư mục                                       -> Desktop của Windows; có file cài thì chạy nó
//
// Chép bằng `cp -c` (nhân bản APFS: tức thì, không tốn thêm dung lượng khi cùng ổ đĩa).
use std::path::{Path, PathBuf};

use serde::Serialize;

/// Việc cần làm sau khi chép: mở gì, với tham số nào.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Launch {
    pub name: String,
    /// Lệnh có sẵn của Wine (vd "msiexec", "winefile") hoặc đường dẫn Unix tới .exe.
    pub target: String,
    pub args: Vec<String>,
    /// Coi cửa sổ của MỌI tiến trình Windows mới là của lần chạy này. Dùng cho trình cài đặt:
    /// nhiều trình cài (Inno Setup, NSIS) mở cửa sổ ở một tiến trình con khác tên.
    pub loose: bool,
}

#[derive(Serialize, Clone, Debug)]
pub struct Imported {
    pub source: String,
    /// installer | msi | app | zip | folder | unsupported
    pub kind: String,
    /// Đường dẫn trong ổ C: ảo (Unix) và dạng Windows (C:\...).
    pub dest: String,
    pub win_path: String,
    pub launch: Option<Launch>,
    pub message: String,
}

pub(crate) fn user_dir(prefix: &Path) -> PathBuf {
    let user = std::env::var("USER").unwrap_or_else(|_| "user".into());
    prefix.join("drive_c/users").join(user)
}

/// Đường dẫn Unix trong drive_c -> dạng Windows "C:\...". None nếu nằm ngoài ổ C:.
pub fn to_windows(prefix: &Path, p: &Path) -> Option<String> {
    let rel = p.strip_prefix(prefix.join("drive_c")).ok()?;
    let s = rel.to_string_lossy().replace('/', "\\");
    Some(format!("C:\\{s}"))
}

/// Đường dẫn Windows "C:\..." -> đường dẫn Unix trong ổ C: ảo. Không phân biệt hoa thường (như
/// Windows): nếu tên đúng y không có, tìm tên khớp khi bỏ qua hoa thường.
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

/// Tham số tương thích cho một .exe, kèm lý do (ghi vào log).
/// - App nhúng trình duyệt CEF (có libcef.dll trong thư mục của nó, sâu tối đa 3 cấp): tắt GPU
///   của CEF. Trên Wine/macOS, CEF vẽ bằng GPU ở một tiến trình riêng rồi chia sẻ texture sang
///   tiến trình hiển thị; việc chia sẻ đó không chạy, nên khung nội dung đen xì. Kiểm chứng:
///   Garena 2.0.1909 (FC Online) trên Wine CrossOver + DXMT: đen -> hiện đủ nội dung.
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

/// DLL của bộ VC++ runtime (Microsoft) mà app hay kèm theo cạnh file .exe.
const VC_RUNTIME_DLLS: &[&str] = &[
    "vcruntime140", "vcruntime140_1", "msvcp140", "msvcp140_1", "msvcp140_2",
    "msvcp140_atomic_wait", "msvcp140_codecvt_ids", "concrt140", "vccorlib140",
];

/// Tìm các .exe có kèm VC++ runtime thật trong cùng thư mục: trả (tên exe viết thường, các DLL đó).
/// Wine mặc định dùng bản builtin của nó thay cho các DLL này (kể cả khi app kèm bản thật).
/// Phần mềm bảo vệ như Themida kiểm tra các DLL runtime và hỏng khi gặp bản builtin: FC Online
/// (fclauncher.exe) quay 99% CPU, không hiện cửa sổ. Dùng bản app kèm theo ("native") thì chạy.
/// Bỏ qua C:\windows; không đi theo symlink.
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

/// Nội dung file .reg đặt DllOverrides "native,builtin" theo từng exe (HKCU\Software\Wine\AppDefaults).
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

/// Quy tắc ép chạy dạng cửa sổ: (exe đánh dấu đúng game, file cấu hình cùng thư mục, khoá, giá trị
/// cửa sổ). Game toàn màn hình trên Wine/macOS phủ kín màn hình Mac, nằm trên mọi cửa sổ và hay
/// đen màn; ở dạng cửa sổ thì DBox gắn được nó vào khung. Game tự ghi lại giá trị toàn màn hình
/// (vd sau khi bấm PLAY), nên DBox đặt lại trước mỗi lần chạy (xem main::enforce_windowed).
pub const WINDOWED_RULES: &[(&str, &str, &str, &str)] = &[
    // FC Online (Garena): mojitodata\customoptions.ini, FULLSCREEN=1 là toàn màn hình.
    ("fczf.exe", "customoptions.ini", "FULLSCREEN", "0"),
];

/// Tìm các file cấu hình khớp WINDOWED_RULES: (đường dẫn file, khoá, giá trị cửa sổ).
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

/// Dòng đầu của file dxmt.conf do DBox tạo. File không có dòng này là của người dùng: không ghi đè.
pub const DXMT_CONF_MARK: &str = "# DBox: file này do DBox tạo. Xoá dòng này để DBox không ghi đè.";

/// Cấu hình DXMT theo game: (exe đánh dấu đúng game, nội dung dxmt.conf). DXMT đọc `dxmt.conf`
/// trong thư mục làm việc của tiến trình (src/util/config/config.cpp, DXMT v0.80); game do
/// launcher mở nên biến môi trường DXMT_* không chắc tới được game, file thì luôn tới.
/// Mục `[exe]` giới hạn cấu hình cho đúng exe đó.
pub const DXMT_RULES: &[(&str, &str)] = &[
    // FC Online: game không giới hạn FPS (FRAMELIMIT=0) và nghẽn ở CPU (Rosetta), nên thời gian
    // khung hình dao động. Để Metal (CoreAnimation) giữ nhịp 60 khung/giây: khung đều, đỡ giật.
    // 60 là ước số của 120 Hz (màn hình MacBook) và 60 Hz (màn hình ngoài) như DXMT yêu cầu.
    // shaderMetalVersion=310: dịch shader sang Metal 3.1 thay vì 3.2 (mặc định trên macOS 15+).
    // Thử nghiệm: FC Online làm GPU kẹt ở một gói lệnh không bao giờ xong (GPU 99% đến khi tắt
    // game, 2026-12-05); đổi phiên bản Metal của shader để xem có tránh được shader lỗi không.
    ("fczf.exe", "[fczf.exe]\nd3d11.preferredMaxFrameRate = 60\ndxmt.shaderMetalVersion = 310\n"),
];

/// Tìm thư mục game khớp DXMT_RULES: (đường dẫn dxmt.conf, nội dung mong muốn).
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

/// Ghi dxmt.conf nếu chưa có, hoặc nếu là file DBox tạo mà nội dung đã cũ.
/// Không đụng file người dùng tự viết (thiếu dòng DXMT_CONF_MARK). Trả true nếu đã ghi.
pub fn write_dxmt_conf(path: &Path, body: &str) -> bool {
    let want = format!("{DXMT_CONF_MARK}\n{body}");
    match std::fs::read_to_string(path) {
        Ok(cur) if cur == want || !cur.starts_with(DXMT_CONF_MARK) => false,
        _ => std::fs::write(path, want).is_ok(),
    }
}

/// Đặt `key=val` trong file kiểu ini (giữ nguyên các dòng khác và kiểu xuống dòng).
/// Trả true nếu đã sửa file.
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

/// Dấu hiệu của các bộ tạo trình cài đặt phổ biến, tìm trong phần đầu file .exe.
/// Kiểm chứng: Notepad++ (NSIS) có "NullsoftInst", Firefox (7-Zip SFX) có "7zS.sfx".
const INSTALLER_MARKS: &[&[u8]] = &[
    b"NullsoftInst",          // NSIS
    b"Inno Setup Setup Data", // Inno Setup
    b"InstallShield",
    b".wixburn",              // WiX Burn bundle
    b"7zS.sfx",               // 7-Zip SFX (vd trình cài Firefox)
    b"7zSD.sfx",
    b"Setup Factory",
    b"InstallAware",
    b"SquirrelSetup",
];

/// Có phải trình cài đặt không: theo tên file, hoặc dấu hiệu trong 4 MB đầu.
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

/// Tên đích chưa tồn tại: "x.exe", rồi "x (2).exe", "x (3).exe"...
pub(crate) fn unique(dir: &Path, name: &str) -> PathBuf {
    let p = dir.join(name);
    if !p.exists() {
        return p;
    }
    let path = Path::new(name);
    let (stem, ext) = (stem_of(path), path.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default());
    (2..1000).map(|i| dir.join(format!("{stem} ({i}){ext}"))).find(|p| !p.exists()).unwrap_or(p)
}

/// Các .exe trong thư mục (sâu tối đa 2 cấp), file cài đứng trước.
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

/// Mở một thư mục trong ổ C: ảo bằng File Manager của DBox (open_app target "filemanager").
fn open_folder(prefix: &Path, p: &Path) -> Option<Launch> {
    Some(Launch { name: format!("Thư mục {}", stem_of(p)), target: "filemanager".into(), args: vec![to_windows(prefix, p)?], loose: false })
}

/// Sau khi chép/giải nén một thư mục: chạy file cài, hoặc .exe duy nhất, không thì mở thư mục.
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

/// Nhập một đường dẫn (lập kế hoạch rồi thực hiện ngay, không tiến độ). Đường nhập có xác nhận
/// và tiến độ nằm ở importplan.rs.
pub fn import(prefix: &Path, src: &Path) -> Result<Imported, String> {
    crate::importplan::import_one(prefix, src)
}

/// Mở một shortcut: đọc .lnk để chạy thẳng file .exe đích (theo dõi được đúng tiến trình, thêm
/// được tham số tương thích). Không đọc được thì nhờ start.exe mở (loose: chương trình thật chạy
/// ở tiến trình khác).
pub(crate) fn lnk_launch(prefix: &Path, p: &Path) -> Option<Launch> {
    if let Some(l) = crate::lnk::read(p) {
        if let Some(exe) = from_windows(prefix, &l.target).filter(|e| e.is_file() && ext_of(e) == "exe") {
            return Some(Launch { name: stem_of(p), target: exe.display().to_string(), args: crate::lnk::split_args(&l.args), loose: true });
        }
    }
    let w = to_windows(prefix, p)?;
    Some(Launch { name: stem_of(p), target: "start".into(), args: vec![w], loose: true })
}

/// Một icon lấy từ Desktop / Start Menu của Windows.
#[derive(Clone, Debug)]
pub struct DesktopItem {
    pub name: String,
    pub launch: Launch,
    /// "lnk" | "exe" | "folder"
    pub icon: &'static str,
    /// Đường dẫn Unix của file .lnk/.exe/thư mục gốc (để đổi tên, xoá).
    pub path: String,
    /// Shortcut mà đích (trong ổ C:) không còn tồn tại.
    pub broken: bool,
    /// Lệnh gỡ cài đặt nếu tìm thấy (unins000.exe cạnh đích, hoặc shortcut "Uninstall" cùng thư mục Start Menu).
    pub uninstall: Option<Launch>,
    /// Thư mục chứa đích, dạng Windows "C:\..." (cho "Mở vị trí tệp"). Rỗng nếu không biết.
    pub location: String,
}

const UNINSTALL_WORDS: [&str; 4] = ["uninstall", "gỡ", "go cai", "remove"];

/// Đích của .lnk nằm trong ổ C: mà không còn tồn tại thì coi là hỏng. Đích ngoài ổ C: (không kiểm
/// tra được) hoặc trong C:\windows (Wine tự quản) không bị coi là hỏng.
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
    // Shortcut "Uninstall" cạnh shortcut này, trong thư mục con của Start Menu.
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

/// Shortcut trong Start Menu (trình cài thường chỉ tạo ở đây, không tạo trên Desktop). Bỏ mục
/// gỡ cài đặt, hướng dẫn, trang web.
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

/// Icon trên desktop DBox lấy từ Desktop của Windows (của người dùng và Public): shortcut
/// (.lnk do trình cài đặt tạo), .exe, thư mục; sau đó là Start Menu.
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
        // Cùng tên file nhưng không có exe đánh dấu: không đụng tới.
        std::fs::create_dir_all(c.join("Other")).unwrap();
        std::fs::write(c.join("Other/customoptions.ini"), "FULLSCREEN=1\n").unwrap();
        let found = windowed_configs(&c);
        assert_eq!(found, vec![(ini.clone(), "FULLSCREEN", "0")]);
        assert!(set_ini_value(&ini, "FULLSCREEN", "0"));
        assert_eq!(
            std::fs::read_to_string(&ini).unwrap(),
            "FULLSCREEN=0\r\nSCREEN_WIDTH=1280\r\nACTIVATED_FULLSCREEN_DISPLAY=0\r\n"
        );
        assert!(!set_ini_value(&ini, "FULLSCREEN", "0")); // đã đúng: không ghi lại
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
        assert!(!write_dxmt_conf(&conf, body)); // đã đúng: không ghi lại
        assert!(write_dxmt_conf(&conf, "[fczf.exe]\nd3d11.preferredMaxFrameRate = 30\n")); // của DBox, cũ: cập nhật
        std::fs::write(&conf, "d3d11.preferredMaxFrameRate = 120\n").unwrap(); // người dùng tự viết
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
        // C:\windows bị bỏ qua; thư mục chỉ có msvcp140 (không có vcruntime140) không tính.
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
        // File thật trong dl/ (bỏ qua nếu không có).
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
        // Thả lại cùng file: không ghi đè.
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

        // Thư mục game không có file cài: thành icon thư mục, không tự chạy.
        let r = import(&pre, &src.join("Game")).unwrap();
        assert_eq!(r.kind, "folder");
        assert!(r.launch.is_none());
        assert!(Path::new(&r.dest).join("data/x.dat").exists(), "chép thiếu file con");
        // Thư mục có setup.exe: chạy file cài.
        let r = import(&pre, &src.join("Tool")).unwrap();
        assert!(r.launch.unwrap().target.ends_with("Tool/setup.exe"));

        let items = desktop_items(&pre);
        let names: Vec<_> = items.iter().map(|i| format!("{}:{}", i.name, i.icon)).collect();
        assert!(names.contains(&"MyApp:exe".to_string()) && names.contains(&"Game:folder".to_string()), "{names:?}");
        let _ = std::fs::remove_dir_all(&pre);
        let _ = std::fs::remove_dir_all(&src);
    }
}
