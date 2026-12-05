// Reads a Windows shortcut (.lnk, MS-SHLLINK format) to get the real .exe and its arguments.
// Launching the .exe directly (instead of `start x.lnk`) lets DBox track the right process and add
// compatibility arguments (e.g. disable GPU for CEF apps).
//
// Reads only what is needed: LinkInfo.LocalBasePath (target path) and StringData (working directory,
// command-line arguments). Reference: [MS-SHLLINK] Shell Link (.LNK) Binary File Format.

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Link {
    /// Windows path of the target file, e.g. "C:\Program Files (x86)\Garena\Garena\Garena.exe".
    pub target: String,
    pub args: String,
    pub workdir: String,
}

const HAS_ID_LIST: u32 = 0x1;
const HAS_LINK_INFO: u32 = 0x2;
const HAS_NAME: u32 = 0x4;
const HAS_RELATIVE_PATH: u32 = 0x8;
const HAS_WORKING_DIR: u32 = 0x10;
const HAS_ARGUMENTS: u32 = 0x20;
const IS_UNICODE: u32 = 0x80;

fn u16at(d: &[u8], o: usize) -> Option<u16> {
    d.get(o..o + 2).map(|b| u16::from_le_bytes([b[0], b[1]]))
}
fn u32at(d: &[u8], o: usize) -> Option<u32> {
    d.get(o..o + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}
fn cstr(d: &[u8], o: usize) -> Option<String> {
    let s = d.get(o..)?;
    let end = s.iter().position(|&b| b == 0)?;
    // ANSI path: try UTF-8, otherwise read as Latin-1.
    Some(String::from_utf8(s[..end].to_vec()).unwrap_or_else(|_| s[..end].iter().map(|&b| b as char).collect()))
}
fn wstr(d: &[u8], o: usize) -> Option<String> {
    let mut v = vec![];
    let mut i = o;
    loop {
        let c = u16at(d, i)?;
        if c == 0 {
            break;
        }
        v.push(c);
        i += 2;
    }
    Some(String::from_utf16_lossy(&v))
}

pub fn parse(d: &[u8]) -> Option<Link> {
    if u32at(d, 0)? != 0x4C {
        return None;
    }
    let flags = u32at(d, 0x14)?;
    let mut o = 0x4C;
    if flags & HAS_ID_LIST != 0 {
        o += 2 + u16at(d, o)? as usize;
    }
    let mut link = Link::default();
    if flags & HAS_LINK_INFO != 0 {
        let size = u32at(d, o)? as usize;
        let header = u32at(d, o + 4)? as usize;
        let local = u32at(d, o + 16)? as usize;
        // Header >= 0x24: has a Unicode copy of LocalBasePath.
        let ulocal = if header >= 0x24 { u32at(d, o + 28).unwrap_or(0) as usize } else { 0 };
        link.target = if ulocal != 0 { wstr(d, o + ulocal)? } else if local != 0 { cstr(d, o + local)? } else { String::new() };
        o += size;
    }
    let unicode = flags & IS_UNICODE != 0;
    // StringData: each string = character count (u16) + characters (UTF-16 if IS_UNICODE).
    let read = |o: &mut usize| -> Option<String> {
        let n = u16at(d, *o)? as usize;
        *o += 2;
        let s = if unicode {
            let v: Vec<u16> = (0..n).filter_map(|i| u16at(d, *o + i * 2)).collect();
            *o += n * 2;
            String::from_utf16_lossy(&v)
        } else {
            let s: String = d.get(*o..*o + n)?.iter().map(|&b| b as char).collect();
            *o += n;
            s
        };
        // Wine counts the string terminator in the length (e.g. an empty argument reads as "\0"): trim it.
        Some(s.trim_end_matches('\0').to_string())
    };
    if flags & HAS_NAME != 0 {
        read(&mut o)?;
    }
    if flags & HAS_RELATIVE_PATH != 0 {
        read(&mut o)?;
    }
    if flags & HAS_WORKING_DIR != 0 {
        link.workdir = read(&mut o)?;
    }
    if flags & HAS_ARGUMENTS != 0 {
        link.args = read(&mut o)?;
    }
    if link.target.is_empty() { None } else { Some(link) }
}

pub fn read(path: &std::path::Path) -> Option<Link> {
    parse(&std::fs::read(path).ok()?)
}

/// Splits a Windows-style argument string (spaces, keeping quoted parts).
pub fn split_args(s: &str) -> Vec<String> {
    let mut v = vec![];
    let mut cur = String::new();
    let mut quoted = false;
    for c in s.chars() {
        match c {
            '"' => quoted = !quoted,
            ' ' | '\t' if !quoted => {
                if !cur.is_empty() {
                    v.push(std::mem::take(&mut cur));
                }
            }
            _ => cur.push(c),
        }
    }
    if !cur.is_empty() {
        v.push(cur);
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn doc_shortcut_that_cua_garena() {
        // Shortcut created by the Garena installer in the virtual C: drive (skipped if not installed).
        let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../runtime/prefix-cx/drive_c/ProgramData/Microsoft/Windows/Start Menu/Programs/Garena/Garena/Garena.lnk");
        if p.exists() {
            let l = read(&p).expect("đọc được Garena.lnk");
            eprintln!("{l:?}");
            assert!(l.target.to_ascii_lowercase().ends_with("garena.exe"), "{l:?}");
            assert!(l.target.starts_with("C:\\"), "{l:?}");
            assert!(!l.args.contains('\0') && !l.workdir.contains('\0'), "{l:?}");
            let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../runtime/prefix-cx");
            let exe = crate::importer::from_windows(&root, &l.target).expect("tìm được Garena.exe trong ổ C: ảo");
            assert!(exe.is_file(), "{}", exe.display());
            let (args, why) = crate::importer::compat_args(&exe);
            assert_eq!(args, vec!["--disable-gpu", "--disable-gpu-compositing"], "Garena có libcef.dll");
            assert!(why.is_some());
        }
    }

    #[test]
    fn tach_tham_so() {
        assert_eq!(split_args(r#"-a "C:\Program Files\x" --b"#), vec!["-a", r"C:\Program Files\x", "--b"]);
        assert!(split_args("   ").is_empty());
    }

    #[test]
    fn tu_choi_file_khong_phai_lnk() {
        assert!(parse(b"MZ\x90\x00").is_none());
        assert!(parse(&[]).is_none());
    }
}
