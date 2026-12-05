// "Export error report": bundles everything needed for diagnosis into one zip file in ~/Downloads.
//
//   system.txt   machine, macOS, Wine, Rosetta, virtual C: drive, relevant registry keys
//   runs.json    recent app runs (state, exit code, detected errors)
//   windows.json currently open Windows windows
//   apps/        logs of the selected run (or the last 5 runs) + stack snapshot
//   dbox.log     DBox's own log
//
// Before compressing: replace the home directory with "~" and the user name with "<user>" in every file.
use std::path::{Path, PathBuf};
use std::process::Command;

fn sh(cmd: &str, args: &[&str]) -> String {
    Command::new(cmd)
        .args(args)
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default()
}

/// Gets one [key] section from Wine's .reg file (user.reg / system.reg), with its values.
pub fn reg_section(reg_text: &str, key: &str) -> Option<String> {
    // In Wine's .reg file, a \ in a key name is written as \\.
    let header = format!("[{}]", key.replace('\\', "\\\\"));
    let start = reg_text.lines().position(|l| l.starts_with(&header))?;
    let body: Vec<&str> = reg_text
        .lines()
        .skip(start)
        .take_while({
            let mut first = true;
            move |l| {
                let keep = first || !l.starts_with('[');
                first = false;
                keep
            }
        })
        .filter(|l| !l.trim().is_empty() && !l.starts_with("#time"))
        .collect();
    Some(body.join("\n"))
}

/// Replaces personal information in text.
pub fn redact(text: &str, home: &str, user: &str) -> String {
    let mut t = text.to_string();
    if !home.is_empty() && home != "/" {
        t = t.replace(home, "~");
    }
    if user.len() >= 3 {
        t = t.replace(user, "<user>");
    }
    redact_secrets(&t)
}

fn is_secret_name(w: &str) -> bool {
    let l = w.to_ascii_lowercase();
    ["token", "password", "passwd", "secret", "apikey", "api_key"].iter().any(|k| l.contains(k))
}

/// Masks the value of sensitive arguments: `token=abc`, `-garenaToken abc`, `--password abc`.
pub fn redact_secrets(text: &str) -> String {
    text.split('\n')
        .map(|line| {
            let mut hide_next = false;
            line.split(' ')
                .map(|w| {
                    if hide_next && !w.is_empty() {
                        hide_next = false;
                        return "<hidden>".to_string();
                    }
                    if let Some((k, _)) = w.split_once('=') {
                        if is_secret_name(k) {
                            return format!("{k}=<hidden>");
                        }
                    } else if w.starts_with('-') && is_secret_name(w) {
                        hide_next = true;
                    }
                    w.to_string()
                })
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn system_info(prefix: &Path, wine: Option<&Path>) -> String {
    let mut s = String::new();
    s += &format!("DBox {}\n", env!("CARGO_PKG_VERSION"));
    s += &format!("Thời gian : {}\n", crate::dlog::timestamp());
    s += &format!("macOS     : {} ({})\n", sh("sw_vers", &["-productVersion"]), sh("sw_vers", &["-buildVersion"]));
    s += &format!("Chip      : {}\n", sh("sysctl", &["-n", "machdep.cpu.brand_string"]));
    let mem: u64 = sh("sysctl", &["-n", "hw.memsize"]).parse().unwrap_or(0);
    s += &format!("RAM       : {} GB\n", mem >> 30);
    s += &format!("Rosetta 2 : {}\n", if sh("pgrep", &["-x", "oahd"]).is_empty() { "KHÔNG chạy" } else { "đang chạy" });
    match wine {
        Some(w) => s += &format!("Wine      : {} ({})\n", sh(w.to_str().unwrap_or("wine"), &["--version"]), w.display()),
        None => s += "Wine      : chưa cài\n",
    }
    s += &format!("Ổ C: ảo   : {} ({})\n", prefix.display(), if prefix.exists() { "có" } else { "chưa tạo" });
    s += &format!("wineserver: {}\n", if crate::orphan::server_running(prefix) { "đang chạy" } else { "không chạy" });
    s += "Ổ đĩa ảo  :\n";
    if let Ok(rd) = std::fs::read_dir(prefix.join("dosdevices")) {
        for e in rd.flatten() {
            let target = std::fs::read_link(e.path()).map(|p| p.display().to_string()).unwrap_or_default();
            s += &format!("  {} -> {}\n", e.file_name().to_string_lossy(), target);
        }
    }
    let user_reg = std::fs::read_to_string(prefix.join("user.reg")).unwrap_or_default();
    let sys_reg = std::fs::read_to_string(prefix.join("system.reg")).unwrap_or_default();
    s += "\nRegistry liên quan:\n";
    for (txt, key) in [
        (&user_reg, "Software\\Wine"),
        (&user_reg, "Software\\Wine\\DllOverrides"),
        (&user_reg, "Software\\Wine\\Explorer"),
        (&user_reg, "Software\\Wine\\WineDbg"),
        (&user_reg, "Software\\Wine\\Direct3D"),
        (&user_reg, "Software\\Wine\\Mac Driver"),
        (&sys_reg, "Software\\Microsoft\\Windows NT\\CurrentVersion\\AeDebug"),
    ] {
        match reg_section(txt, key) {
            Some(sec) => s += &format!("{sec}\n\n"),
            None => s += &format!("[{key}] (không có)\n\n"),
        }
    }
    s
}

/// Creates the report zip. `run_id`: only take the log of that run (None: the last 5 runs).
pub fn export(prefix: &Path, wine: Option<&Path>, run_id: Option<u64>) -> Result<PathBuf, String> {
    let home = std::env::var("HOME").unwrap_or_default();
    let user = std::env::var("USER").unwrap_or_default();
    let stamp = crate::dlog::timestamp().replace([' ', ':'], "-").replace('.', "-");
    let work = std::env::temp_dir().join(format!("dbox-bao-cao-{stamp}"));
    let apps = work.join("apps");
    std::fs::create_dir_all(&apps).map_err(|e| e.to_string())?;
    let write = |p: PathBuf, text: &str| std::fs::write(p, redact(text, &home, &user)).map_err(|e| e.to_string());

    write(work.join("system.txt"), &system_info(prefix, wine))?;
    let runs = crate::apprun::recent();
    write(work.join("runs.json"), &serde_json::to_string_pretty(&runs).unwrap_or_default())?;
    write(work.join("windows.json"), &serde_json::to_string_pretty(&crate::dock::tasks()).unwrap_or_default())?;

    let chosen: Vec<&crate::apprun::Run> = match run_id {
        Some(id) => runs.iter().filter(|r| r.id == id).collect(),
        None => runs.iter().take(5).collect(),
    };
    let mut logs: Vec<PathBuf> = vec![];
    for r in &chosen {
        let p = PathBuf::from(&r.log_path);
        logs.push(p.with_extension("sample.txt"));
        logs.push(p);
    }
    if chosen.is_empty() {
        // No app has run in this session: take the 5 newest log files in the directory.
        if let Ok(rd) = std::fs::read_dir(crate::apprun::logs_dir()) {
            let mut v: Vec<_> = rd.flatten().filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path()))).collect();
            v.sort_by(|a, b| b.0.cmp(&a.0));
            logs.extend(v.into_iter().take(5).map(|(_, p)| p));
        }
    }
    for p in logs.iter().filter(|p| p.exists()) {
        let text = String::from_utf8_lossy(&std::fs::read(p).unwrap_or_default()).to_string();
        let name = redact(&p.file_name().unwrap_or_default().to_string_lossy(), &home, &user);
        write(apps.join(name), &text)?;
    }
    for n in ["dbox.log", "dbox.1.log"] {
        let p = crate::dlog::dir().join(n);
        if let Ok(b) = std::fs::read(&p) {
            write(work.join(n), &String::from_utf8_lossy(&b))?;
        }
    }

    let out_dir = PathBuf::from(&home).join("Downloads");
    let _ = std::fs::create_dir_all(&out_dir);
    let out = out_dir.join(format!("DBox-bao-cao-{stamp}.zip"));
    let ok = Command::new("/usr/bin/zip")
        .args(["-qr", out.to_str().ok_or("đường dẫn lạ")?, "."])
        .current_dir(&work)
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    let _ = std::fs::remove_dir_all(&work);
    if !ok {
        return Err("Không nén được báo cáo (lệnh zip lỗi).".into());
    }
    crate::dlog::info("report", &format!("đã xuất báo cáo {}", out.display()));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xoa_thong_tin_ca_nhan() {
        let t = "log: /Users/an/Sites/x.exe C:\\users\\an\\Desktop user=an";
        // A very short name (< 3 chars) easily replaces other text by mistake: replace only the home directory.
        assert_eq!(redact(t, "/Users/an", "an"), "log: ~/Sites/x.exe C:\\users\\an\\Desktop user=an");
        let t = "/Users/nguyen/Sites/a.exe C:\\users\\nguyen\\Desktop";
        assert_eq!(redact(t, "/Users/nguyen", "nguyen"), "~/Sites/a.exe C:\\users\\<user>\\Desktop");
    }

    #[test]
    fn an_token_va_mat_khau() {
        let t = "fczf.exe -garenaToken abc123 -lang vi\nurl?token=xyz&a=1 password=hunter2 --password pw ok";
        let r = redact_secrets(t);
        assert_eq!(r, "fczf.exe -garenaToken <hidden> -lang vi\nurl?token=<hidden> password=<hidden> --password <hidden> ok");
    }

    #[test]
    #[ignore] // needs a real virtual C: drive: cargo test -- --ignored xuat_bao_cao_that
    fn xuat_bao_cao_that() {
        let root = std::fs::canonicalize(Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")).unwrap();
        let prefix = root.join("runtime/prefix");
        let wine = root.join("runtime/wine-staging/Wine Staging.app/Contents/Resources/wine/bin/wine");
        let out = export(&prefix, Some(&wine), None).expect("xuất được báo cáo");
        // -Z1: print only file names in the zip (not the "Archive: <path>" line, which has the user name).
        let list = String::from_utf8_lossy(&Command::new("unzip").arg("-Z1").arg(&out).output().unwrap().stdout).to_string();
        for f in ["system.txt", "runs.json", "windows.json", "apps/"] {
            assert!(list.contains(f), "thiếu {f}:\n{list}");
        }
        let all = String::from_utf8_lossy(&Command::new("unzip").arg("-p").arg(&out).output().unwrap().stdout).to_string();
        let user = std::env::var("USER").unwrap();
        assert!(!all.contains(&user), "báo cáo còn tên người dùng '{user}'");
        assert!(!list.contains(&user), "tên file trong báo cáo còn tên người dùng");
        assert!(all.contains("ShowCrashDialog"), "thiếu khoá registry WineDbg");
        eprintln!("{}\n{list}", out.display());
        let _ = std::fs::remove_file(out);
    }

    #[test]
    fn doc_khoa_registry_cua_wine() {
        let reg = "[Software\\\\Wine\\\\WineDbg] 1796347965\n#time=1dd8\n\"ShowCrashDialog\"=dword:00000000\n\n[Software\\\\Wine\\\\X] 1\n\"a\"=\"b\"\n";
        let s = reg_section(reg, "Software\\Wine\\WineDbg").unwrap();
        assert!(s.contains("ShowCrashDialog\"=dword:00000000"), "{s}");
        assert!(!s.contains("\"a\""), "{s}");
        assert!(reg_section(reg, "Software\\Khong\\Co").is_none());
    }
}
