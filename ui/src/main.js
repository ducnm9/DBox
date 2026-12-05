import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { ICONS, appIcon } from "./icons.js";
import "./filemanager.js"; // defines window.openFileManager
import { addIconMenuItems, initCleanButton } from "./icon-menu.js";
import { setupImportDialog, startImport, pickAndImport } from "./import-dialog.js";

const $ = (s) => document.querySelector(s);
const iconsEl = $("#icons");
const tasksEl = $("#tasks");
const statusEl = $("#status");
const setupPanel = $("#setup");
const setupLog = $("#setup-log");
const startMenu = $("#startmenu");
const toastEl = $("#toast");

let state = { st: null, apps: [] };

// ---- utilities ------------------------------------------------------------
function setStatus(text, kind) {
  statusEl.title = text;
  statusEl.className = "status status--" + (kind || "busy");
}
let toastTimer;
function toast(text, ms = 2500) {
  toastEl.textContent = text;
  toastEl.classList.remove("hidden");
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => toastEl.classList.add("hidden"), ms);
}
function logLine(text) {
  setupLog.classList.remove("hidden");
  setupLog.textContent += text + "\n";
  setupLog.scrollTop = setupLog.scrollHeight;
}
function tickClock() {
  const d = new Date(), p = (n) => String(n).padStart(2, "0");
  $("#clock").textContent = `${p(d.getHours())}:${p(d.getMinutes())}\n${p(d.getDate())}/${p(d.getMonth() + 1)}/${d.getFullYear()}`;
}
setInterval(tickClock, 15000); tickClock();

// ---- icon -----------------------------------------------------------------
const glyph = (a) => {
  if (a.key === "winefile") return ICONS.computer;
  if (a.kind === "desktop") return a.icon === "folder" ? ICONS.folder : (a.icon === "lnk" ? ICONS.lnk : ICONS.exe);
  return appIcon(a.key);
};

// ---- First-run setup -------------------------------------------------------
// Runs by itself when conditions are met: if Wine exists but there is no virtual C: drive, create it with no
// click needed. Shows a checklist (Rosetta, Accessibility, disk space, C: drive) with fixes, auto-updating when done.
const ROSETTA_CMD = "softwareupdate --install-rosetta --agree-to-license";
const OPTIONAL_KEYS = ["firefox", "7zip", "notepadpp"];
let pre = null;            // latest preflight result
let creating = false;      // creating the C: drive
let createFailed = false;  // auto-create was tried and failed: wait for the user to retry
let setupManual = false;   // the user opened the panel from Start
let optionalPending = false; // setup just finished in this session: offer optional apps
let setupPoll = null;
let resetArm = null;
let setupDismissed = false; // the user closed the panel: do not reopen it in this session

function chk(kind, text, hint, actions) {
  const li = document.createElement("li");
  li.className = "chk chk--" + kind;
  const ico = document.createElement("span");
  ico.className = "chk-ico";
  ico.textContent = { ok: "✓", bad: "✕", warn: "!", busy: "…" }[kind];
  const body = document.createElement("div");
  const t = document.createElement("div");
  t.textContent = text;
  body.appendChild(t);
  if (hint) {
    const h = document.createElement("div");
    h.className = "chk-hint";
    h.textContent = hint;
    body.appendChild(h);
  }
  if (actions?.length) {
    const row = document.createElement("div");
    row.className = "chk-act";
    for (const [label, fn] of actions) {
      const b = document.createElement("button");
      b.className = "btn btn--small";
      b.textContent = label;
      b.onclick = fn;
      row.appendChild(b);
    }
    body.appendChild(row);
  }
  li.append(ico, body);
  return li;
}

function setupReady() {
  const st = state.st;
  return !!(st && st.wine_installed && st.prefix_ready && pre && pre.rosetta && pre.accessibility);
}

function renderSetup() {
  const st = state.st, list = $("#checks");
  list.innerHTML = "";
  if (!st || !pre) return;
  // Wine
  if (st.wine_installed) list.appendChild(chk("ok", "Wine đã sẵn sàng"));
  else list.appendChild(chk("bad", "Chưa có Wine",
    st.dev ? "Bản dev: bấm “Cài Wine” bên dưới." : "Bản cài DBox thiếu phần Wine. Hãy tải lại DBox."));
  // Rosetta
  if (pre.rosetta) list.appendChild(chk("ok", "Rosetta 2 đã cài"));
  else list.appendChild(chk("bad", "Chưa cài Rosetta 2",
    "Mở Terminal, chạy lệnh: " + ROSETTA_CMD + " (cần mạng). DBox tự chạy tiếp khi cài xong.",
    [["Sao chép lệnh", async () => { try { await navigator.clipboard.writeText(ROSETTA_CMD); toast("Đã sao chép lệnh."); } catch { toast(ROSETTA_CMD, 6000); } }]]));
  if (pre.macos_unsupported) list.appendChild(chk("warn", "macOS " + pre.macos + ": Rosetta không còn hỗ trợ app Intel",
    "DBox dự kiến không chạy được từ macOS 28 trở lên (xem docs/rosetta.md)."));
  // Disk space
  if (pre.free_gb >= pre.need_gb) list.appendChild(chk("ok", "Dung lượng trống: " + pre.free_gb.toFixed(1) + " GB"));
  else list.appendChild(chk("warn", "Dung lượng trống thấp: " + pre.free_gb.toFixed(1) + " GB",
    "Nên còn ít nhất " + pre.need_gb + " GB cho ổ C: ảo và app."));
  // C: drive
  if (st.prefix_ready) list.appendChild(chk("ok", "Ổ C: ảo đã có"));
  else if (creating) list.appendChild(chk("busy", "Đang tạo ổ C: ảo…", "Khoảng một phút, đừng đóng DBox."));
  else if (!st.wine_installed || !pre.rosetta) list.appendChild(chk("bad", "Chưa có ổ C: ảo", "Sẽ tự tạo khi đủ Wine và Rosetta."));
  else list.appendChild(chk("bad", "Chưa có ổ C: ảo", createFailed ? "Lần tạo trước bị lỗi, xem nhật ký bên dưới." : null));
  // Accessibility
  if (pre.accessibility) list.appendChild(chk("ok", "Quyền Accessibility đã cấp"));
  else list.appendChild(chk("bad", "Chưa cấp quyền Accessibility",
    "Cần để đặt cửa sổ Windows vào khung DBox. Bật DBox trong Cài đặt hệ thống → Quyền riêng tư & Bảo mật → Accessibility. " +
    "Đã bật mà vẫn ✕ (thường sau khi cập nhật DBox): bấm “Đặt lại quyền” rồi cấp lại, hoặc “Khởi động lại DBox”.",
    [["Cấp quyền…", () => invoke("dock_trusted", { prompt: true }).then(refreshPre)],
     ["Mở Cài đặt", () => invoke("open_accessibility_settings")],
     ["Đặt lại quyền", () => invoke("reset_accessibility").then(refreshPre)]]));

  const ready = setupReady();
  $("#setup-intro").textContent = ready ? "DBox đã sẵn sàng." : "DBox cần vài thứ trước khi dùng:";
  $("#setup-progress").classList.toggle("hidden", !creating);
  const showCreate = st.wine_installed && !st.prefix_ready && !creating;
  $("#btn-prefix").classList.toggle("hidden", !showCreate);
  $("#btn-prefix").textContent = createFailed ? "Thử tạo lại ổ C: ảo" : "Tạo ổ C: ảo";
  $("#btn-setup").classList.toggle("hidden", !(st.dev && !st.wine_installed));
  $("#btn-provision").classList.toggle("hidden", !(st.dev && st.prefix_ready));
  $("#btn-reset").classList.toggle("hidden", !(st.prefix_ready && !creating));
  // Always closable. If conditions are not met the panel is only hidden; reopen via Start → Thiết lập.
  $("#btn-setup-close").classList.toggle("hidden", optionalPending && ready);
  $("#btn-setup-close").textContent = ready ? "Đóng" : "Để sau";
  $("#btn-restart").classList.toggle("hidden", pre.accessibility || creating);
  renderOptional(ready);
}

function renderOptional(ready) {
  const box = $("#optional");
  const todo = (state.apps || []).filter((a) => a.kind === "catalog" && !a.installed && OPTIONAL_KEYS.includes(a.key));
  const show = ready && optionalPending && todo.length > 0;
  box.classList.toggle("hidden", !show);
  if (!show) return;
  const listEl = $("#optional-list");
  if (listEl.dataset.keys === todo.map((a) => a.key).join()) return; // keep checked boxes
  listEl.dataset.keys = todo.map((a) => a.key).join();
  listEl.innerHTML = "";
  for (const a of todo) {
    const l = document.createElement("label");
    const c = document.createElement("input");
    c.type = "checkbox"; c.value = a.key; c.checked = a.key === "firefox";
    l.append(c, document.createTextNode(a.name));
    listEl.appendChild(l);
  }
}

async function refreshPre() {
  try { pre = await invoke("preflight"); } catch { pre = pre || null; }
  await updateSetup(true);
}

async function startCreate() {
  if (creating) return;
  creating = true; createFailed = false;
  renderSetup();
  try {
    const out = await invoke("create_prefix");
    if (out && out.trim()) logLine(out.trim());
    optionalPending = true;
    setupManual = false;
  } catch (e) {
    createFailed = true;
    logLine("Lỗi: " + e);
  }
  creating = false;
  await refresh();
}

// Update the setup panel from the state; auto-create the C: drive when conditions are met.
async function updateSetup(skipPre) {
  const st = state.st;
  if (!st) return;
  // Everything is ready and nobody opened the panel: skip re-running the check on every refresh.
  if (!skipPre && (!pre || !setupReady() || setupManual)) {
    try { pre = await invoke("preflight"); } catch { /* keep the old result */ }
  }
  if (!pre) return;
  if (st.wine_installed && !st.prefix_ready && pre.rosetta && !creating && !createFailed) {
    startCreate(); // do not wait: progress shows via events + renderSetup
  }
  const ready = setupReady();
  const show = (!ready && !setupDismissed) || setupManual || optionalPending || creating;
  setupPanel.classList.toggle("hidden", !show);
  renderSetup();
  // Not ready: re-check every 3 seconds (continues by itself once the user installs Rosetta / grants permission).
  if (!ready && !setupPoll) setupPoll = setInterval(refreshPre, 3000);
  if (ready && setupPoll) { clearInterval(setupPoll); setupPoll = null; }
}

listen("setup-progress", (e) => {
  const { state: s, message } = e.payload || {};
  if (s === "running") { creating = true; setStatus(message, "busy"); renderSetup(); }
});

$("#btn-prefix").onclick = () => { createFailed = false; startCreate(); };
$("#btn-setup").onclick = async () => {
  logLine("Bắt đầu cài Wine…");
  try { await invoke("setup_wine"); logLine("Đã chạy nền. Xong thì mở Start → Làm mới."); }
  catch (e) { logLine("Lỗi: " + e); }
};
$("#btn-provision").onclick = async () => {
  logLine("Cài app mặc định…");
  try { logLine(await invoke("provision", { key: "default" })); await refresh(); }
  catch (e) { logLine("Lỗi: " + e); }
};
// Recreate the C: drive: click twice (the second within 5 seconds) to confirm.
$("#btn-reset").onclick = async () => {
  const b = $("#btn-reset");
  if (!resetArm) {
    b.textContent = "Bấm lần nữa để xác nhận";
    resetArm = setTimeout(() => { resetArm = null; b.textContent = "Tạo lại ổ C: (giữ bản cũ)"; }, 5000);
    return;
  }
  clearTimeout(resetArm); resetArm = null;
  b.textContent = "Tạo lại ổ C: (giữ bản cũ)";
  creating = true; createFailed = false;
  renderSetup();
  try { logLine((await invoke("reset_prefix")).trim()); optionalPending = false; }
  catch (e) { createFailed = true; logLine("Lỗi: " + e); }
  creating = false;
  await refresh();
};
$("#btn-setup-close").onclick = () => { setupManual = false; optionalPending = false; setupDismissed = true; updateSetup(true); };
$("#btn-recheck").onclick = () => { logLine("Kiểm tra lại…"); refreshPre().then(() => refresh()); };
$("#btn-restart").onclick = () => invoke("restart_app");
$("#btn-optional-skip").onclick = () => { optionalPending = false; setupManual = false; updateSetup(true); };
$("#btn-optional-install").onclick = async () => {
  const keys = [...document.querySelectorAll("#optional-list input:checked")].map((c) => c.value);
  optionalPending = false;
  $("#btn-optional-install").disabled = true;
  for (const key of keys) {
    logLine("Cài " + key + "…");
    try { logLine((await invoke("provision", { key })).trim()); } catch (e) { logLine("Lỗi: " + e); }
  }
  $("#btn-optional-install").disabled = false;
  setupManual = false;
  await refresh();
};

// ---- state + desktop rendering -------------------------------------------
async function refresh() {
  setStatus("Đang kiểm tra…", "busy");
  try {
    state.st = await invoke("app_status");
    state.apps = await invoke("list_apps");
  } catch (e) {
    setStatus("Lỗi: " + e, "err");
    toast("Lỗi: " + e, 5000);
    return;
  }
  const { wine_installed, prefix_ready } = state.st;
  const ready = wine_installed && prefix_ready;
  setStatus(ready ? "Sẵn sàng" : (wine_installed ? "Chưa tạo ổ C:" : "Chưa cài Wine"), ready ? "ok" : "err");
  await updateSetup();
  renderDesktop();
  renderStartMenu();
  renderBackend();
}

// ---- Wine backend: Wine Staging <-> CrossOver + DXMT (with DirectX 11) -----------
const BACKEND_NAME = { staging: "Wine Staging", cx: "CrossOver + DXMT (DirectX 11)" };
async function renderBackend() {
  const b = await invoke("get_backend").catch(() => null);
  if (!b) return;
  $("#backend-label").textContent = "Bộ chạy: " + BACKEND_NAME[b.current];
  const btn = $("#btn-backend");
  const other = b.current === "cx" ? "staging" : "cx";
  btn.classList.toggle("hidden", !b.can_switch);
  btn.textContent = "Đổi sang " + (other === "cx" ? "CrossOver" : "Wine Staging");
  btn.onclick = async () => {
    try {
      await invoke("set_backend", { name: other });
      startMenu.classList.add("hidden");
      toast(`Đã đổi sang ${BACKEND_NAME[other]}. Mỗi bộ chạy có ổ C: ảo riêng.`, 6000);
      refresh();
    } catch (e) { toast(String(e), 7000); }
  };
}

let selected = null;
function makeIcon(name, html, opts = {}) {
  const el = document.createElement("div");
  el.className = "icon" + (opts.dim ? " dim" : "") + (opts.broken ? " broken" : "");
  el.innerHTML = `<div class="ico">${html}</div><div class="name"></div>`;
  el.querySelector(".name").textContent = name;
  el.onclick = (e) => {
    e.stopPropagation();
    if (selected) selected.classList.remove("sel");
    selected = el; el.classList.add("sel");
  };
  el.ondblclick = opts.onOpen;
  if (opts.app) el.oncontextmenu = (e) => { e.preventDefault(); e.stopPropagation(); showCtx(e, opts.app); };
  return el;
}

function renderDesktop() {
  iconsEl.innerHTML = "";
  const byKey = Object.fromEntries(state.apps.map((a) => [a.key, a]));
  const add = (el) => iconsEl.appendChild(el);

  add(makeIcon("My Computer", ICONS.computer, { onOpen: () => window.openFileManager() }));
  add(makeIcon("Recycle Bin", ICONS.bin, { onOpen: () => toast("Thùng rác trống") }));
  add(makeIcon("Ổ C:", ICONS.folder, { onOpen: () => window.openFileManager("C:\\") }));

  for (const a of state.apps) {
    if (a.key === "winefile") continue;
    add(makeIcon(a.name, glyph(a), { dim: !a.installed, broken: a.broken, onOpen: () => launch(a), app: a }));
  }
}

function renderStartMenu() {
  const list = $("#sm-list");
  list.innerHTML = "";
  const fmItem = document.createElement("div");
  fmItem.className = "sm-item";
  fmItem.innerHTML = `<span class="e">🖥</span><span>File Manager</span><small></small>`;
  fmItem.onclick = () => { startMenu.classList.add("hidden"); window.openFileManager(); };
  list.appendChild(fmItem);
  // Groups: "App của tôi" (installed apps, catalog, shortcuts) and "Công cụ Windows" (built-in).
  for (const [group, title] of [["mine", "App của tôi"], ["tools", "Công cụ Windows"]]) {
    const apps = state.apps.filter((a) => (a.group || "mine") === group);
    if (!apps.length) continue;
    const h = document.createElement("div");
    h.className = "sm-group";
    h.textContent = title;
    list.appendChild(h);
    for (const a of apps) {
      const it = document.createElement("div");
      it.className = "sm-item" + (a.broken ? " broken" : "");
      it.innerHTML = `<span class="e">${a.key === "winefile" ? ICONS.computer : appIcon(a.key)}</span><span></span><small>${a.broken ? "hỏng" : (a.installed ? "" : "cài")}</small>`;
      it.children[1].textContent = a.name;
      it.onclick = () => { startMenu.classList.add("hidden"); launch(a); };
      if (a.kind === "desktop" && a.path) it.oncontextmenu = (e) => { e.preventDefault(); e.stopPropagation(); showCtx(e, a); };
      list.appendChild(it);
    }
  }
}
initCleanButton({ toast, refresh });

// Taskbar: one button per open Windows window (real data from dock.rs).
function renderTasks(list) {
  tasksEl.innerHTML = "";
  for (const w of list) {
    const t = document.createElement("div");
    t.className = "task" + (w.minimized ? " min" : "");
    const label = document.createElement("span");
    label.textContent = w.title || w.exe || "Windows";
    t.title = w.exe ? `${w.title} — ${w.exe}` : w.title;
    t.appendChild(label);
    t.onclick = () => invoke("focus_window", { pid: w.pid, id: w.id }).catch(() => {});
    tasksEl.appendChild(t);
  }
}
listen("wine-windows", (e) => renderTasks(e.payload));
invoke("wine_windows").then(renderTasks).catch(() => {});

// Report the real desktop + taskbar size to dock.rs (so windows are placed correctly).
function reportViewport() {
  const tb = document.querySelector(".taskbar").getBoundingClientRect().height;
  invoke("set_viewport", { viewH: window.innerHeight, taskbarH: tb }).catch(() => {});
}
window.addEventListener("resize", reportViewport);
reportViewport();

// While the Start menu / a dialog / setup is open: tell dock.rs not to raise Windows windows
// over them. Watches the "hidden" class, so any new overlay only needs to be added to the list.
const overlays = ["#startmenu", "#quit", "#setup", "#ctxmenu", "#winlayer", "#import"].map((s) => document.querySelector(s));
let overlayOpen = null;
function syncOverlay() {
  const open = overlays.some((el) => !el.classList.contains("hidden"));
  if (open !== overlayOpen) {
    overlayOpen = open;
    invoke("set_overlay", { open }).catch(() => {});
  }
}
const mo = new MutationObserver(syncOverlay);
overlays.forEach((el) => mo.observe(el, { attributes: true, attributeFilter: ["class"] }));
syncOverlay();

// ---- run app --------------------------------------------------------------
async function launch(a, diag) {
  if (!a) return;
  if (!state.st?.prefix_ready) { toast("Hãy hoàn tất thiết lập trước."); setupPanel.classList.remove("hidden"); return; }
  try {
    if (a.installed) {
      toast(`Đang mở ${a.name}…`);
      await invoke("open_app", { target: a.launch, name: a.name, diag: diag || null, args: a.args || [], loose: !!a.loose });
    } else {
      setStatus(`Đang cài ${a.name}…`, "busy");
      toast(`Đang cài ${a.name}…`, 8000);
      await invoke("provision", { key: a.key });
      await refresh();
      toast(`Đã cài ${a.name}`);
    }
  } catch (e) {
    setStatus("Lỗi", "err");
    toast("Lỗi: " + e, 6000);
  }
}

// ---- Start menu + setup button -------------------------------------------
$("#btn-start").onclick = (e) => { e.stopPropagation(); startMenu.classList.toggle("hidden"); };
document.addEventListener("click", () => {
  startMenu.classList.add("hidden");
  if (selected) { selected.classList.remove("sel"); selected = null; }
});
startMenu.onclick = (e) => e.stopPropagation();
$("#btn-refresh").onclick = () => { startMenu.classList.add("hidden"); refresh(); };
$("#btn-setup-open").onclick = () => { startMenu.classList.add("hidden"); setupManual = true; setupDismissed = false; refresh(); };

refresh();

// ---- Quit: ask before closing Windows programs ------------------------------
// Step 1: a dialog in the middle of the screen (DBox on top, Windows windows temporarily not raised).
// Step 2: if some programs are still open (usually asking to save a file), hide the dialog so
//   the user can answer that program, and show a wait bar on the taskbar (always visible)
//   with "Buộc thoát" / "Huỷ". When no programs remain, DBox quits by itself.
const quitEl = $("#quit"), quitText = $("#quit-text"), quitOk = $("#quit-ok"), quitCancel = $("#quit-cancel");
const quitBar = $("#quitbar"), quitBarText = $("#quitbar-text");
let quitPoll = null;
function stopQuitPoll() { clearInterval(quitPoll); quitPoll = null; }
function waitingText(progs) { return `Đang chờ ${progs.join(", ")} đóng…`; }

function showQuit(progs) {
  if (!quitBar.classList.contains("hidden")) return; // already waiting in step 2
  quitText.textContent = `Đang chạy: ${progs.join(", ")}.\n\nTừng chương trình sẽ được yêu cầu tự đóng trước, để game và tài liệu kịp lưu.`;
  quitOk.textContent = "Thoát";
  quitOk.disabled = quitCancel.disabled = false;
  quitEl.classList.remove("hidden");
}
listen("quit-requested", (e) => showQuit(e.payload));
quitCancel.onclick = () => quitEl.classList.add("hidden");

function showWaiting(progs) {
  quitEl.classList.add("hidden");
  quitBarText.textContent = waitingText(progs);
  quitBar.classList.remove("hidden");
  tasksEl.classList.add("hidden");
  stopQuitPoll();
  quitPoll = setInterval(async () => {
    const now = await invoke("running_programs").catch(() => null);
    if (!now) return;
    if (now.length === 0) {
      stopQuitPoll();
      invoke("quit_all", { force: true }).catch(() => {});
    } else {
      quitBarText.textContent = waitingText(now);
    }
  }, 1000);
}
function hideWaiting() {
  stopQuitPoll();
  quitBar.classList.add("hidden");
  tasksEl.classList.remove("hidden");
}

quitOk.onclick = async () => {
  quitOk.disabled = quitCancel.disabled = true;
  quitOk.textContent = "Đang đóng…";
  try {
    const left = await invoke("quit_all", { force: false });
    if (left.length) showWaiting(left);
  } catch (err) {
    toast("Lỗi: " + err, 5000);
    quitEl.classList.add("hidden");
  }
};
$("#quitbar-force").onclick = () => {
  stopQuitPoll();
  quitBarText.textContent = "Đang tắt…";
  invoke("quit_all", { force: true }).catch((e) => toast("Lỗi: " + e, 5000));
};
$("#quitbar-cancel").onclick = hideWaiting;

// ---- Notices on the taskbar (always visible) ----------------------------------
const noticeEl = $("#notice"), noticeText = $("#notice-text"), noticeActs = $("#notice-actions");
let noticeKey = null; // what the visible notice belongs to (e.g. "run:3", "orphans")
function showNotice(key, text, actions) {
  noticeKey = key;
  noticeText.textContent = text;
  noticeEl.title = text;
  noticeActs.innerHTML = "";
  for (const [label, fn] of actions) {
    const b = document.createElement("button");
    b.className = "nbtn";
    b.textContent = label;
    b.onclick = fn;
    noticeActs.appendChild(b);
  }
  noticeEl.classList.remove("hidden");
}
function hideNotice(key) {
  if (!key || key === noticeKey) { noticeEl.classList.add("hidden"); noticeKey = null; }
}
$("#notice-close").onclick = () => hideNotice();

async function exportReport(runId) {
  toast("Đang tạo báo cáo lỗi…", 4000);
  try {
    const p = await invoke("export_report", { runId: runId ?? null });
    toast("Đã lưu báo cáo: " + p.split("/").pop() + " (trong Downloads)", 6000);
  } catch (e) { toast("Lỗi tạo báo cáo: " + e, 6000); }
}
$("#btn-report").onclick = () => { startMenu.classList.add("hidden"); exportReport(null); };

// ---- Report errors when an app crashes / fails to run / opens no window ----------------
// apprun.rs sends "app-run" whenever the state of a run changes.
const BAD = ["crashed", "failed", "no_window"];
// Main cause first, then notes about the .exe file (dx11, arch32).
const ORDER = ["broken_prefix", "missing_api", "missing_dll", "missing_mono", "load_fail", "crash", "exit_code", "no_window", "wine_diag", "dx11", "arch32"];
const HINTS = ["dx11", "arch32"];
function explain(r) {
  const fs = [...r.findings].sort((a, b) => ORDER.indexOf(a.kind) - ORDER.indexOf(b.kind));
  const main = fs.find((f) => !HINTS.includes(f.kind));
  const hint = fs.find((f) => HINTS.includes(f.kind));
  const head = r.state === "no_window" ? "chưa mở được" : r.state === "failed" ? "không chạy được" : "bị lỗi";
  let t = `${r.name} ${head}`;
  if (main) t += `: ${main.message}`;
  if (hint && r.state !== "no_window") t += ` Có thể do: ${hint.message}`;
  return t;
}
listen("app-run", (e) => {
  const r = e.payload;
  const key = "run:" + r.id;
  if (BAD.includes(r.state)) {
    showNotice(key, explain(r), [
      ["Xem log", () => invoke("open_log", { path: r.log_path }).catch((err) => toast("Lỗi: " + err, 5000))],
      ["Báo cáo", () => exportReport(r.id)],
    ]);
    invoke("ui_log", { level: "warn", msg: `thông báo: ${explain(r)}` }).catch(() => {});
  } else if (r.state === "running" || r.state === "exited") {
    // The run being reported is now fine (e.g. the window appeared late) or exited normally.
    hideNotice(key);
  }
  // App just exited (usually an installer): refresh the desktop to show the shortcuts it created.
  if (["exited", "crashed", "failed"].includes(r.state)) refresh();
});

// ---- Orphan Wine processes (wineserver is dead, app no longer responds) ------
listen("wine-orphans", (e) => {
  const list = e.payload;
  if (!list.length) { hideNotice("orphans"); return; }
  // Name only the user's apps; Wine system processes are merged.
  const SYS = ["services.exe", "winedevice.exe", "plugplay.exe", "svchost.exe", "explorer.exe", "rpcss.exe",
    "conhost.exe", "start.exe", "crashhelper.exe", "wineboot.exe", "winemenubuilder.exe"];
  const apps = [...new Set(list.map((o) => o.exe).filter((x) => !SYS.includes(x.toLowerCase())))];
  const who = apps.length ? apps.join(", ") : "Một số tiến trình nền của Wine";
  const leftoverOnly = list.every((o) => o.reason === "leftover");
  const msg = leftoverOnly
    ? `${who} vẫn chạy dù game đã thoát. Phải đóng chúng thì mới mở lại được game (nếu không, game báo đang chạy nhiều lần).`
    : `${who} không còn phản hồi (Wine đã dừng giữa chừng): cửa sổ còn đó nhưng không dùng được nữa.`;
  showNotice("orphans", msg, [
    ["Đóng chúng", async () => {
      const n = await invoke("kill_orphans", { pids: list.map((o) => o.pid) }).catch(() => 0);
      toast(`Đã đóng ${n} tiến trình.`);
      hideNotice("orphans");
    }],
  ]);
});

// ---- Right-click menu: open normally / diagnostic mode ------------------------
const ctx = $("#ctxmenu");
const DIAG = [["crash", "Crash / không mở được"], ["graphics", "Đồ hoạ (DirectX)"], ["sound", "Âm thanh"], ["network", "Mạng"]];
function showCtx(e, a) {
  ctx.innerHTML = "";
  const item = (label, fn, cls = "ctx-item") => {
    const d = document.createElement("div");
    d.className = cls; d.textContent = label;
    if (fn) d.onclick = () => { ctx.classList.add("hidden"); fn(); };
    ctx.appendChild(d);
  };
  item(a.installed ? "Mở" : "Cài đặt", () => launch(a));
  if (a.installed) {
    item("", null, "ctx-sep");
    item("Mở ở chế độ chẩn đoán (ghi log chi tiết):", null, "ctx-head");
    for (const [k, label] of DIAG) item("   " + label, () => launch(a, k));
  }
  addIconMenuItems(ctx, a, { toast, refresh });
  ctx.style.left = Math.min(e.clientX, window.innerWidth - 250) + "px";
  ctx.style.top = Math.min(e.clientY, window.innerHeight - 330) + "px";
  ctx.classList.remove("hidden");
}
document.addEventListener("click", () => ctx.classList.add("hidden"));

// ---- JavaScript errors in the UI -> DBox log ------------------------------
window.addEventListener("error", (e) => {
  invoke("ui_log", { level: "error", msg: `${e.message} @ ${e.filename}:${e.lineno}:${e.colno}` }).catch(() => {});
});
window.addEventListener("unhandledrejection", (e) => {
  invoke("ui_log", { level: "error", msg: `promise: ${e.reason}` }).catch(() => {});
});

// ---- Drop a file onto DBox: copy into the virtual C: drive, then install/run -------------
// importplan.rs classifies, a confirmation dialog appears before copy/run (see import-dialog.js).
const dropzone = $("#dropzone");
getCurrentWebview().onDragDropEvent((e) => {
  const t = e.payload.type;
  if (t === "enter" || t === "over") { dropzone.classList.remove("hidden"); return; }
  dropzone.classList.add("hidden");
  if (t === "drop" && e.payload.paths?.length) handleDrop(e.payload.paths);
});
listen("debug-drop", (e) => handleDrop(e.payload)); // dev build only (DBOX_AUTODROP)

// The confirmation dialog is in import-dialog.js; here we only check that setup is complete.
setupImportDialog({ refresh: () => refresh(), ready: () => {
  if (state.st?.prefix_ready) return true;
  toast("Hãy hoàn tất thiết lập trước.");
  return false;
} });
function handleDrop(paths) { return startImport(paths); }
$("#btn-open-file").onclick = () => { startMenu.classList.add("hidden"); pickAndImport(); };
