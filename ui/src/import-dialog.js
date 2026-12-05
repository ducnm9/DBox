// "Nhập vào DBox" dialog: shows the plan (importplan.rs) before copy/install/run, lets the user change
// the action or cancel, tracks progress, and keeps errors in the dialog instead of a fleeting toast.
// main.js only needs: setupImportDialog({ refresh, ready }) and to call startImport(paths) / pickAndImport().
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import "./import-dialog.css";

const KIND = {
  installer: "Trình cài đặt", app: "Ứng dụng", msi: "Gói .msi", zip: "Tệp nén .zip",
  folder: "Thư mục", script: "Script .bat/.cmd", unsupported: "Không hỗ trợ",
};
const ACTION = { install: "Cài đặt", run: "Chạy", desktop: "Thêm vào desktop", extract: "Giải nén" };

export function fmtSize(n) {
  if (n < 1024) return `${n} B`;
  const u = ["KB", "MB", "GB", "TB"];
  let i = -1;
  do { n /= 1024; i++; } while (n >= 1024 && i < u.length - 1);
  return `${n >= 100 ? n.toFixed(0) : n.toFixed(1)} ${u[i]}`;
}

function el(tag, cls, text) {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text != null) e.textContent = text;
  return e;
}

// Overlay created when the module loads, so main.js can add it to the `overlays` list (do not raise Wine windows
// over the dialog).
const root = el("div", "modal hidden");
root.id = "import";
const dlg = el("div", "dialog imp-dialog");
root.appendChild(dlg);
(document.querySelector("#quit")?.parentNode || document.body).appendChild(root);

let hooks = { refresh: async () => {}, ready: () => true };
let plan = null;
let phase = "idle"; // idle | review | running | done
let prog = { index: 0, total: 0, name: "", done: 0, bytes: 0 };

export function setupImportDialog(h) { hooks = { ...hooks, ...h }; }

function close() { root.classList.add("hidden"); phase = "idle"; plan = null; }

function warnScript(paths) {
  return paths.some((p) => /\.(bat|cmd)$/i.test(p));
}

/** Opens the dialog for the given paths (drag-and-drop or "Mở file…"). */
export async function startImport(paths) {
  if (!paths?.length) return;
  if (!hooks.ready()) return;
  if (phase === "running") return;
  try {
    plan = await invoke("import_plan", { paths });
  } catch (e) {
    plan = { items: [], dropped: 0, max: 20, fatal: String(e) };
  }
  invoke("ui_log", { level: "info", msg: `nhập ${paths.length} mục${warnScript(paths) ? " (có .bat/.cmd)" : ""}` }).catch(() => {});
  phase = "review";
  render();
  root.classList.remove("hidden");
}

/** "Mở file…": pick a file with the system dialog, then follow the same flow as drag-and-drop. */
export async function pickAndImport() {
  let paths = [];
  try { paths = await invoke("import_pick"); } catch { /* cancelled */ }
  if (paths.length) await startImport(paths);
}

function title(text) { return el("div", "dlg-title", text); }

function itemRow(it, mode, result) {
  const li = el("li", "imp-item");
  const skip = it.skip;
  if (mode === "review" && skip) li.classList.add("imp-item--skip");
  if (it.error || result?.state === "error") li.classList.add("imp-item--bad");
  if (result?.state === "ok") li.classList.add("imp-item--ok");

  const cb = el("input");
  cb.type = "checkbox";
  cb.checked = !skip;
  cb.disabled = mode !== "review" || !it.options.length;
  cb.onchange = () => { it.skip = !cb.checked; render(); };
  const name = el("div", "imp-name", it.name);
  name.title = it.source;

  let right;
  if (mode === "review" && it.options.length > 1) {
    right = el("select", "imp-sel");
    for (const o of it.options) {
      const op = el("option", null, ACTION[o] || o);
      op.value = o;
      op.selected = o === it.action;
      right.appendChild(op);
    }
    right.onchange = () => { it.action = right.value; render(); };
  } else if (mode === "result") {
    right = el("span", null, { ok: "✓ Xong", error: "✕ Lỗi", cancelled: "Đã huỷ", skipped: "Bỏ qua" }[result?.state] || "");
  } else {
    right = el("span", null, it.options.length ? ACTION[it.action] : "");
  }
  li.append(cb, name, right);

  const idx = Math.max(0, it.options.indexOf(it.action));
  const dest = it.options.length ? ` → ${it.dests[idx]}` : "";
  li.appendChild(el("div", "imp-meta", `${KIND[it.kind] || it.kind} · ${fmtSize(it.size)}${dest}`));
  if (it.warning) li.appendChild(el("div", "imp-warn", "⚠ " + it.warning));
  const err = it.error || result?.error;
  if (err) li.appendChild(el("div", "imp-err", err));
  return li;
}

function btn(text, cls, fn) {
  const b = el("button", "dbtn" + (cls ? " " + cls : ""), text);
  b.onclick = fn;
  return b;
}

function render(results) {
  dlg.replaceChildren();
  if (plan.fatal) {
    dlg.append(title("Không lập được kế hoạch nhập"), el("div", "imp-err", plan.fatal));
    const bt = el("div", "dlg-btns");
    bt.append(btn("Đóng", "", close));
    dlg.append(bt);
    return;
  }
  const mode = results ? "result" : phase === "running" ? "running" : "review";
  const active = plan.items.filter((i) => !i.skip);

  if (mode === "running") {
    dlg.append(title("Đang nhập vào DBox…"));
    const pct = prog.bytes > 0 ? Math.min(100, Math.round((prog.done / prog.bytes) * 100)) : 0;
    const p = el("div", "imp-prog");
    p.append(el("div", null, `(${Math.min(prog.index + 1, prog.total)}/${prog.total}) ${prog.name}` + (prog.bytes ? ` · ${fmtSize(prog.done)} / ${fmtSize(prog.bytes)}` : "")));
    const track = el("div", "progress");
    const bar = el("div", "bar");
    bar.style.width = pct + "%";
    if (!pct) bar.classList.add("indet");
    track.append(bar);
    p.append(track);
    dlg.append(p);
    const bt = el("div", "dlg-btns");
    const c = btn("Huỷ", "dbtn--danger", () => { c.disabled = true; c.textContent = "Đang huỷ…"; invoke("import_cancel").catch(() => {}); });
    bt.append(c);
    dlg.append(bt);
    return;
  }

  dlg.append(title(mode === "result" ? "Kết quả nhập" : "Nhập vào DBox"));
  const ul = el("ul", "imp-list");
  plan.items.forEach((it, i) => ul.appendChild(itemRow(it, mode, results?.[i])));
  dlg.append(ul);
  if (plan.dropped > 0) {
    dlg.append(el("div", "imp-note", `Chỉ nhập tối đa ${plan.max} mục mỗi lần. ${plan.dropped} mục còn lại chưa được đưa vào, hãy nhập lại sau.`));
  }
  const bt = el("div", "dlg-btns");
  if (mode === "result") {
    bt.append(btn("Đóng", "dbtn--primary", close));
  } else {
    bt.append(btn("Huỷ", "", close));
    const go = btn(active.length ? `Nhập ${active.length} mục` : "Nhập", "dbtn--primary", execute);
    go.disabled = !active.length;
    bt.append(go);
  }
  dlg.append(bt);
}

async function openLaunch(l) {
  // Zip/folder with several .exe: open with DBox's File Manager if available, otherwise winefile as before.
  if (l.target === "winefile" && typeof window.openFileManager === "function") {
    return window.openFileManager(l.args[0]);
  }
  return invoke("open_app", { target: l.target, name: l.name, args: l.args, loose: l.loose });
}

async function execute() {
  phase = "running";
  prog = { index: 0, total: plan.items.filter((i) => !i.skip).length, name: "", done: 0, bytes: 0 };
  render();
  let results;
  try {
    results = await invoke("import_execute", { plan });
  } catch (e) {
    phase = "done";
    plan.items.forEach((it) => { it.skip = true; });
    plan.fatal = String(e);
    render();
    return;
  }
  phase = "done";
  await hooks.refresh(); // new icons (app, folder) show up on the desktop right away
  for (const r of results) {
    if (r.state !== "ok" || !r.imported?.launch) continue;
    try { await openLaunch(r.imported.launch); }
    catch (e) { r.state = "error"; r.error = `Đã chép nhưng không mở được: ${e}`; }
  }
  // Every item done with no errors: close. On errors/cancel: keep it open so the user can read them.
  const bad = results.some((r) => r.state === "error" || r.state === "cancelled") || plan.dropped > 0;
  if (!bad) { close(); return; }
  render(results);
}

listen("import-progress", (e) => {
  if (phase !== "running") return;
  const p = e.payload;
  prog = { index: p.index, total: p.total, name: p.name, done: p.done, bytes: p.bytes };
  render();
});

document.addEventListener("keydown", (e) => {
  if (e.key === "Escape" && (phase === "review" || phase === "done")) close();
});
