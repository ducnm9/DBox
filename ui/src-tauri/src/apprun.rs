// Chạy app Windows và theo dõi nó: ghi log từng lần chạy, tìm lỗi đã biết trong log,
// biết khi nào app có cửa sổ, thoát bình thường, crash, hay không mở được.
//
// Mỗi lần chạy:
//   ~/Library/Logs/DBox/apps/<tên>-<thời gian>.log  (giữ MAX_LOGS lần gần nhất, tối đa MAX_LOG_BYTES)
//   đầu file: bối cảnh (macOS, Wine, file .exe 32/64-bit, DirectX nó dùng, biến môi trường Wine).
// Sự kiện "app-run" gửi lên UI mỗi khi trạng thái đổi.
use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;

const MAX_LOGS: usize = 20;
const MAX_LOG_BYTES: u64 = 5 * 1024 * 1024;
/// Chế độ chẩn đoán ghi rất nhiều: cho phép log lớn hơn.
const MAX_DIAG_LOG_BYTES: u64 = 100 * 1024 * 1024;

/// Nhóm kênh log Wine cho chế độ chẩn đoán (chỉ bật trong một lần chạy).
/// Trả giá trị WINEDEBUG, hoặc None nếu tên nhóm lạ.
pub fn diag_preset(name: &str) -> Option<&'static str> {
    Some(match name {
        // ngoại lệ + DLL được nạp/không nạp được: hay dùng nhất khi app crash hoặc không mở
        "crash" => "err+all,fixme-all,+seh,+loaddll,+module",
        // đồ hoạ: wined3d, DXGI, Direct3D
        "graphics" => "err+all,fixme-all,+d3d,+dxgi,+d3d9,+d3d11,+opengl",
        // âm thanh
        "sound" => "err+all,fixme-all,+dsound,+mmdevapi,+winmm,+coreaudio",
        // mạng: socket, HTTP, chứng chỉ
        "network" => "err+all,fixme-all,+winsock,+winhttp,+wininet,+secur32,+crypt",
        _ => return None,
    })
}
/// Sau chừng này giây mà app vẫn chạy nhưng chưa có cửa sổ: báo "không mở được".
/// Đổi được bằng biến môi trường DBOX_NO_WINDOW_SECS (dùng khi kiểm thử).
fn no_window_secs() -> u64 {
    std::env::var("DBOX_NO_WINDOW_SECS").ok().and_then(|v| v.parse().ok()).unwrap_or(30)
}
const MAX_FINDINGS: usize = 20;

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum State {
    /// Đang chạy, chưa có cửa sổ.
    Starting,
    /// Đã có cửa sổ.
    Running,
    /// Vẫn chạy nhưng quá NO_WINDOW_SECS chưa có cửa sổ (treo, hoặc chạy ngầm).
    NoWindow,
    /// Thoát, không thấy lỗi.
    Exited,
    /// Thoát vì crash (ngoại lệ không xử lý, gọi hàm Wine chưa có).
    Crashed,
    /// Không chạy được (thiếu DLL, mã thoát lỗi khi chưa từng có cửa sổ).
    Failed,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Finding {
    /// crash | missing_api | missing_dll | dx11 | arch32 | no_window | exit_code
    pub kind: String,
    /// Thông báo tiếng Việt cho người dùng.
    pub message: String,
    /// Dòng log gốc (hoặc chi tiết kỹ thuật).
    pub detail: String,
}

#[derive(Serialize, Clone, Debug)]
pub struct Run {
    pub id: u64,
    pub name: String,
    pub target: String,
    pub pid: i32,
    pub log_path: String,
    pub state: State,
    pub exit_code: Option<i32>,
    pub seconds: u64,
    /// Bao lâu sau khi mở thì có cửa sổ đầu tiên (giây). None: chưa/không có.
    pub window_secs: Option<f32>,
    /// DBox chủ động đóng app (thoát DBox, bộ thử): mã thoát lúc đó không phản ánh lỗi.
    pub closed_by_dbox: bool,
    /// Thông tin về file .exe (đọc trước khi chạy).
    pub exe_info: Option<ExeInfo>,
    pub findings: Vec<Finding>,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct ExeInfo {
    /// "x86" (32-bit) | "x64" | "arm64" | "?"
    pub arch: String,
    /// Các DLL đồ hoạ nó import trực tiếp (vd d3d9.dll, d3d11.dll).
    pub graphics: Vec<String>,
    /// Tất cả DLL import trực tiếp.
    pub imports: Vec<String>,
}

static NEXT_ID: AtomicU64 = AtomicU64::new(1);
/// Bộ chạy hiện tại có DirectX 10/11 (Wine CrossOver + DXMT) không. Không có thì cảnh báo app D3D11.
static DX11_OK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn set_dx11_supported(ok: bool) {
    DX11_OK.store(ok, Ordering::Relaxed);
}
static RUNS: Mutex<Vec<Run>> = Mutex::new(Vec::new());

/// Đánh dấu DBox sắp tự đóng app này (mã thoát sau đó không coi là lỗi).
pub fn mark_closing(id: u64) {
    if let Ok(mut runs) = RUNS.lock() {
        if let Some(r) = runs.iter_mut().find(|r| r.id == id) {
            r.closed_by_dbox = true;
        }
    }
}

/// Như mark_closing, cho mọi app đang chạy (khi thoát DBox).
pub fn mark_all_closing() {
    if let Ok(mut runs) = RUNS.lock() {
        for r in runs.iter_mut().filter(|r| matches!(r.state, State::Starting | State::Running | State::NoWindow)) {
            r.closed_by_dbox = true;
        }
    }
}

/// Tên các file .exe có thể sở hữu cửa sổ của một lệnh. Vd cửa sổ của wineconsole/cmd
/// thuộc conhost.exe (tiến trình riêng hiển thị console).
pub fn window_exe_names(exe: &str) -> Vec<String> {
    let e = exe.to_ascii_lowercase();
    let mut v = vec![e.clone()];
    if e == "wineconsole.exe" || e == "cmd.exe" {
        v.push("conhost.exe".into());
    }
    v
}

/// Một lần chạy theo id.
pub fn get(id: u64) -> Option<Run> {
    RUNS.lock().ok()?.iter().find(|r| r.id == id).cloned()
}

/// Các lần chạy gần đây (mới nhất trước).
pub fn recent() -> Vec<Run> {
    let mut v = RUNS.lock().map(|r| r.clone()).unwrap_or_default();
    v.reverse();
    v
}

pub fn logs_dir() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".into());
    PathBuf::from(home).join("Library/Logs/DBox/apps")
}

// ---- Nhận diện lỗi đã biết trong log Wine -------------------------------------
// Mỗi mẫu lấy từ lỗi đã gặp thật (xem docs/debugging.md, tests/crash/crashtest.c).

/// Tìm lỗi đã biết trong một dòng log. None nếu dòng bình thường.
pub fn match_line(line: &str) -> Option<Finding> {
    let l = line.trim();
    // "wine: Call from 0000... to unimplemented function KERNEL32.dll.BaseDumpAppcompatCache, aborting"
    if let Some(i) = l.find("unimplemented function ") {
        let rest = &l[i + "unimplemented function ".len()..];
        let func = rest.split([',', ' ']).next().unwrap_or(rest);
        return Some(Finding {
            kind: "missing_api".into(),
            message: format!("App gọi hàm Windows {func} mà bản Wine này chưa có, nên bị dừng."),
            detail: l.into(),
        });
    }
    // "err:module:import_dll Library foo.dll (which is needed by L"...") not found"
    if l.contains("import_dll Library ") && l.contains("not found") {
        let after = l.split("Library ").nth(1).unwrap_or("");
        let dll = after.split_whitespace().next().unwrap_or("?").to_string();
        return Some(Finding {
            kind: "missing_dll".into(),
            message: format!("App cần {dll} nhưng ổ C: ảo chưa có.{}", missing_dll_hint(&dll)),
            detail: l.into(),
        });
    }
    // dlls/mscoree/metahost.c: ERR("Wine Mono is not installed\n")
    if l.contains("Wine Mono is not installed") {
        return Some(Finding {
            kind: "missing_mono".into(),
            message: "App viết bằng .NET nhưng ổ C: ảo chưa cài Wine Mono (bản .NET của Wine).".into(),
            detail: l.into(),
        });
    }
    // dlls/ntdll/loader.c: MESSAGE("wine: could not load kernel32.dll, status %lx\n")
    if l.contains("could not load kernel32.dll") {
        return Some(Finding {
            kind: "broken_prefix".into(),
            message: "Ổ C: ảo bị hỏng (không nạp được kernel32.dll). Cần tạo lại ổ C: ảo.".into(),
            detail: l.into(),
        });
    }
    // dlls/ntdll/loader.c: ERR("could not load %s, status %lx\n") (DLL có nhưng không nạp được)
    if l.contains(":err:module:") && l.contains("could not load ") {
        let what = l.split("could not load ").nth(1).unwrap_or("").split(", status").next().unwrap_or("?");
        return Some(Finding {
            kind: "load_fail".into(),
            message: format!("Không nạp được {what} (file có nhưng hỏng, sai kiến trúc 32/64-bit, hoặc thiếu DLL phụ thuộc)."),
            detail: l.into(),
        });
    }
    // Kênh winediag: Wine dành riêng để báo người dùng về cấu hình thiếu/sai.
    // vd "0024:err:winediag:nodrv_CreateWindow Application tried to create a window, but no driver could be loaded."
    if l.contains(":err:winediag:") {
        let text = l.split(":err:winediag:").nth(1).unwrap_or("");
        let text = text.split_once(' ').map(|(_, t)| t).unwrap_or(text).trim();
        return Some(Finding {
            kind: "wine_diag".into(),
            message: format!("Wine cảnh báo: {text}"),
            detail: l.into(),
        });
    }
    // Ngăn xếp hỏng, Wine không chuyển được ngoại lệ cho app (gặp ở dxtest32 D3D9):
    // "0748:err:seh:NtRaiseException Exception frame is not in stack limits => unable to dispatch exception."
    if l.contains(":err:seh:") && l.contains("unable to dispatch exception") {
        return Some(Finding {
            kind: "crash".into(),
            message: "App bị crash (ngăn xếp hỏng, không xử lý được ngoại lệ).".into(),
            detail: l.into(),
        });
    }
    // "wine: Unhandled page fault on write access to 0000000000000000 at address ..."
    // "wine: Unhandled exception 0xc0000409 in thread ..." / "Unhandled stack overflow"
    if l.contains("Unhandled page fault")
        || l.contains("Unhandled exception")
        || l.contains("Unhandled stack overflow")
        || l.contains("Unhandled illegal instruction")
        || l.contains("Unhandled privileged instruction")
    {
        return Some(Finding {
            kind: "crash".into(),
            message: "App bị crash (lỗi truy cập bộ nhớ hoặc ngoại lệ không được xử lý).".into(),
            detail: l.into(),
        });
    }
    None
}

/// Gợi ý theo tên DLL thường thiếu.
fn missing_dll_hint(dll: &str) -> &'static str {
    let d = dll.to_ascii_lowercase();
    if d.starts_with("msvcp") || d.starts_with("vcruntime") || d.starts_with("msvcr") || d.starts_with("concrt") {
        " Thường cần cài Microsoft Visual C++ Redistributable."
    } else if d.starts_with("mscoree") || d.contains("clr") {
        " App viết bằng .NET: cần cài .NET Framework."
    } else if d.starts_with("d3dx") || d.starts_with("xinput") || d.starts_with("xaudio") || d.starts_with("x3daudio") || d.starts_with("d3dcompiler") {
        " Thường cần cài DirectX End-User Runtime."
    } else {
        ""
    }
}

// ---- Đọc file .exe (PE) ---------------------------------------------------------

/// Đọc kiến trúc và danh sách DLL import của file .exe. None nếu không phải PE.
pub fn inspect_exe(path: &Path) -> Option<ExeInfo> {
    // Chỉ đọc đúng các đoạn cần (header, bảng section, import) bằng seek: game có thể nặng
    // hàng trăm MB, không nên nạp cả file vào RAM.
    use std::io::{Read, Seek, SeekFrom};
    let file = std::cell::RefCell::new(std::fs::File::open(path).ok()?);
    let read_at = |o: usize, n: usize| -> Option<Vec<u8>> {
        let mut f = file.borrow_mut();
        f.seek(SeekFrom::Start(o as u64)).ok()?;
        let mut buf = vec![];
        Read::by_ref(&mut *f).take(n as u64).read_to_end(&mut buf).ok()?;
        (buf.len() == n).then_some(buf)
    };
    let u16at = |o: usize| read_at(o, 2).map(|b| u16::from_le_bytes([b[0], b[1]]));
    let u32at = |o: usize| read_at(o, 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    if read_at(0, 2)? != b"MZ" {
        return None;
    }
    let pe = u32at(0x3c)? as usize;
    if read_at(pe, 4)? != b"PE\0\0" {
        return None;
    }
    let machine = u16at(pe + 4)?;
    let nsect = u16at(pe + 6)? as usize;
    let opt_size = u16at(pe + 20)? as usize;
    let opt = pe + 24;
    let magic = u16at(opt)?;
    let arch = match machine {
        0x014c => "x86",
        0x8664 => "x64",
        0xaa64 => "arm64",
        _ => "?",
    }
    .to_string();
    // Thư mục dữ liệu số 1 = import table.
    let dd = opt + if magic == 0x20b { 112 } else { 96 };
    let imp_rva = u32at(dd + 8)? as usize;
    let sects = opt + opt_size;
    let rva_to_off = |rva: usize| -> Option<usize> {
        for i in 0..nsect {
            let s = sects + i * 40;
            let va = u32at(s + 12)? as usize;
            let vsize = (u32at(s + 8)? as usize).max(u32at(s + 16)? as usize);
            let raw = u32at(s + 20)? as usize;
            if rva >= va && rva < va + vsize {
                return Some(rva - va + raw);
            }
        }
        None
    };
    let mut imports = vec![];
    if imp_rva != 0 {
        if let Some(mut o) = rva_to_off(imp_rva) {
            for _ in 0..512 {
                let name_rva = u32at(o + 12).unwrap_or(0) as usize;
                if name_rva == 0 {
                    break;
                }
                if let Some(no) = rva_to_off(name_rva) {
                    // Tên DLL ngắn: đọc tối đa 256 byte (có thể ngắn hơn nếu sát cuối file).
                    let mut tail = vec![];
                    {
                        let mut f = file.borrow_mut();
                        if f.seek(SeekFrom::Start(no as u64)).is_err() || Read::by_ref(&mut *f).take(256).read_to_end(&mut tail).is_err() {
                            break;
                        }
                    }
                    let end = tail.iter().position(|&b| b == 0).unwrap_or(tail.len());
                    imports.push(String::from_utf8_lossy(&tail[..end]).to_ascii_lowercase());
                }
                o += 20;
            }
        }
    }
    let graphics = imports
        .iter()
        .filter(|d| {
            d.starts_with("d3d") && !d.starts_with("d3dx") && !d.starts_with("d3dcompiler")
                || d.as_str() == "ddraw.dll"
                || d.as_str() == "dxgi.dll"
                || d.as_str() == "opengl32.dll"
                || d.starts_with("vulkan")
        })
        .cloned()
        .collect();
    Some(ExeInfo { arch, graphics, imports })
}

/// Lưu ý sẵn từ file .exe (trước khi chạy), dựa trên giới hạn đã đo.
fn exe_findings(info: &ExeInfo) -> Vec<Finding> {
    let mut v = vec![];
    let d3d10_11 = info.graphics.iter().any(|d| d == "d3d11.dll" || d == "d3d10.dll" || d == "d3d10_1.dll");
    let d3d12 = info.graphics.iter().any(|d| d == "d3d12.dll");
    if d3d12 || (d3d10_11 && !DX11_OK.load(Ordering::Relaxed)) {
        v.push(Finding {
            kind: "dx11".into(),
            message: if d3d12 {
                "App dùng DirectX 12: chưa hỗ trợ (DXMT chỉ có DirectX 10/11), có thể không chạy hoặc crash.".into()
            } else {
                "App dùng DirectX 10/11: bộ chạy Wine Staging chưa hỗ trợ (chỉ mức 9_3). Hãy đổi sang bộ chạy CrossOver + DXMT trong Start menu.".into()
            },
            detail: format!("import: {}", info.graphics.join(", ")),
        });
    }
    if info.arch == "x86" {
        v.push(Finding {
            kind: "arch32".into(),
            message: "App 32-bit: chạy chậm hơn bản 64-bit và đồ hoạ DirectX 9 có thể không ổn định.".into(),
            detail: "PE machine 0x014c".into(),
        });
    }
    v
}

// ---- Chạy và theo dõi -------------------------------------------------------------

fn now_stamp() -> String {
    crate::dlog::stamp_compact()
}

fn slug(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' })
        .collect();
    let s = s.trim_matches('-').to_string();
    if s.is_empty() { "app".into() } else { s.chars().take(40).collect() }
}

/// Xoá log cũ, chỉ giữ (MAX_LOGS - 1) file mới nhất để chỗ cho file sắp tạo.
fn rotate(dir: &Path) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut files: Vec<(std::time::SystemTime, PathBuf)> = rd
        .filter_map(|e| e.ok())
        .filter(|e| e.path().extension().map(|x| x == "log" || x == "txt").unwrap_or(false))
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    files.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, p) in files.into_iter().skip(MAX_LOGS - 1) {
        let _ = std::fs::remove_file(p);
    }
}

fn sh(cmd: &str, args: &[&str]) -> String {
    Command::new(cmd)
        .args(args)
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default()
}

/// Thông tin máy: không đổi khi DBox đang chạy, chỉ hỏi hệ thống một lần
/// (mỗi lần hỏi là vài tiến trình con, làm chậm lúc mở app).
fn mac_info() -> &'static str {
    static INFO: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    INFO.get_or_init(|| {
        format!(
            "{} ({}), {}",
            sh("sw_vers", &["-productVersion"]),
            sh("sw_vers", &["-buildVersion"]),
            sh("sysctl", &["-n", "machdep.cpu.brand_string"])
        )
    })
}

/// Phiên bản Wine (`wine --version` mất cả trăm ms): nhớ theo đường dẫn file.
fn wine_version(wine: &Path) -> String {
    static CACHE: std::sync::Mutex<Option<HashMap<PathBuf, String>>> = std::sync::Mutex::new(None);
    if let Some(v) = CACHE.lock().ok().and_then(|g| g.as_ref().and_then(|m| m.get(wine).cloned())) {
        return v;
    }
    let v = sh(wine.to_str().unwrap_or("wine"), &["--version"]);
    if !v.is_empty() {
        if let Ok(mut g) = CACHE.lock() {
            g.get_or_insert_with(HashMap::new).insert(wine.to_path_buf(), v.clone());
        }
    }
    v
}

/// Bối cảnh ghi ở đầu mỗi file log.
fn header(name: &str, target: &str, args: &[String], info: &Option<ExeInfo>, wine: &Path, env: &[(String, String)]) -> String {
    let mut h = String::new();
    h += &format!("# DBox: {name}\n");
    h += &format!("# thời gian   : {}\n", crate::dlog::timestamp());
    h += &format!("# lệnh        : {target} {}\n", args.join(" "));
    h += &format!("# macOS       : {}\n", mac_info());
    h += &format!("# Wine        : {} ({})\n", wine_version(wine), wine.display());
    match info {
        Some(i) => {
            h += &format!("# exe         : {}, DLL đồ hoạ: {}\n", i.arch, if i.graphics.is_empty() { "(không import trực tiếp)".into() } else { i.graphics.join(", ") });
            h += &format!("# imports     : {}\n", i.imports.join(" "));
        }
        None => h += "# exe         : (lệnh có sẵn của Wine hoặc không đọc được file)\n",
    }
    for (k, v) in env {
        h += &format!("# {k:<12}: {v}\n");
    }
    h += "# ----------------------------------------------------------------------\n";
    h
}

/// Báo trạng thái mới của một lần chạy (DBox gửi sự kiện "app-run" lên UI).
pub type Notify = Arc<dyn Fn(&Run) + Send + Sync>;

fn update(id: u64, notify: &Notify, f: impl FnOnce(&mut Run)) {
    let snapshot = {
        let Ok(mut runs) = RUNS.lock() else { return };
        let Some(r) = runs.iter_mut().find(|r| r.id == id) else { return };
        f(r);
        r.clone()
    };
    notify(&snapshot);
}

/// Có cửa sổ nào thuộc lần chạy này không: cùng pid, hoặc cùng tên file .exe
/// (launcher hay mở game ở tiến trình con).
pub type HasWindow = Arc<dyn Fn(i32, &str) -> bool + Send + Sync>;

/// Mở app qua scripts/run-desktop.sh và theo dõi nó. Trả id lần chạy.
/// `run_desktop`: đường dẫn script; `wine`: binary wine (để ghi phiên bản vào log).
pub fn launch(
    notify: Notify,
    run_desktop: &Path,
    wine: &Path,
    root: &Path,
    name: &str,
    target: &str,
    args: &[String],
    extra_env: &[(String, String)],
    has_window: HasWindow,
    diag: Option<&str>,
) -> Result<u64, String> {
    let diag_debug = match diag {
        Some(d) => Some(diag_preset(d).ok_or_else(|| format!("Không có chế độ chẩn đoán '{d}'"))?.to_string()),
        None => None,
    };
    let max_bytes = if diag_debug.is_some() { MAX_DIAG_LOG_BYTES } else { MAX_LOG_BYTES };
    let dir = logs_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("Không tạo được thư mục log {}: {e}", dir.display()))?;
    rotate(&dir);
    // Thêm số thứ tự nếu file đã tồn tại (hai lần mở trong cùng một giây không ghi đè log nhau).
    let base = format!("{}{}-{}", slug(name), if diag.is_some() { "-chandoan" } else { "" }, now_stamp());
    let mut log_path = dir.join(format!("{base}.log"));
    let mut n = 2;
    while log_path.exists() {
        log_path = dir.join(format!("{base}-{n}.log"));
        n += 1;
    }

    let exe_path = Path::new(target);
    let info = if exe_path.is_absolute() { inspect_exe(exe_path) } else { None };
    // Tên file .exe để nhận ra cửa sổ của app. Lệnh có sẵn như "notepad" không có đuôi;
    // Wine chạy chúng qua start.exe ở một tiến trình khác, nên chỉ khớp được theo tên này.
    let exe_name = exe_path
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .map(|s| if s.to_ascii_lowercase().ends_with(".exe") { s } else { format!("{s}.exe") })
        .unwrap_or_else(|| format!("{target}.exe"));

    // Biến môi trường Wine thật sự dùng (ghi vào log): giá trị truyền vào > môi trường của
    // DBox > mặc định (giữ log lỗi, tắt fixme, MoltenVK chỉ báo lỗi).
    let mut env: Vec<(String, String)> = vec![];
    for (k, def) in [("WINEDEBUG", Some("err+all,fixme-all")), ("MVK_CONFIG_LOG_LEVEL", Some("1")), ("WINEDLLOVERRIDES", None), ("WINE_D3D_CONFIG", None)] {
        let forced = if k == "WINEDEBUG" { diag_debug.clone() } else { None };
        let mut v = forced.or_else(|| extra_env.iter().find(|(x, _)| x == k).map(|(_, v)| v.clone()))
            .or_else(|| std::env::var(k).ok())
            .or_else(|| def.map(String::from));
        if k == "WINEDLLOVERRIDES" {
            // Tắt winemenubuilder: mặc định nó tạo app giả trong ~/Applications của Mac mỗi khi
            // cài app Windows (DBox giữ mọi thứ trong ổ C: ảo).
            v = Some(match v {
                Some(x) if !x.is_empty() => format!("{x};winemenubuilder.exe=d"),
                _ => "winemenubuilder.exe=d".into(),
            });
        }
        if let Some(v) = v {
            env.push((k.to_string(), v));
        }
    }
    std::fs::write(&log_path, header(name, target, args, &info, wine, &env)).map_err(|e| e.to_string())?;
    // Chế độ nối thêm: luồng theo dõi cũng ghi vào file này ("có cửa sổ", "kết thúc").
    let mut file = std::fs::OpenOptions::new().append(true).open(&log_path).map_err(|e| e.to_string())?;

    let mut cmd = Command::new("bash");
    cmd.arg(run_desktop)
        .arg(target)
        .args(args)
        .current_dir(root)
        .env("DBOX_CAPTURE", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    for (k, v) in &env {
        cmd.env(k, v);
    }
    let mut child = cmd.spawn().map_err(|e| format!("Không chạy được {target}: {e}"))?;
    // run-desktop.sh `exec` thẳng vào wine nên pid này là pid của chương trình Windows.
    let pid = child.id() as i32;
    let stdout = child.stdout.take().ok_or("không lấy được đầu ra")?;

    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let pre = info.as_ref().map(exe_findings).unwrap_or_default();
    let run = Run {
        id,
        name: name.into(),
        target: target.into(),
        pid,
        log_path: log_path.display().to_string(),
        state: State::Starting,
        exit_code: None,
        seconds: 0,
        window_secs: None,
        closed_by_dbox: false,
        exe_info: info,
        findings: pre.clone(),
    };
    if let Ok(mut runs) = RUNS.lock() {
        runs.push(run.clone());
        let n = runs.len();
        if n > 50 {
            runs.drain(0..n - 50);
        }
    }
    notify(&run);
    crate::dlog::info("apprun", &format!("mở #{id} '{name}' ({target}) pid {pid}{} log {}", diag.map(|d| format!(" chẩn đoán={d}")).unwrap_or_default(), log_path.display()));
    for f in &pre {
        let _ = writeln!(file, "[DBox] lưu ý: {} ({})", f.message, f.detail);
    }

    // Luồng 1: chép đầu ra vào file log (giới hạn dung lượng) và tìm lỗi đã biết.
    // Lưu ý: tiến trình hệ thống của Wine (services.exe, explorer.exe...) do app đầu tiên
    // khởi động sẽ thừa hưởng đường ống này và giữ nó sau khi app thoát. Vì vậy không
    // chờ đường ống đóng để kết luận (xem `done`), và phải đọc tiếp đến khi đường ống
    // đóng thật: nếu ngừng đọc, đường ống đầy và các tiến trình đó bị treo khi ghi log.
    let found: Arc<Mutex<Vec<Finding>>> = Arc::new(Mutex::new(vec![]));
    let found_w = found.clone();
    let done = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let done_r = done.clone();
    let notify_w = notify.clone();
    let reader = std::thread::spawn(move || {
        let mut written: u64 = 0;
        let mut truncated = false;
        let mut seen: HashSet<(String, String)> = HashSet::new();
        for line in BufReader::new(stdout).lines() {
            let Ok(line) = line else { continue };
            if done_r.load(Ordering::Relaxed) {
                continue; // app đã thoát: chỉ rút dữ liệu cho tiến trình hệ thống, không ghi nữa
            }
            if written < max_bytes {
                written += line.len() as u64 + 1;
                let _ = writeln!(file, "{line}");
            } else if !truncated {
                truncated = true;
                let _ = writeln!(file, "[DBox] log dừng ghi ở {} MB (vẫn tìm lỗi tiếp).", max_bytes >> 20);
            }
            if let Some(f) = match_line(&line) {
                // Gộp lỗi trùng (cùng loại, cùng chi tiết sau khi bỏ địa chỉ/luồng).
                let key = (f.kind.clone(), f.message.clone());
                let mut g = found_w.lock().unwrap();
                if g.len() < MAX_FINDINGS && seen.insert(key) {
                    let _ = writeln!(file, "[DBox] phát hiện: {}", f.message);
                    g.push(f.clone());
                    drop(g);
                    update(id, &notify_w, |r| r.findings.push(f));
                }
            }
        }
        let _ = file.flush();
    });

    // Luồng 2: chờ app thoát; trong lúc chờ, theo dõi cửa sổ.
    let started = Instant::now();
    let log_path2 = log_path.clone();
    std::thread::spawn(move || {
        let mut had_window = false;
        let mut flagged_no_window = false;
        let status = loop {
            match child.try_wait() {
                Ok(Some(st)) => break Some(st),
                Ok(None) => {}
                Err(_) => break None,
            }
            if !had_window && has_window(pid, &exe_name) {
                had_window = true;
                if let Ok(mut f) = std::fs::OpenOptions::new().append(true).open(&log_path2) {
                    let _ = writeln!(f, "[DBox] có cửa sổ sau {:.1} giây", started.elapsed().as_secs_f32());
                }
                // Cửa sổ ra muộn: bỏ cảnh báo "chưa mở cửa sổ" nếu đã báo.
                let ws = started.elapsed().as_secs_f32();
                update(id, &notify, |r| {
                    r.state = State::Running;
                    r.window_secs = Some(ws);
                    r.findings.retain(|f| f.kind != "no_window");
                });
            }
            if !had_window && !flagged_no_window && started.elapsed() >= Duration::from_secs(no_window_secs()) {
                flagged_no_window = true;
                let sample = capture_sample(pid, &log_path2);
                update(id, &notify, |r| {
                    r.state = State::NoWindow;
                    r.findings.push(Finding {
                        kind: "no_window".into(),
                        message: format!("Sau {} giây app vẫn chưa mở cửa sổ (có thể đang treo, hoặc chạy ngầm).", no_window_secs()),
                        detail: sample.unwrap_or_else(|| "không chụp được ngăn xếp".into()),
                    });
                });
            }
            std::thread::sleep(Duration::from_millis(250));
        };
        // Đọc nốt phần log còn lại của app (tối đa 2 giây), rồi kết luận.
        let t = Instant::now();
        while !reader.is_finished() && t.elapsed() < Duration::from_secs(2) {
            std::thread::sleep(Duration::from_millis(50));
        }
        done.store(true, Ordering::Relaxed);
        let code = status.and_then(|s| s.code());
        // Chính tiến trình Wine bị macOS dừng bằng tín hiệu (vd SIGSEGV 11: mã thoát 139 trong
        // shell). Gặp ở Wine CrossOver khi chạy .exe nằm ngoài mọi ổ đĩa ảo.
        let signal = {
            use std::os::unix::process::ExitStatusExt;
            status.and_then(|s| s.signal())
        };
        let findings = found.lock().map(|g| g.clone()).unwrap_or_default();
        let closed = RUNS.lock().ok().and_then(|r| r.iter().find(|r| r.id == id).map(|r| r.closed_by_dbox)).unwrap_or(false);
        // SIGKILL (9) / SIGTERM (15) thường là do DBox hoặc người dùng tắt app: không coi là crash.
        let wine_crash = signal.filter(|s| !closed && !matches!(s, 9 | 15));
        let crashed = wine_crash.is_some() || findings.iter().any(|f| f.kind == "crash" || f.kind == "missing_api");
        let missing_dll = findings
            .iter()
            .any(|f| f.kind == "missing_dll" || f.kind == "missing_mono" || f.kind == "broken_prefix");
        let secs = started.elapsed().as_secs();
        update(id, &notify, |r| {
            r.exit_code = code;
            r.seconds = secs;
            r.state = if crashed {
                State::Crashed
            } else if missing_dll || (code.unwrap_or(0) != 0 && !had_window) {
                State::Failed
            } else {
                State::Exited
            };
            if let Some(sig) = wine_crash {
                let name = match sig { 4 => "SIGILL", 6 => "SIGABRT", 10 => "SIGBUS", 11 => "SIGSEGV", _ => "" };
                r.findings.push(Finding {
                    kind: "wine_crash".into(),
                    message: format!("Wine bị dừng đột ngột (tín hiệu {sig} {name}). Nếu file .exe nằm ngoài ổ C: ảo, hãy thả nó vào DBox để chép vào."),
                    detail: String::new(),
                });
            }
            if r.state == State::Failed && !missing_dll {
                r.findings.push(Finding {
                    kind: "exit_code".into(),
                    message: format!("App thoát với mã lỗi {} trước khi mở được cửa sổ.", code.unwrap_or(-1)),
                    detail: String::new(),
                });
            } else if r.state == State::Exited && had_window && !r.closed_by_dbox && code.unwrap_or(0) != 0 {
                // Tự thoát với mã lỗi sau khi đã chạy: thường là crash mà Wine không in dòng
                // "Unhandled ..." (vd ngăn xếp hỏng), hoặc app tự báo lỗi rồi thoát.
                r.findings.push(Finding {
                    kind: "exit_code".into(),
                    message: format!("App tự thoát với mã lỗi {}.", code.unwrap_or(-1)),
                    detail: String::new(),
                });
            }
        });
        if let Ok(mut f) = std::fs::OpenOptions::new().append(true).open(&log_path2) {
            let state = RUNS.lock().ok().and_then(|r| r.iter().find(|r| r.id == id).map(|r| r.state.clone()));
            let bad = matches!(state, Some(State::Crashed) | Some(State::Failed));
            let kinds: Vec<String> = RUNS.lock().ok().and_then(|r| r.iter().find(|r| r.id == id).map(|r| r.findings.iter().map(|f| f.kind.clone()).collect())).unwrap_or_default();
            let msg = format!("kết thúc #{id} sau {secs}s, mã {:?}, {:?}, lỗi {:?}", code, state, kinds);
            if bad { crate::dlog::warn("apprun", &msg) } else { crate::dlog::info("apprun", &msg) }
            let _ = writeln!(f, "[DBox] kết thúc sau {secs} giây, mã thoát {:?}, trạng thái {:?}", code, state);
        }
    });

    Ok(id)
}

/// Chụp ngăn xếp của tiến trình bằng `sample` (3 giây) vào file cạnh log. Trả đường dẫn.
fn capture_sample(pid: i32, log: &Path) -> Option<String> {
    let out = log.with_extension("sample.txt");
    let ok = Command::new("/usr/bin/sample")
        .args([&pid.to_string(), "3", "-file", out.to_str()?])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .ok()?
        .success();
    if ok { Some(out.display().to_string()) } else { None }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nhan_dien_loi_tu_log_that() {
        // Các dòng lấy nguyên văn từ log Wine 11.21 khi chạy tests/crash/*.exe.
        let f = match_line("wine: Call from 00006FFFFFC458FD to unimplemented function KERNEL32.dll.BaseDumpAppcompatCache, aborting").unwrap();
        assert_eq!(f.kind, "missing_api");
        assert!(f.message.contains("KERNEL32.dll.BaseDumpAppcompatCache"));

        let f = match_line(r#"025c:err:module:import_dll Library dbox_khong_co.dll (which is needed by L"Z:\\x\\missingdll.exe") not found"#).unwrap();
        assert_eq!(f.kind, "missing_dll");
        assert!(f.message.contains("dbox_khong_co.dll"));

        let f = match_line(r#"0010:err:module:import_dll Library MSVCP140.dll (which is needed by L"C:\\a.exe") not found"#).unwrap();
        assert!(f.message.contains("Visual C++"));

        let f = match_line("0748:err:seh:NtRaiseException Exception frame is not in stack limits => unable to dispatch exception.").unwrap();
        assert_eq!(f.kind, "crash");
        assert_eq!(window_exe_names("WineConsole.exe"), vec!["wineconsole.exe".to_string(), "conhost.exe".to_string()]);

        let f = match_line("wine: Unhandled page fault on write access to 0000000000000000 at address 00000001400016EA (thread 0234), starting debugger...").unwrap();
        assert_eq!(f.kind, "crash");

        // Các dòng lấy từ mã nguồn Wine 11.21 (dlls/mscoree/metahost.c, dlls/ntdll/loader.c).
        let f = match_line("0130:err:mscoree:CLRRuntimeInfo_GetRuntimeHost Wine Mono is not installed").unwrap();
        assert_eq!(f.kind, "missing_mono");
        let f = match_line("wine: could not load kernel32.dll, status c0000135").unwrap();
        assert_eq!(f.kind, "broken_prefix");
        let f = match_line(r#"0040:err:module:LdrInitializeThunk could not load L"C:\a\x.dll", status c000007b"#).unwrap();
        assert_eq!(f.kind, "load_fail");
        let f = match_line("0024:err:winediag:nodrv_CreateWindow Application tried to create a window, but no driver could be loaded.").unwrap();
        assert_eq!(f.kind, "wine_diag");
        assert!(f.message.starts_with("Wine cảnh báo: Application tried"), "{}", f.message);
        assert_eq!(diag_preset("crash"), Some("err+all,fixme-all,+seh,+loaddll,+module"));
        assert!(diag_preset("lung tung").is_none());

        assert!(match_line("0284:err:clipboard:macdrv_UpdateClipboard clipboard manager not found").is_none());
        assert!(match_line("0270:err:d3d:wined3d_check_gl_call >>>>>>> GL_INVALID_FRAMEBUFFER_OPERATION (0x506) from glClear").is_none());
    }

    #[test]
    #[ignore] // cần Wine và tests/crash/*.exe: cargo test -- --ignored --test-threads=1
    fn chay_that_qua_wine() {
        let root = std::fs::canonicalize(Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")).unwrap();
        let wine = root.join("runtime/wine-staging/Wine Staging.app/Contents/Resources/wine/bin/wine");
        let script = root.join("scripts/run-desktop.sh");
        std::env::set_var("DBOX_NO_WINDOW_SECS", "6");
        let notify: Notify = Arc::new(|_r: &Run| {});
        // Không có dock.rs ở đây nên coi như không bao giờ thấy cửa sổ.
        let no_win: HasWindow = Arc::new(|_, _| false);
        let crash = root.join("tests/crash");
        let cases: Vec<(&str, PathBuf, Vec<String>)> = vec![
            ("ok", crash.join("crashtest.exe"), vec!["ok".into()]),
            ("exit7", crash.join("crashtest.exe"), vec!["exit".into(), "7".into()]),
            ("segv", crash.join("crashtest.exe"), vec!["segv".into()]),
            ("segv32", crash.join("crashtest32.exe"), vec!["segv".into()]),
            ("unimpl", crash.join("crashtest.exe"), vec!["unimpl".into()]),
            ("missingdll", crash.join("missingdll.exe"), vec![]),
            ("nowindow", crash.join("crashtest.exe"), vec!["nowindow".into()]),
        ];
        let ids: Vec<(String, u64)> = cases
            .iter()
            .map(|(n, exe, args)| {
                let id = launch(notify.clone(), &script, &wine, &root, n, exe.to_str().unwrap(), args, &[], no_win.clone(), None).unwrap();
                (n.to_string(), id)
            })
            .collect();
        let get = |id: u64| RUNS.lock().unwrap().iter().find(|r| r.id == id).cloned().unwrap();
        // NoWindow chỉ là trạng thái cuối với ca "nowindow" (app chạy mãi); các ca khác có thể
        // qua NoWindow khi Wine khởi động chậm, nên phải chờ đến khi chúng thoát thật.
        let fin = |n: &str, s: &State| {
            if n == "nowindow" { *s == State::NoWindow } else { matches!(s, State::Exited | State::Crashed | State::Failed) }
        };
        let t0 = Instant::now();
        while t0.elapsed() < Duration::from_secs(60) && !ids.iter().all(|(n, id)| fin(n, &get(*id).state)) {
            std::thread::sleep(Duration::from_millis(300));
        }
        let mut report = String::new();
        for (n, id) in &ids {
            let r = get(*id);
            let kinds: Vec<_> = r.findings.iter().map(|f| f.kind.as_str()).collect();
            report += &format!("{n:<11} {:?} mã {:?} {}s {:?}\n", r.state, r.exit_code, r.seconds, kinds);
        }
        eprintln!("{report}");
        let st = |n: &str| get(ids.iter().find(|(k, _)| k == n).unwrap().1);
        assert_eq!(st("ok").state, State::Exited, "{report}");
        assert_eq!(st("ok").exit_code, Some(0));
        assert_eq!(st("exit7").state, State::Failed, "{report}");
        assert_eq!(st("exit7").exit_code, Some(7));
        assert_eq!(st("segv").state, State::Crashed, "{report}");
        assert!(st("segv").findings.iter().any(|f| f.kind == "crash"));
        assert_eq!(st("segv32").state, State::Crashed, "{report}");
        assert!(st("segv32").findings.iter().any(|f| f.kind == "arch32"));
        assert_eq!(st("unimpl").state, State::Crashed, "{report}");
        assert!(st("unimpl").findings.iter().any(|f| f.kind == "missing_api" && f.message.contains("BaseDumpAppcompatCache")));
        assert_eq!(st("missingdll").state, State::Failed, "{report}");
        assert!(st("missingdll").findings.iter().any(|f| f.kind == "missing_dll" && f.message.contains("dbox_khong_co.dll")));
        let nw = st("nowindow");
        assert_eq!(nw.state, State::NoWindow, "{report}");
        let sample = &nw.findings.iter().find(|f| f.kind == "no_window").unwrap().detail;
        assert!(Path::new(sample).exists(), "không có file sample: {sample}");
        // Log có đầu file bối cảnh và dòng kết thúc.
        let log = std::fs::read_to_string(&st("segv").log_path).unwrap();
        assert!(log.contains("# exe         : x64"), "{log}");
        assert!(log.contains("# WINEDEBUG   : err+all,fixme-all"), "{log}");
        assert!(log.contains("[DBox] phát hiện:"), "{log}");
        assert!(log.contains("[DBox] kết thúc"), "{log}");
        let _ = Command::new("kill").arg(nw.pid.to_string()).status();
    }

    #[test]
    fn doc_file_exe() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let x64 = inspect_exe(&root.join("tests/dx/dxtest.exe")).expect("dxtest.exe");
        assert_eq!(x64.arch, "x64");
        assert!(x64.graphics.contains(&"d3d9.dll".to_string()));
        assert!(x64.graphics.contains(&"d3d11.dll".to_string()));
        let x86 = inspect_exe(&root.join("tests/dx/dxtest32.exe")).expect("dxtest32.exe");
        assert_eq!(x86.arch, "x86");
        let f = exe_findings(&x86);
        assert!(f.iter().any(|f| f.kind == "arch32"));
        assert!(f.iter().any(|f| f.kind == "dx11"));
        assert!(inspect_exe(&root.join("README.md")).is_none());
    }
}
