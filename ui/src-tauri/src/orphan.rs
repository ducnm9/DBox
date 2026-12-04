// Phát hiện tiến trình Wine "mồ côi": wineserver của ổ C: ảo đã chết (vd bị `wineserver -k`
// hoặc crash) nhưng chương trình Windows vẫn còn. Chúng còn cửa sổ trên màn hình nhưng không
// bao giờ phản hồi nữa (mọi lời gọi Windows đều cần wineserver).
//
// Cách nhận ra: wineserver của một ổ C: ảo dùng thư mục
//   /tmp/.wine-<uid>/server-<dev hex>-<inode hex>/   (wineserver mở thư mục này khi đang chạy)
// Chương trình Windows ánh xạ các file "tmpmap-*" trong thư mục đó (kiểm tra bằng lsof, để chắc
// chắn tiến trình thuộc ĐÚNG ổ C: ảo của DBox, không đụng tới CrossOver hay bản Wine khác).
// Tiến trình đó là mồ côi khi:
//   - không có wineserver nào đang chạy cho ổ C: ảo này, hoặc
//   - nó khởi động TRƯỚC wineserver hiện tại: tiến trình Wine không nối lại được với server mới,
//     nên nó thuộc về một server đã chết (vd sau `wineserver -k` rồi mở app khác).
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::Serialize;

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Orphan {
    pub pid: i32,
    pub exe: String,
}

extern "C" {
    fn getuid() -> u32;
    fn kill(pid: i32, sig: i32) -> i32;
}

/// Thư mục wineserver của một ổ C: ảo. None nếu không đọc được thư mục prefix.
pub fn server_dir(prefix: &Path) -> Option<PathBuf> {
    let m = std::fs::metadata(prefix).ok()?;
    let uid = unsafe { getuid() };
    Some(PathBuf::from(format!("/tmp/.wine-{uid}/server-{:x}-{:x}", m.dev(), m.ino())))
}

/// Có wineserver CÒN SỐNG đang phục vụ ổ C: ảo này không. Không dựa vào file "socket": khi
/// wineserver bị tắt cứng (kill -9, crash), file đó còn lại dù server đã chết.
pub fn server_running(prefix: &Path) -> bool {
    server_dir(prefix)
        .and_then(|d| d.file_name().map(|n| n.to_string_lossy().to_string()))
        .map(|n| server_age(&n).is_some())
        .unwrap_or(false)
}

/// Kết quả không đổi suốt đời tiến trình (thư mục server, tuổi khi quét lần đầu), nhớ lại để
/// không chạy lại `lsof` / `ps` (hàng trăm ms) mỗi 10 giây. Dọn theo danh sách pid hiện có.
static USES_CACHE: std::sync::Mutex<Option<std::collections::HashMap<(i32, String), (bool, std::time::Instant)>>> = std::sync::Mutex::new(None);

fn uses_dir(pid: i32, dir_name: &str) -> bool {
    let key = (pid, dir_name.to_string());
    // "Có" giữ mãi; "không" chỉ giữ 60 giây (tiến trình mới khởi động có thể chưa mở thư mục server).
    let hit = USES_CACHE.lock().ok().and_then(|g| g.as_ref().and_then(|m| m.get(&key).copied()));
    if let Some((b, at)) = hit {
        if b || at.elapsed().as_secs() < 60 {
            return b;
        }
    }
    let b = uses_dir_uncached(pid, dir_name);
    if let Ok(mut g) = USES_CACHE.lock() {
        g.get_or_insert_with(Default::default).insert(key, (b, std::time::Instant::now()));
    }
    b
}

fn forget_missing(live: &[(i32, String)]) {
    if let Ok(mut g) = USES_CACHE.lock() {
        if let Some(m) = g.as_mut() {
            m.retain(|(pid, _), _| live.iter().any(|(p, _)| p == pid));
        }
    }
}

/// Tiến trình đang mở file trong thư mục server (theo lsof).
fn uses_dir_uncached(pid: i32, dir_name: &str) -> bool {
    Command::new("/usr/sbin/lsof")
        .args(["-p", &pid.to_string(), "-Fn"])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).contains(dir_name))
        .unwrap_or(false)
}

/// Tuổi của tiến trình (giây), từ `ps -o etime` dạng [[dd-]hh:]mm:ss.
pub fn age_secs(pid: i32) -> Option<u64> {
    let o = Command::new("ps").args(["-o", "etime=", "-p", &pid.to_string()]).output().ok()?;
    parse_etime(String::from_utf8_lossy(&o.stdout).trim())
}

pub fn parse_etime(s: &str) -> Option<u64> {
    if s.is_empty() {
        return None;
    }
    let (days, rest) = match s.split_once('-') {
        Some((d, r)) => (d.parse::<u64>().ok()?, r),
        None => (0, s),
    };
    let parts: Vec<u64> = rest.split(':').map(|x| x.parse().ok()).collect::<Option<_>>()?;
    let secs = match parts.as_slice() {
        [m, s] => m * 60 + s,
        [h, m, s] => h * 3600 + m * 60 + s,
        _ => return None,
    };
    Some(days * 86400 + secs)
}

/// Tuổi của wineserver đang phục vụ ổ C: ảo này (server trẻ nhất đang mở thư mục của nó).
fn server_age(dir_name: &str) -> Option<u64> {
    let o = Command::new("pgrep").args(["-f", "bin/wineserver"]).output().ok()?;
    String::from_utf8_lossy(&o.stdout)
        .split_whitespace()
        .filter_map(|p| p.parse::<i32>().ok())
        .filter(|p| uses_dir(*p, dir_name))
        .filter_map(age_secs)
        .min()
}

/// Các tiến trình mồ côi của ổ C: ảo `prefix`. `procs`: (pid, tên exe) của tiến trình Windows.
pub fn find(prefix: &Path, procs: &[(i32, String)]) -> Vec<Orphan> {
    forget_missing(procs);
    if procs.is_empty() {
        return vec![];
    }
    let Some(dir) = server_dir(prefix) else { return vec![] };
    let name = dir.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    // None: không có server nào còn sống => mọi tiến trình của ổ C: ảo này đều mồ côi.
    let server = server_age(&name);
    procs
        .iter()
        .take(64)
        .filter(|(pid, _)| match server {
            // Lệch 2 giây cho sai số làm tròn của etime.
            Some(sa) => age_secs(*pid).map(|a| a > sa + 2).unwrap_or(false),
            None => true,
        })
        .filter(|(pid, _)| uses_dir(*pid, &name))
        .map(|(pid, exe)| Orphan { pid: *pid, exe: exe.clone() })
        .collect()
}

/// Tắt hẳn các tiến trình mồ côi (kiểm tra lại ngay trước khi tắt). Trả số tiến trình đã tắt.
pub fn kill_all(prefix: &Path, procs: &[(i32, String)], pids: &[i32]) -> usize {
    let now = find(prefix, procs);
    let mut n = 0;
    for o in now.iter().filter(|o| pids.contains(&o.pid)) {
        // SIGKILL: tiến trình mồ côi không xử lý được yêu cầu đóng nhẹ nhàng.
        if unsafe { kill(o.pid, 9) } == 0 {
            n += 1;
        }
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore] // in ra tiến trình mồ côi thật của ổ C: ảo (không tắt gì): cargo test -- --ignored mo_coi_that
    fn mo_coi_that() {
        let root = std::fs::canonicalize(Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")).unwrap();
        let prefix = root.join("runtime/prefix");
        let procs: Vec<(i32, String)> =
            crate::dock::wine_procs().into_iter().filter(|p| !p.exe.is_empty()).map(|p| (p.pid, p.exe)).collect();
        eprintln!("server đang chạy: {}", server_running(&prefix));
        eprintln!("tiến trình Windows: {procs:?}");
        eprintln!("mồ côi: {:?}", find(&prefix, &procs));
    }

    #[test]
    #[ignore] // DBOX_TEST_KILL_SERVER=1 cargo test -- --ignored tat_mo_coi_that
    fn tat_mo_coi_that() {
        // Test này TẮT CỨNG wineserver của ổ C: ảo: mọi app Windows đang mở (của người dùng, và
        // của các test khác chạy song song) sẽ chết theo. Chỉ chạy khi được yêu cầu rõ ràng.
        if std::env::var("DBOX_TEST_KILL_SERVER").as_deref() != Ok("1") {
            eprintln!("bỏ qua tat_mo_coi_that: cần DBOX_TEST_KILL_SERVER=1 (sẽ tắt mọi app Windows đang mở)");
            return;
        }
        let root = std::fs::canonicalize(Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")).unwrap();
        let prefix = root.join("runtime/prefix");
        let wine = root.join("runtime/wine-staging/Wine Staging.app/Contents/Resources/wine/bin/wine");
        let procs = || -> Vec<(i32, String)> {
            crate::dock::wine_procs().into_iter().filter(|p| !p.exe.is_empty()).map(|p| (p.pid, p.exe)).collect()
        };
        let others_before: Vec<i32> = find(&prefix, &procs()).iter().map(|o| o.pid).collect();
        let mut child = Command::new(&wine)
            .arg(root.join("tests/crash/crashtest.exe"))
            .arg("nowindow")
            .env("WINEPREFIX", &prefix)
            .env("WINEDEBUG", "-all")
            // Tiến trình hệ thống của Wine thừa hưởng đầu ra: phải tách khỏi đầu ra của test.
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let pid = child.id() as i32;
        std::thread::sleep(std::time::Duration::from_secs(6));
        // Tắt cứng wineserver hiện tại của ổ C: ảo => crashtest thành mồ côi.
        let dir = server_dir(&prefix).unwrap();
        let name = dir.file_name().unwrap().to_string_lossy().to_string();
        let o = Command::new("pgrep").args(["-f", "bin/wineserver"]).output().unwrap();
        for s in String::from_utf8_lossy(&o.stdout).split_whitespace().filter_map(|p| p.parse::<i32>().ok()) {
            if uses_dir(s, &name) {
                unsafe { kill(s, 9) };
            }
        }
        std::thread::sleep(std::time::Duration::from_secs(2));
        let found = find(&prefix, &procs());
        assert!(found.iter().any(|o| o.pid == pid), "không nhận ra crashtest {pid} là mồ côi: {found:?}");
        assert_eq!(kill_all(&prefix, &procs(), &[pid]), 1);
        std::thread::sleep(std::time::Duration::from_millis(500));
        assert!(matches!(child.try_wait(), Ok(Some(_))), "crashtest vẫn chạy sau kill_all");
        // Không đụng tới tiến trình mồ côi khác (không nằm trong danh sách được yêu cầu tắt).
        for p in others_before {
            assert!(age_secs(p).is_some(), "tiến trình {p} không được yêu cầu tắt nhưng đã mất");
        }
    }

    #[test]
    fn doc_thoi_gian_chay() {
        assert_eq!(parse_etime("43:32"), Some(43 * 60 + 32));
        assert_eq!(parse_etime("02:04:56"), Some(2 * 3600 + 4 * 60 + 56));
        assert_eq!(parse_etime("3-01:00:05"), Some(3 * 86400 + 3605));
        assert_eq!(parse_etime(""), None);
    }

    #[test]
    fn duong_dan_thu_muc_server() {
        let d = server_dir(Path::new("/tmp")).unwrap();
        let s = d.to_string_lossy();
        assert!(s.starts_with("/tmp/.wine-"), "{s}");
        assert!(s.contains("/server-"), "{s}");
    }
}
