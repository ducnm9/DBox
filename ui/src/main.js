import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";

const $ = (s) => document.querySelector(s);
const iconsEl = $("#icons");
const tasksEl = $("#tasks");
const statusEl = $("#status");
const setupPanel = $("#setup");
const setupLog = $("#setup-log");
const startMenu = $("#startmenu");
const toastEl = $("#toast");

let state = { st: null, apps: [] };

// ---- tiện ích -------------------------------------------------------------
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
const SVG = {
  computer: `<svg viewBox="0 0 48 48"><rect x="5" y="6" width="38" height="26" rx="3" fill="#cfd8e6" stroke="#8795ad"/><rect x="8" y="9" width="32" height="20" fill="#3b82f6"/><rect x="8" y="9" width="32" height="9" fill="#93c5fd" opacity=".6"/><rect x="19" y="33" width="10" height="5" fill="#9aa8c0"/><rect x="13" y="38" width="22" height="3" rx="1.5" fill="#b4c0d4"/></svg>`,
  bin: `<svg viewBox="0 0 48 48"><path d="M12 14h24l-2 28H14z" fill="#dfe6f0" stroke="#8795ad"/><rect x="9" y="9" width="30" height="5" rx="2" fill="#c3cddc" stroke="#8795ad"/><path d="M19 9V6h10v3" fill="none" stroke="#8795ad"/><g stroke="#8795ad"><path d="M19 18v20M24 18v20M29 18v20"/></g></svg>`,
  folder: `<svg viewBox="0 0 48 48"><path d="M4 12h16l4 4h20v24H4z" fill="#f5c542" stroke="#c99a1a"/></svg>`,
};
const EMOJI = {
  notepad: "📝", wordpad: "📄", control: "⚙️", wineconsole: "⌨️", taskmgr: "📊", regedit: "🔧",
  firefox: "🦊", "7zip": "🗜", notepadpp: "➕", unikey: "🇻🇳",
};
const glyph = (a) => {
  if (a.key === "winefile") return SVG.computer;
  if (a.kind === "desktop") return a.icon === "folder" ? SVG.folder : (a.icon === "lnk" ? "🎮" : "📦");
  return EMOJI[a.key] || "🪟";
};

// ---- trạng thái + vẽ desktop ---------------------------------------------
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
  if (!ready) setupPanel.classList.remove("hidden");
  else setupPanel.classList.add("hidden");
  renderDesktop();
  renderStartMenu();
  renderBackend();
}

// ---- Bộ chạy Wine: Wine Staging <-> CrossOver + DXMT (có DirectX 11) -----------
const BACKEND_NAME = { staging: "Wine Staging", cx: "CrossOver + DXMT (DirectX 11)" };
async function renderBackend() {
  const b = await invoke("get_backend").catch(() => null);
  if (!b) return;
  $("#backend-label").textContent = "Bộ chạy: " + BACKEND_NAME[b.current];
  const btn = $("#btn-backend");
  const other = b.current === "cx" ? "staging" : "cx";
  btn.classList.toggle("hidden", !b.cx_available);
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
  el.className = "icon" + (opts.dim ? " dim" : "");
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

  const fm = byKey["winefile"];
  add(makeIcon("My Computer", SVG.computer, { onOpen: () => launch(fm) }));
  add(makeIcon("Recycle Bin", SVG.bin, { onOpen: () => toast("Thùng rác trống") }));
  add(makeIcon("Ổ C:", SVG.folder, { onOpen: () => invoke("open_c_drive").catch((e) => toast("Lỗi: " + e)) }));

  for (const a of state.apps) {
    if (a.key === "winefile") continue;
    add(makeIcon(a.name, glyph(a), { dim: !a.installed, onOpen: () => launch(a), app: a }));
  }
}

function renderStartMenu() {
  const list = $("#sm-list");
  list.innerHTML = "";
  for (const a of state.apps) {
    const it = document.createElement("div");
    it.className = "sm-item";
    it.innerHTML = `<span class="e">${a.key === "winefile" ? "🖥" : (EMOJI[a.key] || "🪟")}</span><span></span><small>${a.installed ? "" : "cài"}</small>`;
    it.children[1].textContent = a.name;
    it.onclick = () => { startMenu.classList.add("hidden"); launch(a); };
    list.appendChild(it);
  }
}

// Taskbar: một nút cho mỗi cửa sổ Windows đang mở (dữ liệu thật từ dock.rs).
function renderTasks(list) {
  tasksEl.innerHTML = "";
  for (const w of list) {
    const t = document.createElement("div");
    t.className = "task" + (w.minimized ? " min" : "");
    const label = document.createElement("span");
    label.textContent = w.title || w.exe || "Windows";
    t.title = w.exe ? `${w.title} — ${w.exe}` : w.title;
    t.appendChild(label);
    t.onclick = () => invoke("focus_window", { pid: w.pid, title: w.title }).catch(() => {});
    tasksEl.appendChild(t);
  }
}
listen("wine-windows", (e) => renderTasks(e.payload));
invoke("wine_windows").then(renderTasks).catch(() => {});

// Báo kích thước thật của desktop + taskbar cho dock.rs (để đặt cửa sổ đúng chỗ).
function reportViewport() {
  const tb = document.querySelector(".taskbar").getBoundingClientRect().height;
  invoke("set_viewport", { viewH: window.innerHeight, taskbarH: tb }).catch(() => {});
}
window.addEventListener("resize", reportViewport);
reportViewport();

// Khi đang mở Start menu / hộp thoại / thiết lập: báo dock.rs đừng nâng cửa sổ Windows
// lên che chúng. Theo dõi class "hidden" nên mọi lớp phủ mới chỉ cần thêm vào danh sách.
const overlays = ["#startmenu", "#quit", "#setup", "#ctxmenu"].map((s) => document.querySelector(s));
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

// ---- chạy app -------------------------------------------------------------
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

// ---- Start menu + nút thiết lập ------------------------------------------
$("#btn-start").onclick = (e) => { e.stopPropagation(); startMenu.classList.toggle("hidden"); };
document.addEventListener("click", () => {
  startMenu.classList.add("hidden");
  if (selected) { selected.classList.remove("sel"); selected = null; }
});
startMenu.onclick = (e) => e.stopPropagation();
$("#btn-refresh").onclick = () => { startMenu.classList.add("hidden"); refresh(); };
$("#btn-setup-open").onclick = () => { startMenu.classList.add("hidden"); setupPanel.classList.remove("hidden"); };

$("#btn-setup").onclick = async () => {
  logLine("Bắt đầu cài Wine…");
  try { await invoke("setup_wine"); logLine("Đã chạy nền. Xong thì mở Start → Làm mới."); }
  catch (e) { logLine("Lỗi: " + e); }
};
$("#btn-prefix").onclick = async () => {
  logLine("Tạo ổ C: ảo…");
  try { logLine(await invoke("create_prefix")); await refresh(); }
  catch (e) { logLine("Lỗi: " + e); }
};
$("#btn-provision").onclick = async () => {
  logLine("Cài app mặc định…");
  try { logLine(await invoke("provision", { key: "default" })); await refresh(); }
  catch (e) { logLine("Lỗi: " + e); }
};

refresh();

// Quyền Accessibility: cần để gắn cửa sổ app Windows vào bên trong DBox.
invoke("dock_trusted", { prompt: true }).then((ok) => {
  if (!ok) {
    toast("Cấp quyền Accessibility cho DBox (Cài đặt hệ thống → Quyền riêng tư & Bảo mật), rồi mở lại DBox.", 9000);
  }
}).catch(() => {});

// ---- Thoát: hỏi trước khi đóng các chương trình Windows ---------------------
// Bước 1: hộp thoại giữa màn hình (DBox nằm trên, cửa sổ Windows tạm không nổi lên).
// Bước 2: nếu còn chương trình chưa đóng (thường đang hỏi lưu file), ẩn hộp thoại để
//   người dùng trả lời chương trình đó, và hiện thanh chờ trên taskbar (luôn thấy được)
//   với "Buộc thoát" / "Huỷ". Hết chương trình thì DBox tự thoát.
const quitEl = $("#quit"), quitText = $("#quit-text"), quitOk = $("#quit-ok"), quitCancel = $("#quit-cancel");
const quitBar = $("#quitbar"), quitBarText = $("#quitbar-text");
let quitPoll = null;
function stopQuitPoll() { clearInterval(quitPoll); quitPoll = null; }
function waitingText(progs) { return `Đang chờ ${progs.join(", ")} đóng…`; }

function showQuit(progs) {
  if (!quitBar.classList.contains("hidden")) return; // đang chờ ở bước 2 rồi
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

// ---- Thông báo trên taskbar (luôn thấy được) ----------------------------------
const noticeEl = $("#notice"), noticeText = $("#notice-text"), noticeActs = $("#notice-actions");
let noticeKey = null; // thông báo đang hiện thuộc về cái gì (vd "run:3", "orphans")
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

// ---- Báo lỗi khi app crash / không chạy được / không mở cửa sổ ----------------
// apprun.rs gửi "app-run" mỗi khi trạng thái một lần chạy đổi.
const BAD = ["crashed", "failed", "no_window"];
// Nguyên nhân chính trước, lưu ý về file .exe (dx11, arch32) sau.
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
    // Lần chạy đang báo đã ổn (vd cửa sổ ra muộn) hoặc thoát bình thường.
    hideNotice(key);
  }
  // App vừa thoát (thường là trình cài đặt): làm mới desktop để hiện shortcut nó tạo.
  if (["exited", "crashed", "failed"].includes(r.state)) refresh();
});

// ---- Tiến trình Wine mồ côi (wineserver đã chết, app không còn phản hồi) ------
listen("wine-orphans", (e) => {
  const list = e.payload;
  if (!list.length) { hideNotice("orphans"); return; }
  // Chỉ nêu tên app của người dùng; tiến trình hệ thống của Wine gộp lại.
  const SYS = ["services.exe", "winedevice.exe", "plugplay.exe", "svchost.exe", "explorer.exe", "rpcss.exe",
    "conhost.exe", "start.exe", "crashhelper.exe", "wineboot.exe", "winemenubuilder.exe"];
  const apps = [...new Set(list.map((o) => o.exe).filter((x) => !SYS.includes(x.toLowerCase())))];
  const who = apps.length ? apps.join(", ") : "Một số tiến trình nền của Wine";
  showNotice("orphans", `${who} không còn phản hồi (Wine đã dừng giữa chừng): cửa sổ còn đó nhưng không dùng được nữa.`, [
    ["Đóng chúng", async () => {
      const n = await invoke("kill_orphans", { pids: list.map((o) => o.pid) }).catch(() => 0);
      toast(`Đã đóng ${n} tiến trình.`);
      hideNotice("orphans");
    }],
  ]);
});

// ---- Menu chuột phải: mở bình thường / chế độ chẩn đoán ------------------------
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
  ctx.style.left = Math.min(e.clientX, window.innerWidth - 250) + "px";
  ctx.style.top = Math.min(e.clientY, window.innerHeight - 200) + "px";
  ctx.classList.remove("hidden");
}
document.addEventListener("click", () => ctx.classList.add("hidden"));

// ---- Lỗi JavaScript của giao diện -> log của DBox ------------------------------
window.addEventListener("error", (e) => {
  invoke("ui_log", { level: "error", msg: `${e.message} @ ${e.filename}:${e.lineno}:${e.colno}` }).catch(() => {});
});
window.addEventListener("unhandledrejection", (e) => {
  invoke("ui_log", { level: "error", msg: `promise: ${e.reason}` }).catch(() => {});
});

// ---- Thả file vào DBox: chép vào ổ C: ảo rồi cài/chạy -------------------------
// importer.rs quyết định: file cài -> Downloads\DBox rồi chạy; .exe thường -> Desktop rồi chạy;
// .zip -> giải nén; thư mục -> Desktop (có file cài thì chạy).
const dropzone = $("#dropzone");
getCurrentWebview().onDragDropEvent((e) => {
  const t = e.payload.type;
  if (t === "enter" || t === "over") { dropzone.classList.remove("hidden"); return; }
  dropzone.classList.add("hidden");
  if (t === "drop" && e.payload.paths?.length) handleDrop(e.payload.paths);
});
listen("debug-drop", (e) => handleDrop(e.payload)); // chỉ bản dev (DBOX_AUTODROP)

async function handleDrop(paths) {
  if (!state.st?.prefix_ready) { toast("Hãy hoàn tất thiết lập trước."); return; }
  invoke("ui_log", { level: "info", msg: `thả ${paths.length} mục: ${paths.join(" | ")}` }).catch(() => {});
  toast(`Đang chép ${paths.length} mục vào ổ C: ảo…`, 4000);
  let results;
  try { results = await invoke("import_drop", { paths }); }
  catch (err) { toast("Lỗi: " + err, 6000); return; }
  await refresh(); // icon mới (app, thư mục) hiện ngay trên desktop
  for (const r of results) {
    if (r.Err) { toast("Không nhập được: " + r.Err, 7000); continue; }
    const it = r.Ok;
    if (!it.launch) { toast(it.message, 5000); continue; }
    toast(`${it.message}: ${it.launch.name}`, 4000);
    invoke("open_app", { target: it.launch.target, name: it.launch.name, args: it.launch.args, loose: it.launch.loose })
      .catch((err) => toast("Lỗi: " + err, 6000));
  }
}
