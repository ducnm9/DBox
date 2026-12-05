// Compatibility test runner (command-line mode, no UI):
//
//   dbox --compat tests/compat/apps.tsv [--out ket-qua.jsonl]
//
// Each line of the .tsv file:  name <TAB> command or .exe path <TAB> arguments <TAB> seconds to run
// (paths are relative to the repo root; lines starting with # are ignored).
//
// Each app: launched through the same mechanism DBox uses (apprun: log, error detection, monitoring), waits until
// the app exits or has had a window for the given seconds, closes the app, writes one JSON result line, then moves on.
// Finally prints a summary table. The command's exit code is the number of failed apps.
use std::collections::HashSet;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::apprun::{self, HasWindow, Notify, State};

#[derive(Serialize)]
struct Result_ {
    name: String,
    target: String,
    /// pass | fail
    verdict: String,
    state: State,
    exit_code: Option<i32>,
    window_secs: Option<f32>,
    seconds: u64,
    arch: Option<String>,
    graphics: Vec<String>,
    findings: Vec<apprun::Finding>,
    log: String,
}

struct Row {
    name: String,
    target: String,
    args: Vec<String>,
    secs: u64,
}

/// An .exe outside the virtual C: drive: copy it to C:\dbox-tests\ (Wine CrossOver crashes when running an .exe that is
/// outside every virtual drive, and DBox removed the Z: drive that pointed at the whole Mac disk). Returns the path to run.
fn stage_into_prefix(prefix: &Path, target: &str) -> String {
    let p = Path::new(target);
    if !p.is_absolute() || p.starts_with(prefix.join("drive_c")) || !target.to_ascii_lowercase().ends_with(".exe") {
        return target.to_string();
    }
    let dir = prefix.join("drive_c/dbox-tests");
    let _ = std::fs::create_dir_all(&dir);
    let dest = dir.join(p.file_name().unwrap_or_default());
    let ok = Command::new("/bin/cp").arg("-c").arg(p).arg(&dest).status().map(|s| s.success()).unwrap_or(false)
        || std::fs::copy(p, &dest).is_ok();
    if ok { dest.display().to_string() } else { target.to_string() }
}

fn parse(text: &str, root: &Path) -> Vec<Row> {
    text.lines()
        .filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#'))
        .filter_map(|l| {
            let c: Vec<&str> = l.split('\t').collect();
            let name = c.first()?.trim().to_string();
            let mut target = c.get(1)?.trim().to_string();
            // Relative path to the .exe file: resolved from the repo root.
            if target.contains('/') && !target.starts_with('/') {
                target = root.join(&target).display().to_string();
            }
            let args = c.get(2).map(|a| a.split_whitespace().map(String::from).collect()).unwrap_or_default();
            let secs = c.get(3).and_then(|s| s.trim().parse().ok()).unwrap_or(8);
            Some(Row { name, target, args, secs })
        })
        .collect()
}

/// The .exe file name of a command (same way apprun matches windows).
fn exe_of(target: &str) -> String {
    let f = Path::new(target).file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    if f.to_ascii_lowercase().ends_with(".exe") { f } else { format!("{f}.exe") }
}

/// Close the app: ask it to close itself (WM_CLOSE), wait a moment, then kill whatever remains
/// (including helper processes that show windows, e.g. conhost.exe of wineconsole).
fn close(wine: &Path, prefix: &Path, exe: &str, pid: i32, before: &HashSet<i32>) {
    let names = apprun::window_exe_names(exe);
    let mut c = Command::new(wine);
    c.arg("taskkill").env("WINEPREFIX", prefix).env("WINEDEBUG", "-all");
    for n in &names {
        c.args(["/im", n]);
    }
    let _ = c.output();
    std::thread::sleep(Duration::from_secs(2));
    let mut left: Vec<i32> = crate::dock::wine_procs()
        .into_iter()
        .filter(|p| !before.contains(&p.pid) && names.contains(&p.exe.to_ascii_lowercase()))
        .map(|p| p.pid)
        .collect();
    left.push(pid);
    for p in left {
        let _ = Command::new("kill").args(["-9", &p.to_string()]).output();
    }
}

pub fn run(list: &Path, out: Option<&Path>, root: &Path, wine: &Path, prefix: &Path, run_desktop: &Path) -> i32 {
    let text = match std::fs::read_to_string(list) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("Không đọc được {}: {e}", list.display());
            return 1;
        }
    };
    let mut rows = parse(&text, root);
    for r in rows.iter_mut() {
        r.target = stage_into_prefix(prefix, &r.target);
    }
    let mut outf = out.and_then(|p| std::fs::File::create(p).ok());
    let notify: Notify = Arc::new(|_r| {});
    let mut results = vec![];
    eprintln!("Thử {} app (log: {})", rows.len(), apprun::logs_dir().display());

    for row in &rows {
        let exe = exe_of(&row.target);
        let before: HashSet<i32> = crate::dock::wine_procs().into_iter().map(|p| p.pid).collect();
        let before_w = before.clone();
        let names = apprun::window_exe_names(&exe);
        // Has a window: a visible window belongs to the app's pid, or to a NEW process with the same .exe name.
        let has_window: HasWindow = Arc::new(move |pid, _| {
            let procs = crate::dock::wine_procs();
            crate::dock::visible_windows().iter().any(|(wp, _, _)| {
                *wp == pid
                    || (!before_w.contains(wp)
                        && procs.iter().any(|p| p.pid == *wp && names.contains(&p.exe.to_ascii_lowercase())))
            })
        });
        eprint!("  {:<24} ", row.name);
        let id = match apprun::launch(notify.clone(), run_desktop, wine, root, &row.name, &row.target, &row.args, &[], has_window, None) {
            Ok(id) => id,
            Err(e) => {
                eprintln!("không mở được: {e}");
                continue;
            }
        };
        let t0 = Instant::now();
        let limit = Duration::from_secs(row.secs.max(5) + 40);
        let final_state = |s: &State| matches!(s, State::Exited | State::Crashed | State::Failed);
        let r = loop {
            let r = apprun::get(id).expect("lần chạy vừa tạo");
            let enough = r.window_secs.map(|w| t0.elapsed().as_secs_f32() >= w + row.secs as f32).unwrap_or(false);
            if final_state(&r.state) || enough || r.state == State::NoWindow || t0.elapsed() > limit {
                break r;
            }
            std::thread::sleep(Duration::from_millis(250));
        };
        let still_running = !final_state(&r.state);
        if still_running {
            apprun::mark_closing(id);
            close(wine, prefix, &exe, r.pid, &before);
            std::thread::sleep(Duration::from_millis(500));
        }
        let r = apprun::get(id).unwrap_or(r);
        // Pass: has a window and no serious error (crash / missing DLL / function), or exited with code 0.
        let serious = r.findings.iter().any(|f| !matches!(f.kind.as_str(), "arch32" | "dx11" | "wine_diag"));
        let ok = (r.window_secs.is_some() || (r.state == State::Exited && r.exit_code == Some(0))) && !serious
            && !matches!(r.state, State::Crashed | State::Failed);
        let res = Result_ {
            name: row.name.clone(),
            target: row.target.clone(),
            verdict: if ok { "đạt".into() } else { "lỗi".into() },
            state: if still_running && r.state == State::Running { State::Running } else { r.state.clone() },
            exit_code: r.exit_code,
            window_secs: r.window_secs,
            seconds: t0.elapsed().as_secs(),
            arch: r.exe_info.as_ref().map(|i| i.arch.clone()),
            graphics: r.exe_info.as_ref().map(|i| i.graphics.clone()).unwrap_or_default(),
            findings: r.findings.clone(),
            log: r.log_path.clone(),
        };
        let kinds: Vec<&str> = res.findings.iter().map(|f| f.kind.as_str()).collect();
        eprintln!(
            "{:<4} {:<10} cửa sổ {:<7} mã {:<5} {:?}",
            res.verdict,
            format!("{:?}", res.state),
            res.window_secs.map(|w| format!("{w:.1}s")).unwrap_or_else(|| "-".into()),
            res.exit_code.map(|c| c.to_string()).unwrap_or_else(|| "-".into()),
            kinds
        );
        if let Some(f) = outf.as_mut() {
            let _ = writeln!(f, "{}", serde_json::to_string(&res).unwrap_or_default());
        }
        results.push(res);
    }
    let bad = results.iter().filter(|r| r.verdict != "đạt").count();
    eprintln!("Kết quả: {} đạt, {} lỗi / {} app", results.len() - bad, bad, results.len());
    bad as i32
}

/// Read command-line arguments: Some((list file, result file)) if --compat is present.
pub fn args() -> Option<(PathBuf, Option<PathBuf>)> {
    let a: Vec<String> = std::env::args().collect();
    let i = a.iter().position(|x| x == "--compat")?;
    let list = PathBuf::from(a.get(i + 1)?);
    let out = a.iter().position(|x| x == "--out").and_then(|j| a.get(j + 1)).map(PathBuf::from);
    Some((list, out))
}
