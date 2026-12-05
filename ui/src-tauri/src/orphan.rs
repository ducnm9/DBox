// Detect "orphan" Wine processes: the wineserver of the virtual C: drive died (e.g. killed with `wineserver -k`
// or crashed) but the Windows programs are still running. They still have windows on screen but never
// respond again (every Windows call needs the wineserver).
//
// How to recognise them: the wineserver of a virtual C: drive uses the directory
//   /tmp/.wine-<uid>/server-<dev hex>-<inode hex>/   (wineserver keeps this directory open while running)
// Windows programs map the "tmpmap-*" files in that directory (checked with lsof, to be sure
// the process belongs to DBox's own virtual C: drive and does not touch CrossOver or another Wine).
// A process is an orphan when:
//   - no wineserver is running for this virtual C: drive, or
//   - it started BEFORE the current wineserver: a Wine process cannot reconnect to a new server,
//     so it belongs to a dead server (e.g. after `wineserver -k` and then opening another app).
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::Serialize;

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Orphan {
    pub pid: i32,
    pub exe: String,
    /// "server": its wineserver died. "leftover": a companion process (e.g. anti-cheat) still
    /// running after its game exited (see importer::LEFTOVER_RULES).
    pub reason: &'static str,
}

/// Exe file name of a Wine process, read from the program file it has mapped (lsof, type "txt").
/// Used when `ps` does not give the exe name: Garena starts fczf.exe with the command line "-garenaToken ...".
/// The result does not change during the process lifetime, so it is cached (cleaned together with USES_CACHE).
static EXE_CACHE: std::sync::Mutex<Option<std::collections::HashMap<i32, Option<String>>>> = std::sync::Mutex::new(None);

pub fn exe_name(pid: i32) -> Option<String> {
    if let Some(hit) = EXE_CACHE.lock().ok().and_then(|g| g.as_ref().and_then(|m| m.get(&pid).cloned())) {
        return hit;
    }
    let name = Command::new("/usr/sbin/lsof")
        .args(["-a", "-p", &pid.to_string(), "-d", "txt", "-Fn"])
        .output()
        .ok()
        .and_then(|o| exe_from_lsof(&String::from_utf8_lossy(&o.stdout)));
    if let Ok(mut g) = EXE_CACHE.lock() {
        g.get_or_insert_with(Default::default).insert(pid, name.clone());
    }
    name
}

/// First .exe file name in the output of `lsof -Fn` (lines "n<path>").
fn exe_from_lsof(out: &str) -> Option<String> {
    out.lines()
        .filter_map(|l| l.strip_prefix('n'))
        .find(|p| p.to_ascii_lowercase().ends_with(".exe"))
        .and_then(|p| p.rsplit('/').next())
        .map(|s| s.to_string())
}

/// Leftover companion processes: the name is in a rule's `companions`, no process
/// of `owners` is running, and it has run for more than `min_age` seconds (avoids mistakes while the game is starting).
/// `procs`: (pid, exe name); `age`: process age (seconds).
pub fn leftovers(
    procs: &[(i32, String)],
    rules: &[(&[&str], &[&str])],
    min_age: u64,
    age: impl Fn(i32) -> Option<u64>,
) -> Vec<Orphan> {
    let has = |names: &[&str], exe: &str| names.iter().any(|n| n.eq_ignore_ascii_case(exe));
    let mut out = vec![];
    for (owners, companions) in rules {
        if procs.iter().any(|(_, e)| has(owners, e)) {
            continue;
        }
        for (pid, exe) in procs.iter().filter(|(_, e)| has(companions, e)) {
            if age(*pid).map(|a| a > min_age).unwrap_or(false) {
                out.push(Orphan { pid: *pid, exe: exe.clone(), reason: "leftover" });
            }
        }
    }
    out
}

extern "C" {
    fn getuid() -> u32;
    fn kill(pid: i32, sig: i32) -> i32;
}

/// Wineserver directory of a virtual C: drive. None if the prefix directory cannot be read.
pub fn server_dir(prefix: &Path) -> Option<PathBuf> {
    let m = std::fs::metadata(prefix).ok()?;
    let uid = unsafe { getuid() };
    Some(PathBuf::from(format!("/tmp/.wine-{uid}/server-{:x}-{:x}", m.dev(), m.ino())))
}

/// Whether a LIVE wineserver is serving this virtual C: drive. Does not rely on the "socket" file: when
/// wineserver is hard-killed (kill -9, crash), that file remains even though the server is dead.
pub fn server_running(prefix: &Path) -> bool {
    server_dir(prefix)
        .and_then(|d| d.file_name().map(|n| n.to_string_lossy().to_string()))
        .map(|n| server_age(&n).is_some())
        .unwrap_or(false)
}

/// The result does not change during the process lifetime (server directory, age at first scan), so it is cached to
/// avoid running `lsof` / `ps` (hundreds of ms) every 10 seconds. Cleaned using the current pid list.
static USES_CACHE: std::sync::Mutex<Option<std::collections::HashMap<(i32, String), (bool, std::time::Instant)>>> = std::sync::Mutex::new(None);

fn uses_dir(pid: i32, dir_name: &str) -> bool {
    let key = (pid, dir_name.to_string());
    // "Yes" is kept forever; "no" is kept only 60 seconds (a newly started process may not have opened the server directory yet).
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

/// Clean EXE_CACHE using the list of live pids (a pid may be reused by another process).
pub fn forget_exe_names(live: &[i32]) {
    if let Ok(mut g) = EXE_CACHE.lock() {
        if let Some(m) = g.as_mut() {
            m.retain(|pid, _| live.contains(pid));
        }
    }
}

/// Processes that have a file open in the server directory (per lsof).
fn uses_dir_uncached(pid: i32, dir_name: &str) -> bool {
    Command::new("/usr/sbin/lsof")
        .args(["-p", &pid.to_string(), "-Fn"])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).contains(dir_name))
        .unwrap_or(false)
}

/// Process age (seconds), from `ps -o etime` in the form [[dd-]hh:]mm:ss.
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

/// Age of the wineserver serving this virtual C: drive (the youngest server that has its directory open).
fn server_age(dir_name: &str) -> Option<u64> {
    let o = Command::new("pgrep").args(["-f", "bin/wineserver"]).output().ok()?;
    String::from_utf8_lossy(&o.stdout)
        .split_whitespace()
        .filter_map(|p| p.parse::<i32>().ok())
        .filter(|p| uses_dir(*p, dir_name))
        .filter_map(age_secs)
        .min()
}

/// Orphan processes of the virtual C: drive `prefix`. `procs`: (pid, exe name) of Windows processes.
pub fn find(prefix: &Path, procs: &[(i32, String)]) -> Vec<Orphan> {
    forget_missing(procs);
    if procs.is_empty() {
        return vec![];
    }
    let Some(dir) = server_dir(prefix) else { return vec![] };
    let name = dir.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    // None: no live server => every process of this virtual C: drive is an orphan.
    let server = server_age(&name);
    procs
        .iter()
        .take(64)
        .filter(|(pid, _)| match server {
            // 2-second tolerance for etime rounding error.
            Some(sa) => age_secs(*pid).map(|a| a > sa + 2).unwrap_or(false),
            None => true,
        })
        .filter(|(pid, _)| uses_dir(*pid, &name))
        .map(|(pid, exe)| Orphan { pid: *pid, exe: exe.clone(), reason: "server" })
        .collect()
}

/// Leftover companion processes of the virtual C: drive `prefix` (only processes of this exact drive).
/// 30 seconds: FC Online's anti-cheat starts a few seconds after the launcher and the game.
pub fn find_leftovers(prefix: &Path, procs: &[(i32, String)], rules: &[(&[&str], &[&str])]) -> Vec<Orphan> {
    let Some(dir) = server_dir(prefix) else { return vec![] };
    let name = dir.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    leftovers(procs, rules, 30, age_secs).into_iter().filter(|o| uses_dir(o.pid, &name)).collect()
}

/// Orphans (lost their wineserver) and leftover companion processes, without duplicate pids.
pub fn find_all(prefix: &Path, procs: &[(i32, String)], rules: &[(&[&str], &[&str])]) -> Vec<Orphan> {
    let mut v = find(prefix, procs);
    for o in find_leftovers(prefix, procs, rules) {
        if !v.iter().any(|x| x.pid == o.pid) {
            v.push(o);
        }
    }
    v
}

/// Hard-kill the processes in `pids` if they are still orphans or leftovers (re-checked right
/// before killing). Returns the number of processes killed.
pub fn kill_all(prefix: &Path, procs: &[(i32, String)], rules: &[(&[&str], &[&str])], pids: &[i32]) -> usize {
    let now = find_all(prefix, procs, rules);
    let mut n = 0;
    for o in now.iter().filter(|o| pids.contains(&o.pid)) {
        // SIGKILL: an orphan process cannot handle a graceful close request.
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
    #[ignore] // prints the real orphan processes of the virtual C: drive (kills nothing): cargo test -- --ignored mo_coi_that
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
        // This test HARD-KILLS the wineserver of the virtual C: drive: every open Windows app (the user's, and
        // those of other tests running in parallel) dies with it. Only run when explicitly requested.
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
            // Wine system processes inherit the output: they must be detached from the test's output.
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let pid = child.id() as i32;
        std::thread::sleep(std::time::Duration::from_secs(6));
        // Hard-kill the current wineserver of the virtual C: drive => crashtest becomes an orphan.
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
        assert_eq!(kill_all(&prefix, &procs(), &[], &[pid]), 1);
        std::thread::sleep(std::time::Duration::from_millis(500));
        assert!(matches!(child.try_wait(), Ok(Some(_))), "crashtest vẫn chạy sau kill_all");
        // Do not touch other orphan processes (not in the list requested to be killed).
        for p in others_before {
            assert!(age_secs(p).is_some(), "tiến trình {p} không được yêu cầu tắt nhưng đã mất");
        }
    }

    #[test]
    fn tien_trinh_di_kem_con_sot() {
        const RULES: &[(&[&str], &[&str])] = &[(&["fczf.exe", "fclauncher.exe"], &["xcoronahost.xem", "xxd-0.xem"])];
        let p = |v: &[(i32, &str)]| v.iter().map(|(a, b)| (*a, b.to_string())).collect::<Vec<_>>();
        let old = |_: i32| Some(600);
        // Game still running: the anti-cheat is its own, leave it alone.
        let running = p(&[(1, "fczf.exe"), (2, "xcoronahost.xem"), (3, "xxd-0.xem")]);
        assert!(leftovers(&running, RULES, 30, old).is_empty());
        // Only the launcher remains (while the game is starting): still its own.
        assert!(leftovers(&p(&[(4, "FCLauncher.exe"), (2, "xcoronahost.xem")]), RULES, 30, old).is_empty());
        // Game and launcher have exited: both anti-cheat processes are leftovers.
        let dead = p(&[(2, "xcoronahost.xem"), (3, "xxd-0.xem"), (5, "notepad.exe")]);
        let got = leftovers(&dead, RULES, 30, old);
        assert_eq!(got.iter().map(|o| o.pid).collect::<Vec<_>>(), vec![2, 3]);
        assert!(got.iter().all(|o| o.reason == "leftover"));
        // Just started (under 30 seconds): not yet counted as leftover.
        assert!(leftovers(&dead, RULES, 30, |_| Some(5)).is_empty());
    }

    #[test]
    fn ten_exe_tu_lsof() {
        let out = "p99504\nn/Users/u/runtime/wine-cx/lib/wine/x86_64-unix/wine\nn/private/tmp/.wine-501/server-1/tmpmap-aa\nn/Users/u/prefix/drive_c/Garena/Games/32837/mojitodata/fczf.exe\n";
        assert_eq!(exe_from_lsof(out), Some("fczf.exe".into()));
        assert_eq!(exe_from_lsof("p1\nn/usr/lib/dyld\n"), None);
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
