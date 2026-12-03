import { invoke } from "@tauri-apps/api/core";

const $ = (s) => document.querySelector(s);
const statusEl = $("#status");
const gridEl = $("#grid");
const setupPanel = $("#setup");
const setupLog = $("#setup-log");

function setStatus(text, kind) {
  statusEl.textContent = text;
  statusEl.className = "status status--" + (kind || "busy");
}

function logLine(text) {
  setupLog.classList.remove("hidden");
  setupLog.textContent += text + "\n";
  setupLog.scrollTop = setupLog.scrollHeight;
}

// Icon đơn giản theo key (emoji, chưa cần asset).
const ICONS = {
  Notepad: "📝", WordPad: "📄", "File Manager": "🗂", "Control Panel": "⚙️",
  "Command Prompt": "⌨️", "Task Manager": "📊", Registry: "🔧",
  firefox: "🦊", "7zip": "🗜", notepadpp: "➕", unikey: "🇻🇳",
};
const iconFor = (name, key) => ICONS[key] || ICONS[name] || "🪟";

async function refresh() {
  setStatus("Đang kiểm tra…", "busy");
  let st;
  try {
    st = await invoke("app_status");
  } catch (e) {
    setStatus("Lỗi: " + e, "err");
    return;
  }

  if (!st.wine_installed) {
    setStatus("Chưa cài Wine", "err");
    setupPanel.classList.remove("hidden");
  } else if (!st.prefix_ready) {
    setStatus("Chưa tạo ổ C:", "busy");
    setupPanel.classList.remove("hidden");
  } else {
    setStatus("Sẵn sàng", "ok");
    setupPanel.classList.add("hidden");
  }

  await renderLibrary(st);
}

async function renderLibrary(st) {
  gridEl.innerHTML = "";
  let apps = [];
  try {
    apps = await invoke("list_apps");
  } catch (e) {
    gridEl.innerHTML = `<p class="muted">Không đọc được danh sách app: ${e}</p>`;
    return;
  }
  for (const a of apps) {
    const tile = document.createElement("div");
    tile.className = "tile" + (a.installed ? "" : " tile--install");
    tile.innerHTML = `
      <div class="ico">${iconFor(a.name, a.key)}</div>
      <div class="name">${a.name}</div>
      <div class="badge">${a.installed ? (a.kind === "builtin" ? "built-in" : "đã cài") : "cài"}</div>`;
    tile.onclick = () => onTileClick(a, st);
    gridEl.appendChild(tile);
  }
}

async function onTileClick(a, st) {
  if (!st.prefix_ready) {
    alert("Hãy hoàn tất thiết lập (cài Wine + tạo ổ C:) trước.");
    return;
  }
  try {
    if (a.installed) {
      setStatus(`Đang mở ${a.name}…`, "busy");
      await invoke("open_app", { target: a.launch });
      setStatus("Sẵn sàng", "ok");
    } else {
      setStatus(`Đang cài ${a.name}…`, "busy");
      await invoke("provision", { key: a.key });
      await refresh();
    }
  } catch (e) {
    setStatus("Lỗi: " + e, "err");
  }
}

// --- Nút thiết lập ---
$("#btn-setup").onclick = async () => {
  logLine("Bắt đầu cài Wine (có thể 10–30 phút)…");
  try {
    await invoke("setup_wine");
    logLine("Đã khởi chạy cài đặt nền. Theo dõi log/ hoặc bấm ↻ để kiểm tra.");
  } catch (e) { logLine("Lỗi: " + e); }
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
$("#btn-desktop").onclick = async () => {
  try { await invoke("open_desktop"); } catch (e) { setStatus("Lỗi: " + e, "err"); }
};
$("#btn-refresh").onclick = refresh;

refresh();
