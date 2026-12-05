// Desktop shortcut management: rename, delete, clean up broken shortcuts. Only touches .lnk files (and .exe
// dropped directly on the Desktop) inside the virtual C: drive's Desktop / Start Menu.
// Deleting a shortcut does NOT uninstall the app.

use std::path::{Path, PathBuf};

use crate::importer::{desktop_dirs, lnk_is_broken, start_menu_dirs, walk_lnk};

fn ext_of(p: &Path) -> String {
    p.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default()
}

/// Checks that `path` is a regular file (not a symlink) inside the Desktop or Start Menu of
/// `prefix`, and (after canonicalize) still inside drive_c. Returns the canonicalized path.
fn checked(prefix: &Path, path: &str) -> Result<PathBuf, String> {
    let bad = || "Đường dẫn không nằm trong Desktop hoặc Start Menu của ổ C: ảo.".to_string();
    let raw = Path::new(path);
    let meta = std::fs::symlink_metadata(raw).map_err(|_| "Không tìm thấy shortcut.".to_string())?;
    if !meta.is_file() {
        return Err("Chỉ xử lý được file shortcut (.lnk) hoặc .exe trên Desktop.".into());
    }
    let p = std::fs::canonicalize(raw).map_err(|e| e.to_string())?;
    let c = std::fs::canonicalize(prefix.join("drive_c")).map_err(|e| e.to_string())?;
    if !p.starts_with(&c) {
        return Err(bad());
    }
    let canon = |d: PathBuf| std::fs::canonicalize(d).ok();
    let in_desktop = desktop_dirs(prefix).into_iter().filter_map(canon).any(|d| p.starts_with(&d));
    let in_start = start_menu_dirs(prefix).into_iter().filter_map(canon).any(|d| p.starts_with(&d));
    match ext_of(&p).as_str() {
        "lnk" if in_desktop || in_start => Ok(p),
        "exe" if in_desktop => Ok(p),
        _ => Err(bad()),
    }
}

fn valid_name(name: &str) -> Result<String, String> {
    let n = name.trim().trim_end_matches('.').trim();
    if n.is_empty() {
        return Err("Tên không được để trống.".into());
    }
    if n.chars().count() > 100 || n.starts_with('.') || n.chars().any(|c| c.is_control() || "\\/:*?\"<>|".contains(c)) {
        return Err("Tên không hợp lệ (không dùng \\ / : * ? \" < > |).".into());
    }
    Ok(n.to_string())
}

pub fn rename(prefix: &Path, path: &str, new_name: &str) -> Result<String, String> {
    let p = checked(prefix, path)?;
    let n = valid_name(new_name)?;
    let dest = p.with_file_name(format!("{n}.{}", ext_of(&p)));
    if dest.exists() && dest != p {
        // Allow changing only the case of its own name; otherwise do not overwrite.
        let same = std::fs::canonicalize(&dest).map(|d| d == p).unwrap_or(false);
        if !same {
            return Err(format!("Đã có mục tên \"{n}\"."));
        }
    }
    std::fs::rename(&p, &dest).map_err(|e| e.to_string())?;
    Ok(dest.display().to_string())
}

pub fn delete(prefix: &Path, path: &str) -> Result<(), String> {
    let p = checked(prefix, path)?;
    std::fs::remove_file(p).map_err(|e| e.to_string())
}

/// Broken shortcuts (.lnk) on the Desktop and Start Menu.
pub fn broken_list(prefix: &Path) -> Vec<PathBuf> {
    let mut files = vec![];
    for d in desktop_dirs(prefix).into_iter().chain(start_menu_dirs(prefix)) {
        walk_lnk(&d, 3, &mut files);
    }
    files.retain(|p| lnk_is_broken(prefix, p));
    files.sort();
    files.dedup();
    files
}

/// Deletes every broken shortcut. Returns the number of files deleted.
pub fn clean_broken(prefix: &Path) -> usize {
    broken_list(prefix).iter().filter(|p| delete(prefix, &p.display().to_string()).is_ok()).count()
}

#[tauri::command]
pub fn rename_shortcut(path: String, new_name: String) -> Result<String, String> {
    let r = rename(&crate::prefix_dir(), &path, &new_name);
    crate::dlog::info("shortcut", &format!("đổi tên {path} -> {new_name}: {:?}", r.as_ref().map(|_| ())));
    r
}

#[tauri::command]
pub fn delete_shortcut(path: String) -> Result<(), String> {
    let r = delete(&crate::prefix_dir(), &path);
    crate::dlog::info("shortcut", &format!("xoá {path}: {:?}", r));
    r
}

/// Number of broken shortcuts (to ask for confirmation before cleaning up).
#[tauri::command]
pub fn count_broken_shortcuts() -> usize {
    broken_list(&crate::prefix_dir()).len()
}

#[tauri::command]
pub fn clean_broken_shortcuts() -> usize {
    let n = clean_broken(&crate::prefix_dir());
    crate::dlog::info("shortcut", &format!("dọn {n} shortcut hỏng"));
    n
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake_prefix(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("dbox-sc-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        let user = std::env::var("USER").unwrap_or_else(|_| "user".into());
        std::fs::create_dir_all(p.join("drive_c/users").join(user).join("Desktop")).unwrap();
        std::fs::create_dir_all(p.join("drive_c/users/Public/Desktop")).unwrap();
        p
    }

    /// Minimal .lnk: header + LinkInfo containing LocalBasePath (enough for lnk.rs).
    fn build_lnk(target: &str) -> Vec<u8> {
        let mut d = vec![0u8; 0x4C];
        d[0] = 0x4C;
        d[0x14..0x18].copy_from_slice(&2u32.to_le_bytes());
        let mut li = vec![0u8; 0x1C];
        let size = (0x1C + target.len() + 1) as u32;
        li[0..4].copy_from_slice(&size.to_le_bytes());
        li[4..8].copy_from_slice(&0x1Cu32.to_le_bytes());
        li[8..12].copy_from_slice(&1u32.to_le_bytes());
        li[16..20].copy_from_slice(&0x1Cu32.to_le_bytes());
        li.extend_from_slice(target.as_bytes());
        li.push(0);
        d.extend(li);
        d
    }

    fn desk(p: &Path) -> PathBuf {
        desktop_dirs(p)[0].clone()
    }

    #[test]
    fn doi_ten_va_xoa_trong_desktop() {
        let pre = fake_prefix("a");
        let f = desk(&pre).join("App.lnk");
        std::fs::write(&f, b"x").unwrap();
        std::fs::write(desk(&pre).join("Có.lnk"), b"x").unwrap();
        let s = f.display().to_string();
        assert!(rename(&pre, &s, "../x").is_err());
        assert!(rename(&pre, &s, "a/b").is_err());
        assert!(rename(&pre, &s, "  ").is_err());
        assert!(rename(&pre, &s, "Có").is_err(), "không ghi đè");
        let n = rename(&pre, &s, "Tên mới").unwrap();
        assert!(n.ends_with("Tên mới.lnk") && Path::new(&n).exists() && !f.exists());
        delete(&pre, &n).unwrap();
        assert!(!Path::new(&n).exists());
        let _ = std::fs::remove_dir_all(&pre);
    }

    #[test]
    fn chan_duong_dan_ngoai_drive_c() {
        let pre = fake_prefix("b");
        let out = std::env::temp_dir().join(format!("dbox-sc-out-{}.lnk", std::process::id()));
        std::fs::write(&out, b"x").unwrap();
        assert!(delete(&pre, &out.display().to_string()).is_err());
        assert!(rename(&pre, &out.display().to_string(), "y").is_err());
        assert!(out.exists());
        // Files other than .lnk/.exe, or outside Desktop/Start Menu, are also blocked even inside drive_c.
        std::fs::write(desk(&pre).join("a.txt"), b"x").unwrap();
        assert!(delete(&pre, &desk(&pre).join("a.txt").display().to_string()).is_err());
        std::fs::write(pre.join("drive_c/x.lnk"), b"x").unwrap();
        assert!(delete(&pre, &pre.join("drive_c/x.lnk").display().to_string()).is_err());
        // A folder on the Desktop is not deleted.
        std::fs::create_dir_all(desk(&pre).join("Game")).unwrap();
        assert!(delete(&pre, &desk(&pre).join("Game").display().to_string()).is_err());
        // A path that uses ".." to escape.
        let sneaky = format!("{}/../../../../../../dbox-sc-out-{}.lnk", desk(&pre).display(), std::process::id());
        let _ = delete(&pre, &sneaky);
        assert!(out.exists());
        let _ = std::fs::remove_file(&out);
        let _ = std::fs::remove_dir_all(&pre);
    }

    #[test]
    fn symlink_tro_ra_ngoai_bi_chan() {
        let pre = fake_prefix("c");
        let out = std::env::temp_dir().join(format!("dbox-sc-sym-{}.lnk", std::process::id()));
        std::fs::write(&out, b"x").unwrap();
        let link = desk(&pre).join("Evil.lnk");
        std::os::unix::fs::symlink(&out, &link).unwrap();
        assert!(delete(&pre, &link.display().to_string()).is_err());
        assert!(out.exists());
        let _ = std::fs::remove_file(&out);
        let _ = std::fs::remove_dir_all(&pre);
    }

    #[test]
    fn don_shortcut_hong() {
        let pre = fake_prefix("d");
        // Minimal .lnk pointing to C:\gone\x.exe (does not exist): use the real parser via a sample file.
        let lnk = build_lnk("C:\\gone\\x.exe");
        let alive_dir = pre.join("drive_c/live");
        std::fs::create_dir_all(&alive_dir).unwrap();
        std::fs::write(alive_dir.join("y.exe"), b"x").unwrap();
        std::fs::write(desk(&pre).join("Dead.lnk"), &lnk).unwrap();
        std::fs::write(desk(&pre).join("Alive.lnk"), build_lnk("C:\\live\\y.exe")).unwrap();
        std::fs::write(desk(&pre).join("Junk.lnk"), b"not a lnk").unwrap();
        assert_eq!(broken_list(&pre).len(), 1);
        assert_eq!(clean_broken(&pre), 1);
        assert!(!desk(&pre).join("Dead.lnk").exists());
        assert!(desk(&pre).join("Alive.lnk").exists() && desk(&pre).join("Junk.lnk").exists());
        let _ = std::fs::remove_dir_all(&pre);
    }
}
