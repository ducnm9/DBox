import { invoke } from "@tauri-apps/api/core";

const $ = (s) => document.querySelector(s);
const iconsEl = $("#icons");
const tasksEl = $("#tasks");
const statusEl = $("#status");
const setupPanel = $("#setup");
const setupLog = $("#setup-log");
const startMenu = $("#startmenu");
const toastEl = $("#toast");

let state = { st: null, apps: [] };
const running = new Map(); // tên -> thời điểm mở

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
  notepad: "📝", wordpad: "📄", control: "⚙️", cmd: "⌨️", taskmgr: "📊", regedit: "🔧",
  firefox: "🦊", "7zip": "🗜", notepadpp: "➕", unikey: "🇻🇳",
};
const glyph = (a) => a.key === "winefile" ? SVG.computer : (EMOJI[a.key] || "🪟");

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
    add(makeIcon(a.name, glyph(a), { dim: !a.installed, onOpen: () => launch(a) }));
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

function renderTasks() {
  tasksEl.innerHTML = "";
  for (const name of running.keys()) {
    const t = document.createElement("div");
    t.className = "task";
    t.textContent = name;
    tasksEl.appendChild(t);
  }
}

// ---- chạy app -------------------------------------------------------------
async function launch(a) {
  if (!a) return;
  if (!state.st?.prefix_ready) { toast("Hãy hoàn tất thiết lập trước."); setupPanel.classList.remove("hidden"); return; }
  try {
    if (a.installed) {
      toast(`Đang mở ${a.name}…`);
      await invoke("open_app", { target: a.launch });
      running.set(a.name, Date.now()); renderTasks();
      setTimeout(() => { running.delete(a.name); renderTasks(); }, 20000);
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
