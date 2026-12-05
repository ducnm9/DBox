// "Dock" Wine app windows into the DBox window (macOS, via the Accessibility API).
//
// Wine's macOS driver (winemac.drv) has no virtual desktop: every Windows app is always
// its own separate Mac window. This module makes them look like they run INSIDE DBox:
//  1. find the windows of Wine processes,
//  2. move new windows into DBox's desktop area (cascaded, shrunk if allowed),
//  3. move along when DBox is dragged, and pull windows back if dragged outside the frame,
//  4. minimize/restore together with DBox,
//  5. raise above DBox when DBox is clicked,
//  6. report the window list to the taskbar ("wine-windows" event).
// Fullscreen windows (games) are left alone: not moved, not shrunk, not pulled back.
// Requires the Accessibility permission for DBox (granted once).
use std::collections::{HashMap, HashSet};
use std::ffi::{c_void, CString};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Duration;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

type CF = *const c_void;

#[repr(C)]
#[derive(Clone, Copy)]
struct CGPoint {
    x: f64,
    y: f64,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct CGSize {
    w: f64,
    h: f64,
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFStringCreateWithCString(alloc: CF, s: *const i8, enc: u32) -> CF;
    fn CFStringGetCString(s: CF, buf: *mut i8, len: isize, enc: u32) -> bool;
    fn CFStringGetLength(s: CF) -> isize;
    fn CFStringGetMaximumSizeForEncoding(len: isize, enc: u32) -> isize;
    fn CFRelease(x: CF);
    fn CFRetain(x: CF) -> CF;
    fn CFArrayGetCount(a: CF) -> isize;
    fn CFArrayGetValueAtIndex(a: CF, i: isize) -> CF;
    fn CFHash(x: CF) -> usize;
    fn CFBooleanGetValue(b: CF) -> bool;
    fn CFDictionaryCreate(
        alloc: CF,
        keys: *const CF,
        values: *const CF,
        n: isize,
        kcb: *const c_void,
        vcb: *const c_void,
    ) -> CF;
    static kCFBooleanTrue: CF;
    static kCFBooleanFalse: CF;
    static kCFTypeDictionaryKeyCallBacks: u8;
    static kCFTypeDictionaryValueCallBacks: u8;
}

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    /// IDs of the windows currently on screen, ordered from top to bottom.
    fn CGWindowListCreate(option: u32, relative_to: u32) -> CF;
    fn CGWindowListCopyWindowInfo(option: u32, relative_to: u32) -> CF;
    fn CGRectMakeWithDictionaryRepresentation(dict: CF, rect: *mut CGRect) -> bool;
    static kCGWindowOwnerPID: CF;
    static kCGWindowLayer: CF;
    static kCGWindowBounds: CF;
}
#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFDictionaryGetValue(d: CF, key: CF) -> CF;
    fn CFNumberGetValue(n: CF, ty: i32, out: *mut c_void) -> bool;
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct CGRect {
    origin: CGPoint,
    size: CGSize,
}

/// Normal (layer 0) windows currently on screen and large enough: (owner pid, width, height).
/// Used when there is no dock loop (e.g. the --compat command-line mode). Needs no Accessibility permission.
pub fn visible_windows() -> Vec<(i32, f64, f64)> {
    let mut v = vec![];
    unsafe {
        let arr = CGWindowListCopyWindowInfo(CG_ONSCREEN_ONLY, 0);
        if arr.is_null() {
            return v;
        }
        for i in 0..CFArrayGetCount(arr) {
            let d = CFArrayGetValueAtIndex(arr, i);
            let (mut pid, mut layer): (i32, i32) = (0, -1);
            let n = CFDictionaryGetValue(d, kCGWindowOwnerPID);
            let l = CFDictionaryGetValue(d, kCGWindowLayer);
            if n.is_null() || l.is_null() {
                continue;
            }
            // kCFNumberSInt32Type = 3
            CFNumberGetValue(n, 3, &mut pid as *mut i32 as *mut c_void);
            CFNumberGetValue(l, 3, &mut layer as *mut i32 as *mut c_void);
            let mut r = CGRect::default();
            let b = CFDictionaryGetValue(d, kCGWindowBounds);
            if layer == 0 && !b.is_null() && CGRectMakeWithDictionaryRepresentation(b, &mut r) && r.size.w >= 100.0 && r.size.h >= 50.0 {
                v.push((pid, r.size.w, r.size.h));
            }
        }
        CFRelease(arr);
    }
    v
}
const CG_ONSCREEN_ONLY: u32 = 1;

/// Current z-order: CGWindowID -> position (0 = topmost).
fn z_order() -> HashMap<usize, usize> {
    let mut m = HashMap::new();
    unsafe {
        let arr = CGWindowListCreate(CG_ONSCREEN_ONLY, 0);
        if arr.is_null() {
            return m;
        }
        for i in 0..CFArrayGetCount(arr) {
            // The array holds CGWindowID values directly (not CF objects).
            m.insert(CFArrayGetValueAtIndex(arr, i) as usize, i as usize);
        }
        CFRelease(arr);
    }
    m
}

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn AXIsProcessTrustedWithOptions(opts: CF) -> bool;
    fn AXUIElementCreateApplication(pid: i32) -> CF;
    fn AXUIElementCreateSystemWide() -> CF;
    fn AXUIElementSetMessagingTimeout(el: CF, secs: f32) -> i32;
    fn AXUIElementGetPid(el: CF, pid: *mut i32) -> i32;
    fn AXUIElementCopyAttributeValue(el: CF, attr: CF, out: *mut CF) -> i32;
    fn AXUIElementSetAttributeValue(el: CF, attr: CF, v: CF) -> i32;
    fn AXUIElementIsAttributeSettable(el: CF, attr: CF, out: *mut bool) -> i32;
    fn AXUIElementPerformAction(el: CF, action: CF) -> i32;
    // Private (undocumented) function, but stable for years; yabai, Hammerspoon and
    // Rectangle all use it. Returns the system window ID (CGWindowID).
    fn _AXUIElementGetWindow(el: CF, out: *mut u32) -> i32;
    fn AXValueCreate(t: u32, p: *const c_void) -> CF;
    fn AXValueGetValue(v: CF, t: u32, p: *mut c_void) -> bool;
}

const UTF8: u32 = 0x0800_0100;
const AX_POINT: u32 = 1;
const AX_SIZE: u32 = 2;
/// Actual size of the web area (desktop) and the taskbar, reported by the UI (in points).
/// Needed because on macOS Tauri reports inner_size as the whole window (including the title bar).
/// Stored as f64 bits so reads/writes need no lock.
static VIEW_H: AtomicU64 = AtomicU64::new(0);
static TASKBAR_H: AtomicU64 = AtomicU64::new(0);

/// The UI has an overlay open (Start menu, quit dialog, settings): pause raising Windows
/// windows above DBox, otherwise they would cover the overlay.
static OVERLAY: AtomicBool = AtomicBool::new(false);

pub fn set_overlay(open: bool) {
    OVERLAY.store(open, Ordering::Relaxed);
}

pub fn set_viewport(view_h: f64, taskbar_h: f64) {
    VIEW_H.store(view_h.to_bits(), Ordering::Relaxed);
    TASKBAR_H.store(taskbar_h.to_bits(), Ordering::Relaxed);
}
fn load(a: &AtomicU64, default: f64) -> f64 {
    let v = f64::from_bits(a.load(Ordering::Relaxed));
    if v > 0.0 { v } else { default }
}

fn cfstr(s: &str) -> CF {
    let c = CString::new(s).unwrap();
    unsafe { CFStringCreateWithCString(std::ptr::null(), c.as_ptr(), UTF8) }
}

/// Whether the Accessibility permission is granted. prompt=true: show the system dialog.
pub fn trusted(prompt: bool) -> bool {
    unsafe {
        if !prompt {
            return AXIsProcessTrustedWithOptions(std::ptr::null());
        }
        let key = cfstr("AXTrustedCheckOptionPrompt");
        let keys = [key];
        let vals = [kCFBooleanTrue];
        let d = CFDictionaryCreate(
            std::ptr::null(),
            keys.as_ptr(),
            vals.as_ptr(),
            1,
            &kCFTypeDictionaryKeyCallBacks as *const u8 as *const c_void,
            &kCFTypeDictionaryValueCallBacks as *const u8 as *const c_void,
        );
        let r = AXIsProcessTrustedWithOptions(d);
        CFRelease(d);
        CFRelease(key);
        r
    }
}

struct Attrs {
    windows: CF,
    position: CF,
    size: CF,
    subrole: CF,
    frontmost: CF,
    title: CF,
    minimized: CF,
    fullscreen: CF,
    raise: CF,
    main: CF,
}
impl Attrs {
    fn new() -> Self {
        Attrs {
            windows: cfstr("AXWindows"),
            position: cfstr("AXPosition"),
            size: cfstr("AXSize"),
            subrole: cfstr("AXSubrole"),
            frontmost: cfstr("AXFrontmost"),
            title: cfstr("AXTitle"),
            minimized: cfstr("AXMinimized"),
            fullscreen: cfstr("AXFullScreen"),
            raise: cfstr("AXRaise"),
            main: cfstr("AXMain"),
        }
    }
}

unsafe fn get_pair<T: Copy + Default>(el: CF, attr: CF, ty: u32) -> Option<T> {
    let mut v: CF = std::ptr::null();
    if AXUIElementCopyAttributeValue(el, attr, &mut v) != 0 || v.is_null() {
        return None;
    }
    let mut out = T::default();
    let ok = AXValueGetValue(v, ty, &mut out as *mut T as *mut c_void);
    CFRelease(v);
    if ok { Some(out) } else { None }
}
impl Default for CGPoint {
    fn default() -> Self { CGPoint { x: 0.0, y: 0.0 } }
}
impl Default for CGSize {
    fn default() -> Self { CGSize { w: 0.0, h: 0.0 } }
}

unsafe fn set_pair<T>(el: CF, attr: CF, ty: u32, val: &T) {
    let v = AXValueCreate(ty, val as *const T as *const c_void);
    if !v.is_null() {
        AXUIElementSetAttributeValue(el, attr, v);
        CFRelease(v);
    }
}

/// Create the AX element of an app with a short timeout: a hung Wine app will not make every
/// AX call wait ~6 seconds (the default), so the dock loop and taskbar do not stall with it.
unsafe fn ax_app(pid: i32) -> CF {
    let app = AXUIElementCreateApplication(pid);
    if !app.is_null() {
        AXUIElementSetMessagingTimeout(app, 0.2);
    }
    app
}

unsafe fn str_attr(el: CF, attr: CF) -> String {
    let mut v: CF = std::ptr::null();
    if AXUIElementCopyAttributeValue(el, attr, &mut v) != 0 || v.is_null() {
        return String::new();
    }
    let cap = CFStringGetMaximumSizeForEncoding(CFStringGetLength(v), UTF8).max(0) + 1;
    let mut buf = vec![0i8; cap as usize];
    let ok = CFStringGetCString(v, buf.as_mut_ptr(), cap, UTF8);
    CFRelease(v);
    if !ok {
        return String::new();
    }
    std::ffi::CStr::from_ptr(buf.as_ptr()).to_string_lossy().into_owned()
}

unsafe fn subrole(el: CF, a: &Attrs) -> String {
    str_attr(el, a.subrole)
}

unsafe fn bool_attr(el: CF, attr: CF) -> bool {
    let mut v: CF = std::ptr::null();
    if AXUIElementCopyAttributeValue(el, attr, &mut v) != 0 || v.is_null() {
        return false;
    }
    let b = CFBooleanGetValue(v);
    CFRelease(v);
    b
}

unsafe fn set_bool(el: CF, attr: CF, val: bool) {
    AXUIElementSetAttributeValue(el, attr, if val { kCFBooleanTrue } else { kCFBooleanFalse });
}

unsafe fn settable(el: CF, attr: CF) -> bool {
    let mut b = false;
    AXUIElementIsAttributeSettable(el, attr, &mut b) == 0 && b
}

/// Stable identifier of a window. Uses CGWindowID: the AX element (and its CFHash)
/// changes each time Wine minimizes/restores the window, while the CGWindowID does not.
unsafe fn window_key(pid: i32, el: CF) -> (i32, usize) {
    let mut wid: u32 = 0;
    if _AXUIElementGetWindow(el, &mut wid) == 0 && wid != 0 {
        (pid, wid as usize)
    } else {
        (pid, CFHash(el))
    }
}

/// AX windows (retained) of an application. The caller must CFRelease each one.
unsafe fn windows_of(app: CF, a: &Attrs) -> Vec<CF> {
    let mut arr: CF = std::ptr::null();
    if AXUIElementCopyAttributeValue(app, a.windows, &mut arr) != 0 || arr.is_null() {
        return vec![];
    }
    let n = CFArrayGetCount(arr);
    let mut v = Vec::new();
    for i in 0..n {
        let w = CFArrayGetValueAtIndex(arr, i);
        if !w.is_null() {
            v.push(CFRetain(w));
        }
    }
    CFRelease(arr);
    v
}

// ---- Wine processes ----------------------------------------------------------

/// Wine background processes, not programs opened by the user.
const SYSTEM_EXES: &[&str] = &[
    "services.exe", "winedevice.exe", "plugplay.exe", "svchost.exe", "explorer.exe",
    "rpcss.exe", "conhost.exe", "start.exe", "wineboot.exe", "winemenubuilder.exe",
    "tabtip.exe", "rundll32.exe", "taskkill.exe",
];

#[derive(Clone)]
pub(crate) struct Proc {
    pub(crate) pid: i32,
    /// Windows file name (e.g. "notepad.exe"); empty if not known yet (right after startup).
    pub(crate) exe: String,
}

/// Whether the process runs a Wine executable (wine / wine-preloader), excluding wineserver.
fn is_wine_binary(pid: i32) -> bool {
    extern "C" {
        // libproc (part of libSystem): path of the process's executable file.
        fn proc_pidpath(pid: i32, buf: *mut u8, size: u32) -> i32;
    }
    let mut buf = [0u8; 4096];
    // SAFETY: buf is large enough for PROC_PIDPATHINFO_MAXSIZE (4*MAXPATHLEN); proc_pidpath writes at most buf.len().
    let n = unsafe { proc_pidpath(pid, buf.as_mut_ptr(), buf.len() as u32) };
    if n <= 0 {
        return false;
    }
    let p = String::from_utf8_lossy(&buf[..n as usize]);
    p.ends_with("/wine") || p.ends_with("/wine64") || p.ends_with("-preloader")
}

/// Shared snapshot of the process list: the dock loop, taskbar, orphan monitor and quit dialog
/// all query it, so `ps` runs only once per short interval.
const PROCS_TTL: Duration = Duration::from_millis(400);
static PROCS_CACHE: Mutex<Option<(std::time::Instant, Vec<Proc>)>> = Mutex::new(None);

/// Wine processes that may have windows (excluding wineserver).
pub(crate) fn wine_procs() -> Vec<Proc> {
    // Hold the lock during the scan: concurrent callers wait for the result instead of running overlapping `ps` calls.
    let mut g = PROCS_CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((t, v)) = g.as_ref() {
        if t.elapsed() < PROCS_TTL {
            return v.clone();
        }
    }
    let v = scan_wine_procs();
    *g = Some((std::time::Instant::now(), v.clone()));
    v
}

fn scan_wine_procs() -> Vec<Proc> {
    let out = match Command::new("ps").args(["-axo", "pid=,comm="]).output() {
        Ok(o) => String::from_utf8_lossy(&o.stdout).into_owned(),
        Err(_) => return vec![],
    };
    out.lines()
        .filter_map(|l| {
            let l = l.trim();
            let (pid, comm) = l.split_once(char::is_whitespace)?;
            let c = comm.trim();
            // A Windows process in Wine shows up as "C:\windows\...\x.exe", or as a Unix path
            // "/Users/.../game.exe" when launched by Unix path (how DBox opens installed apps
            // and games). Both end with ".exe".
            let b = c.as_bytes();
            let win_path = b.len() > 3 && b[1] == b':' && b[2] == b'\\';
            let is_exe = c.len() > 4 && c[c.len() - 4..].eq_ignore_ascii_case(".exe");
            let exe = if win_path || is_exe {
                c.rsplit(['\\', '/']).next().unwrap_or("").to_string()
            } else if c.contains("wine-preloader") || c.ends_with("/wine") || c.ends_with("/wine64") {
                String::new()
            } else if pid.parse::<i32>().map(is_wine_binary).unwrap_or(false) {
                // Wine names the process after the Windows command line. When a program is opened with a
                // command line that does not contain the exe name (Garena opens FC Online's fczf.exe: "-garenaToken ..."),
                // the displayed name does not look like an exe: recognize it via the real executable (wine).
                String::new()
            } else {
                return None;
            };
            Some(Proc { pid: pid.parse().ok()?, exe })
        })
        .collect()
}

/// File names (deduplicated) of the Windows programs the user is running.
pub fn user_exes() -> Vec<String> {
    let mut v: Vec<String> = vec![];
    for p in wine_procs() {
        if !p.exe.is_empty()
            && !SYSTEM_EXES.contains(&p.exe.to_ascii_lowercase().as_str())
            && !v.contains(&p.exe)
        {
            v.push(p.exe);
        }
    }
    v
}

/// Names of the Windows programs the user is running (for the quit dialog).
/// Duplicate names are merged with a count: "notepad.exe (2)".
pub fn user_programs() -> Vec<String> {
    let mut counts: Vec<(String, usize)> = vec![];
    for p in wine_procs() {
        if p.exe.is_empty() || SYSTEM_EXES.contains(&p.exe.to_ascii_lowercase().as_str()) {
            continue;
        }
        match counts.iter_mut().find(|(n, _)| *n == p.exe) {
            Some((_, c)) => *c += 1,
            None => counts.push((p.exe, 1)),
        }
    }
    counts
        .into_iter()
        .map(|(n, c)| if c > 1 { format!("{} ({})", n, c) } else { n })
        .collect()
}

// ---- Window list for the taskbar --------------------------------------------

#[derive(Serialize, Clone, PartialEq)]
pub struct Task {
    pid: i32,
    /// CGWindowID (or the AX element hash if unavailable): distinguishes windows with the same title.
    id: usize,
    title: String,
    exe: String,
    minimized: bool,
}

static TASKS: Mutex<Vec<Task>> = Mutex::new(Vec::new());

impl Task {
    pub fn pid(&self) -> i32 {
        self.pid
    }
    pub fn exe(&self) -> &str {
        &self.exe
    }
}

pub fn tasks() -> Vec<Task> {
    TASKS.lock().map(|t| t.clone()).unwrap_or_default()
}

/// Bring a Wine window to the front (taskbar click). Restores it if minimized.
pub fn focus(pid: i32, id: usize) {
    let a = Attrs::new();
    unsafe {
        let app = ax_app(pid);
        if app.is_null() {
            return;
        }
        for el in windows_of(app, &a) {
            if window_key(pid, el).1 == id {
                // Wine ignores AXMinimized=false; AXRaise both restores and brings it to the front.
                AXUIElementPerformAction(el, a.raise);
                set_bool(app, a.frontmost, true);
            }
            CFRelease(el);
        }
        CFRelease(app);
    }
}

/// How long to wait (in 100 ms ticks) after the user clicks DBox before handing activation
/// back to the Windows app: enough for a double-click on an icon.
const HANDOFF_TICKS: u32 = 5;

/// Adopted windows currently visible, in z-order from top to bottom: (z position, pid).
unsafe fn adopted_stack(
    live_apps: &HashMap<i32, CF>,
    adopted: &HashSet<(i32, usize)>,
    a: &Attrs,
) -> Vec<(usize, i32)> {
    let z = z_order();
    let mut v = vec![];
    for (pid, app_el) in live_apps {
        for el in windows_of(*app_el, a) {
            let id = window_key(*pid, el);
            if adopted.contains(&id) && !bool_attr(el, a.minimized) {
                if let Some(&zi) = z.get(&id.1) {
                    v.push((zi, *pid));
                }
            }
            CFRelease(el);
        }
    }
    v.sort();
    v
}

/// AXRaise every adopted window, bottom-most first, to keep their relative order.
unsafe fn raise_stack(live_apps: &HashMap<i32, CF>, adopted: &HashSet<(i32, usize)>, a: &Attrs) {
    let z = z_order();
    let mut wins: Vec<(usize, CF)> = vec![];
    for (pid, app_el) in live_apps {
        for el in windows_of(*app_el, a) {
            let id = window_key(*pid, el);
            match z.get(&id.1) {
                Some(&zi) if adopted.contains(&id) && !bool_attr(el, a.minimized) => wins.push((zi, el)),
                _ => CFRelease(el),
            }
        }
    }
    wins.sort_by(|x, y| y.0.cmp(&x.0));
    for (_, el) in &wins {
        AXUIElementPerformAction(*el, a.raise);
    }
    for (_, el) in wins {
        CFRelease(el);
    }
}

/// PID of the app currently active on macOS.
fn frontmost_pid() -> Option<i32> {
    // Ask via Accessibility: system-wide element -> AXFocusedApplication -> pid.
    unsafe {
        let sys = AXUIElementCreateSystemWide();
        let attr = cfstr("AXFocusedApplication");
        let mut app: CF = std::ptr::null();
        let ok = AXUIElementCopyAttributeValue(sys, attr, &mut app) == 0 && !app.is_null();
        CFRelease(attr);
        CFRelease(sys);
        if !ok {
            return None;
        }
        let mut pid: i32 = 0;
        let r = AXUIElementGetPid(app, &mut pid);
        CFRelease(app);
        if r == 0 { Some(pid) } else { None }
    }
}

/// CGWindowID of DBox's own main window.
fn own_window_id(a: &Attrs) -> Option<usize> {
    unsafe {
        let pid = std::process::id() as i32;
        let app = ax_app(pid);
        if app.is_null() {
            return None;
        }
        let mut found = None;
        for el in windows_of(app, a) {
            if found.is_none() && subrole(el, a) == "AXStandardWindow" {
                let (_, wid) = window_key(pid, el);
                found = Some(wid);
            }
            CFRelease(el);
        }
        CFRelease(app);
        found
    }
}

pub fn start(app: AppHandle) {
    std::thread::spawn(move || run(app));
}


/// DBox's desktop area on screen (point coordinates, top-left origin), excluding the taskbar.
#[derive(Clone, Copy)]
struct Area {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

/// Minimum part of a window that must stay inside the frame when dragged (so it can still be grabbed).
const KEEP_W: f64 = 120.0;
const KEEP_H: f64 = 40.0;

fn run(app: AppHandle) {
    let a = Attrs::new();
    let mut last_report = String::new();
    let mut adopted: HashSet<(i32, usize)> = HashSet::new();
    // Windows minimized by DBox (so only those are restored).
    let mut hidden_by_us: HashSet<(i32, usize)> = HashSet::new();
    // Most recent normal position/size of each window. Wine shrinks and offsets windows after
    // every minimize/restore (whether by DBox, the taskbar or the Dock), so when a window is
    // restored DBox resets it to these values. Size is None if the window cannot be resized (it must
    // be measured while normal: while minimized macOS always reports it as not resizable).
    let mut normal_geom: HashMap<(i32, usize), (CGPoint, Option<CGSize>)> = HashMap::new();
    let mut was_min: HashSet<(i32, usize)> = HashSet::new();
    // Adopted borderless windows (the AXUnknown role is normal for them).
    let mut borderless: HashSet<(i32, usize)> = HashSet::new();
    // Windows for which the DBox frame was already enlarged to fit (once per window).
    let mut grown: HashSet<(i32, usize)> = HashSet::new();
    let mut last_origin: Option<(f64, f64)> = None;
    // CGWindowID of the DBox window (fetched once).
    let mut own_wid: Option<usize> = None;
    let mut handoff_at: Option<u32> = None;
    let mut raise_at: Option<u32> = None;
    let mut was_minimized = false;
    let mut procs: Vec<Proc> = vec![];
    let mut tick: u32 = 0;
    let mut last_tasks: Vec<Task> = vec![];
    // Position assigned to a new window + deadline (tick). Wine often moves the window back to its
    // old place right after it appears, so during this period DBox resets it if it was moved.
    // Includes the size to keep (None: leave the size alone).
    let mut settling: HashMap<(i32, usize), (CGPoint, Option<CGSize>, u32)> = HashMap::new();

    loop {
        std::thread::sleep(Duration::from_millis(100));
        tick = tick.wrapping_add(1);
        if !trusted(false) {
            if tick % 600 == 1 {
                crate::dlog::warn("dock", "chưa có quyền Accessibility: không đặt được cửa sổ Windows vào khung");
            }
            continue;
        }
        let Some(win) = app.get_webview_window("main") else { continue };
        let minimized = win.is_minimized().unwrap_or(false);
        let scale = win.scale_factor().unwrap_or(1.0);
        let (Ok(pos), Ok(size)) = (win.outer_position(), win.outer_size()) else { continue };
        let (frame_h, frame_w) = (size.height as f64 / scale, size.width as f64 / scale);
        // The web area sits at the bottom of the window frame; the top part is the macOS title bar.
        let view_h = load(&VIEW_H, frame_h - 28.0).min(frame_h);
        let title_h = frame_h - view_h;
        let area = Area {
            x: pos.x as f64 / scale,
            y: pos.y as f64 / scale + title_h,
            w: frame_w,
            h: view_h - load(&TASKBAR_H, 44.0),
        };
        // Size of the screen containing DBox: a window covering it entirely is a fullscreen game.
        let screen = win
            .current_monitor()
            .ok()
            .flatten()
            .map(|m| {
                let s = m.scale_factor();
                (m.size().width as f64 / s, m.size().height as f64 / s)
            })
            .unwrap_or((f64::MAX, f64::MAX));

        if tick % 5 == 1 {
            procs = wine_procs();
        }

        let delta = last_origin.map(|(lx, ly)| (area.x - lx, area.y - ly)).unwrap_or((0.0, 0.0));
        last_origin = Some((area.x, area.y));
        let moved = delta.0 != 0.0 || delta.1 != 0.0;
        let min_changed = minimized != was_minimized;

        let mut seen: HashSet<(i32, usize)> = HashSet::new();
        let mut live_apps: HashMap<i32, CF> = HashMap::new();
        let mut cur_tasks: Vec<Task> = vec![];

        unsafe {
            for p in &procs {
                let app_el = ax_app(p.pid);
                if app_el.is_null() {
                    continue;
                }
                let mut any = false;
                for el in windows_of(app_el, &a) {
                    let id = window_key(p.pid, el);
                    let role = subrole(el, &a);
                    let sz = get_pair::<CGSize>(el, a.size, AX_SIZE);
                    let pt = get_pair::<CGPoint>(el, a.position, AX_POINT);
                    // Detailed per-window log: only when DBOX_LOG=debug (formatting is costly).
                    if crate::dlog::enabled(crate::dlog::Level::Debug) {
                    let rep = format!(
                        "pid {} exe '{}' role '{}' size {:?} pos {:?} adopted {} area {:.0},{:.0} {:.0}x{:.0}",
                        p.pid, p.exe, role, sz.map(|s| (s.w, s.h)), pt.map(|q| (q.x, q.y)),
                        adopted.contains(&id), area.x, area.y, area.w, area.h
                    );
                    if rep != last_report { crate::dlog::debug("dock", &rep); last_report = rep; }
                    }

                    // Only normal windows and dialogs; skip system bars, tooltips and menus.
                    // A minimized Wine window reports the AXUnknown role, so it is adopted by AXMinimized.
                    // Borderless windows (Firefox, game launchers, many games) also report AXUnknown:
                    // adopt one if it is the main window (AXMain) and large enough; menus/tooltips never
                    // become the main window. Once adopted it is remembered (e.g. when the user switches to another app).
                    let win_min = bool_attr(el, a.minimized);
                    if role == "AXUnknown" && !win_min && !borderless.contains(&id) {
                        if let (Some(s0), Some(p0)) = (sz, pt) {
                            if s0.w >= 200.0 && s0.h >= 120.0 && p0.x < 10000.0 && bool_attr(el, a.main) {
                                borderless.insert(id);
                            }
                        }
                    }
                    let known = role == "AXStandardWindow" || role == "AXDialog" || borderless.contains(&id);
                    if !known && !win_min {
                        // An adopted window in the middle of minimize/restore (Wine briefly reports AXUnknown):
                        // keep it in the list, just do not touch it.
                        if adopted.contains(&id) {
                            seen.insert(id);
                        }
                        CFRelease(el);
                        continue;
                    }
                    let (Some(sz), Some(pt)) = (sz, pt) else {
                        CFRelease(el);
                        continue;
                    };
                    seen.insert(id);
                    any = true;
                    let fullscreen = bool_attr(el, a.fullscreen)
                        || (sz.w >= screen.0 - 1.0 && sz.h >= screen.1 - 1.0);

                    cur_tasks.push(Task {
                        pid: p.pid,
                        id: id.1,
                        title: str_attr(el, a.title),
                        exe: p.exe.clone(),
                        minimized: win_min,
                    });

                    // 1) DBox was just minimized / restored: follow it.
                    if min_changed && adopted.contains(&id) {
                        if minimized && !win_min {
                            hidden_by_us.insert(id);
                            set_bool(el, a.minimized, true);
                        } else if !minimized && hidden_by_us.remove(&id) {
                            // Wine ignores AXMinimized=false; only AXRaise restores it.
                            set_bool(el, a.minimized, false);
                            AXUIElementPerformAction(el, a.raise);
                        }
                    }
                    // 2) The window just left the minimized state (no matter who did it): restore its old position/size.
                    if win_min {
                        was_min.insert(id);
                    } else if was_min.remove(&id) {
                        if let Some(&(p0, s0)) = normal_geom.get(&id) {
                            if let Some(s0) = s0 {
                                set_pair(el, a.size, AX_SIZE, &s0);
                            }
                            set_pair(el, a.position, AX_POINT, &p0);
                            settling.insert(id, (p0, s0, tick.wrapping_add(20)));
                            CFRelease(el);
                            continue;
                        }
                    }
                    if minimized || win_min || fullscreen {
                        // Hidden or fullscreen game: leave the position alone.
                        if !adopted.contains(&id) && fullscreen {
                            adopted.insert(id); // treat as adopted so it is not moved when leaving fullscreen
                        }
                        CFRelease(el);
                        continue;
                    }

                    if let Some((target, want_sz, until)) = settling.get(&id).copied() {
                        if tick < until {
                            let t = if moved {
                                CGPoint { x: target.x + delta.0, y: target.y + delta.1 }
                            } else {
                                target
                            };
                            settling.insert(id, (t, want_sz, until));
                            if let Some(ws) = want_sz {
                                if (ws.w - sz.w).abs() > 1.0 || (ws.h - sz.h).abs() > 1.0 {
                                    set_pair(el, a.size, AX_SIZE, &ws);
                                }
                            }
                            if (t.x - pt.x).abs() > 1.0 || (t.y - pt.y).abs() > 1.0 {
                                set_pair(el, a.position, AX_POINT, &t);
                            }
                            CFRelease(el);
                            continue;
                        }
                        settling.remove(&id);
                    }

                    if adopted.contains(&id) {
                        // 2) Follow DBox when it is dragged; 3) pull back if dragged out of the frame.
                        let (mut x, mut y) = (pt.x, pt.y);
                        if moved {
                            x += delta.0;
                            y += delta.1;
                        }
                        let cx = x.clamp(area.x, (area.x + area.w - KEEP_W).max(area.x));
                        let cy = y.clamp(area.y, (area.y + area.h - KEEP_H).max(area.y));
                        if (cx - pt.x).abs() > 0.5 || (cy - pt.y).abs() > 0.5 {
                            set_pair(el, a.position, AX_POINT, &CGPoint { x: cx, y: cy });
                        }
                        // Remember the normal position/size (measure resizability once).
                        let resizable = match normal_geom.get(&id) {
                            Some((_, s0)) => s0.is_some(),
                            None => settable(el, a.size),
                        };
                        normal_geom.insert(id, (CGPoint { x: cx, y: cy }, resizable.then_some(sz)));
                        // Window larger than the frame (fixed-size game tied to its resolution): enlarge the DBox
                        // frame to fit, if the screen has room. Measured here (the real size has settled), not right after
                        // requesting a shrink: Accessibility returns the requested size, not the real one.
                        let (grow_w, grow_h) = ((sz.w - area.w).max(0.0), (sz.h - area.h).max(0.0));
                        if (grow_w > 1.0 || grow_h > 1.0) && !settling.contains_key(&id) && grown.insert(id) {
                            let (nw, nh) = (frame_w + grow_w, frame_h + grow_h);
                            if nw <= screen.0 && nh <= screen.1 {
                                let _ = win.set_size(tauri::LogicalSize::new(nw, nh));
                                crate::dlog::info(
                                    "dock",
                                    &format!("nới khung DBox thành {nw:.0}x{nh:.0} cho cửa sổ {:.0}x{:.0}", sz.w, sz.h),
                                );
                            }
                        }
                    } else if sz.w >= 80.0 && sz.h >= 50.0 {
                        // New window: cascade by the number of open windows. If it does not fit at the
                        // cascade position, place it at the top-left corner of the frame.
                        let n = (adopted.len() % 8) as f64;
                        let (mut dx, mut dy) = (40.0 + 30.0 * n, 30.0 + 30.0 * n);
                        let mut margin = 10.0;
                        if sz.w > area.w - dx - margin || sz.h > area.h - dy - margin {
                            (dx, dy, margin) = (0.0, 0.0, 0.0);
                        }
                        // Only shrink windows that allow resizing; fixed-size games stay as they are.
                        let resizable = settable(el, a.size);
                        if resizable {
                            let nw = sz.w.min(area.w - dx - margin).max(80.0);
                            let nh = sz.h.min(area.h - dy - margin).max(50.0);
                            if nw != sz.w || nh != sz.h {
                                set_pair(el, a.size, AX_SIZE, &CGSize { w: nw, h: nh });
                            }
                        }
                        // Real size after shrinking (games usually refuse to shrink: fixed size tied to resolution).
                        let real = get_pair::<CGSize>(el, a.size, AX_SIZE).unwrap_or(sz);
                        let target = if resizable && real.w <= area.w && real.h <= area.h {
                            CGPoint { x: area.x + dx, y: area.y + dy }
                        } else {
                            // Fixed size (many games): center in the frame.
                            CGPoint {
                                x: area.x + ((area.w - real.w) / 2.0).max(0.0),
                                y: area.y + ((area.h - real.h) / 2.0).max(0.0),
                            }
                        };
                        set_pair(el, a.position, AX_POINT, &target);
                        settling.insert(id, (target, None, tick.wrapping_add(30)));
                        adopted.insert(id);
                        // Newly opened window: raise it and give it keyboard focus.
                        AXUIElementPerformAction(el, a.raise);
                        set_bool(app_el, a.frontmost, true);
                    }
                    CFRelease(el);
                }
                if any {
                    live_apps.insert(p.pid, app_el);
                } else {
                    CFRelease(app_el);
                }
            }

            adopted.retain(|id| seen.contains(id));
            hidden_by_us.retain(|id| seen.contains(id));
            normal_geom.retain(|id, _| seen.contains(id));
            was_min.retain(|id| seen.contains(id));
            borderless.retain(|id| seen.contains(id));
            grown.retain(|id| seen.contains(id));
            settling.retain(|id, _| seen.contains(id));

            // The DBox desktop always stays below the Windows windows (like a real desktop).
            // macOS does not let windows of an inactive app sit above the active app,
            // so when the user clicks DBox (DBox becomes active and covers the Windows windows):
            //   after HANDOFF_TICKS: reactivate the topmost Windows app (waiting so a double-click
            //   on an icon can finish), then 2 ticks later AXRaise the remaining windows, bottom-most first.
            //   When a Windows app is active (e.g. a taskbar button was just clicked) and other Windows
            //   windows are still covered by DBox: AXRaise on them is enough (the Windows app is active, so it works).
            let focused = win.is_focused().unwrap_or(false);
            if minimized || adopted.is_empty() || OVERLAY.load(Ordering::Relaxed) {
                handoff_at = None;
                raise_at = None;
            } else if tick % 2 == 0 && handoff_at.is_none() && raise_at.is_none() {
                if own_wid.is_none() {
                    own_wid = own_window_id(&a);
                }
                let stack = adopted_stack(&live_apps, &adopted, &a);
                let my_z = own_wid.and_then(|me| z_order().get(&me).copied());
                if let (Some(my_z), Some(&(_, top_pid))) = (my_z, stack.first()) {
                    let any_below = stack.iter().any(|&(zi, _)| zi > my_z);
                    if focused && any_below {
                        handoff_at = Some(tick.wrapping_add(HANDOFF_TICKS));
                    } else if !focused && any_below && frontmost_pid() == Some(top_pid) {
                        raise_at = Some(tick);
                    }
                }
            } else if !focused {
                handoff_at = None;
            }
            if handoff_at == Some(tick) {
                handoff_at = None;
                if let Some(&(_, pid)) = adopted_stack(&live_apps, &adopted, &a).first() {
                    if let Some(app_el) = live_apps.get(&pid) {
                        set_bool(*app_el, a.frontmost, true);
                        raise_at = Some(tick.wrapping_add(2));
                    }
                }
            }
            if raise_at == Some(tick) {
                raise_at = None;
                raise_stack(&live_apps, &adopted, &a);
            }

            for (_, app_el) in live_apps {
                CFRelease(app_el);
            }
        }
        was_minimized = minimized;

        if cur_tasks != last_tasks {
            if let Ok(mut t) = TASKS.lock() {
                *t = cur_tasks.clone();
            }
            let _ = app.emit("wine-windows", &cur_tasks);
            last_tasks = cur_tasks;
        }
    }
}
