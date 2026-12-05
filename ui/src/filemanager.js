// In-app File Manager: browse the virtual C: drive via list_dir (Rust, fs_browse.rs), without starting Wine.
// Use from elsewhere: window.openFileManager("C:\\users\\...")  (no argument = root of C:).
// Large lists (System32) are rendered virtualized: DOM is created only for the visible rows.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { createWindow } from "./window.js";
import "./filemanager.css";

const ROW_H = 28, CELL_W = 104, CELL_H = 96, BUFFER = 6;
const ICON = { folder: "📁", exe: "🪟", lnk: "🔗", zip: "🗜", img: "🖼", dll: "🧩", file: "📄" };
const KIND_VI = { folder: "Thư mục", exe: "Ứng dụng", lnk: "Lối tắt", zip: "Tệp nén ZIP", img: "Hình ảnh", dll: "Thư viện hệ thống" };
const ROOT = "C:\\";

const kindLabel = (e) => KIND_VI[e.kind] || (e.ext ? `Tệp ${e.ext.toUpperCase()}` : "Tệp");
function fmtSize(n) {
  if (n < 1024) return n + " B";
  const u = ["KB", "MB", "GB", "TB"];
  let i = -1;
  do { n /= 1024; i++; } while (n >= 1024 && i < u.length - 1);
  return (n < 10 ? n.toFixed(1) : Math.round(n)) + " " + u[i];
}
function fmtDate(s) {
  if (!s) return "";
  const d = new Date(s * 1000), p = (n) => String(n).padStart(2, "0");
  return `${p(d.getDate())}/${p(d.getMonth() + 1)}/${d.getFullYear()} ${p(d.getHours())}:${p(d.getMinutes())}`;
}
const parentOf = (p) => {
  const i = p.lastIndexOf("\\");
  return i <= 2 ? ROOT : p.slice(0, i);
};
const same = (a, b) => a.toLowerCase() === b.toLowerCase();
function el(tag, cls, text) {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text != null) e.textContent = text;
  return e;
}

let current = null; // the open File Manager (only one window)

export function openFileManager(winPath) {
  if (current) {
    current.win.focus();
    current.go(winPath || current.path);
    return;
  }
  current = buildFileManager();
  current.go(winPath || ROOT);
}

function buildFileManager() {
  const win = createWindow({
    title: "File Manager", icon: "🖥", width: 920, height: 580,
    onClose: () => { current = null; },
  });
  const root = el("div", "fm");
  win.body.appendChild(root);
  root.tabIndex = 0;
  root.innerHTML = `
    <div class="fm-tools">
      <button class="fm-tb" data-a="back" title="Lùi (Alt+←)">←</button>
      <button class="fm-tb" data-a="fwd" title="Tiến (Alt+→)">→</button>
      <button class="fm-tb" data-a="up" title="Lên một cấp (Backspace)">↑</button>
      <div class="fm-crumbs"></div>
      <input class="fm-search" type="search" placeholder="Tìm trong thư mục" />
      <button class="fm-tb" data-a="hidden" title="Hiện mục ẩn/hệ thống">👁</button>
      <button class="fm-tb" data-a="view" title="Đổi giữa danh sách và lưới">▦</button>
    </div>
    <div class="fm-main">
      <aside class="fm-side"></aside>
      <div class="fm-pane">
        <div class="fm-head"></div>
        <div class="fm-scroll"><div class="fm-spacer"></div><div class="fm-empty hidden"></div></div>
      </div>
    </div>
    <div class="fm-status"><span class="fm-st-l"></span><span class="fm-st-r"></span></div>
    <div class="fm-ctx hidden"></div>
    <div class="fm-dlg hidden"></div>`;
  const $ = (s) => root.querySelector(s);
  const crumbsEl = $(".fm-crumbs"), sideEl = $(".fm-side"), headEl = $(".fm-head");
  const scrollEl = $(".fm-scroll"), spacer = $(".fm-spacer"), emptyEl = $(".fm-empty");
  const stL = $(".fm-st-l"), stR = $(".fm-st-r"), ctxEl = $(".fm-ctx"), dlgEl = $(".fm-dlg");
  const searchEl = $(".fm-search");

  const S = {
    win, path: ROOT, hist: [], idx: -1, all: [], rows: [], sel: new Set(), anchor: -1,
    sort: { key: "name", dir: 1 }, view: "list", showHidden: false, filter: "", info: null, user: "user", err: "",
    go, token: 0,
  };

  // ---- navigation ---------------------------------------------------------
  async function go(p, { push = true, keepSel = null } = {}) {
    const my = ++S.token;
    let list;
    try {
      list = await invoke("list_dir", { winPath: p });
    } catch (e) {
      if (my !== S.token) return;
      flash("Không mở được: " + e);
      if (!S.hist.length) { S.all = []; S.err = String(e); S.path = p; refresh(); }
      return;
    }
    if (my !== S.token) return;
    if (push) {
      S.hist = S.hist.slice(0, S.idx + 1);
      if (!S.hist.length || !same(S.hist[S.hist.length - 1], p)) S.hist.push(p);
      S.idx = S.hist.length - 1;
    }
    S.path = p; S.all = list; S.err = "";
    S.sel = new Set(keepSel ? [keepSel] : []); S.anchor = -1;
    searchEl.value = ""; S.filter = "";
    scrollEl.scrollTop = 0;
    refresh();
    win.setTitle(p === ROOT ? "File Manager — Ổ C:" : "File Manager — " + p.split("\\").pop());
  }
  const back = () => { if (S.idx > 0) { S.idx--; go(S.hist[S.idx], { push: false }); } };
  const fwd = () => { if (S.idx < S.hist.length - 1) { S.idx++; go(S.hist[S.idx], { push: false }); } };
  const up = () => { if (S.path !== ROOT) go(parentOf(S.path), { keepSel: S.path }); };
  const reload = () => go(S.path, { push: false });

  function flash(t) {
    stL.textContent = t;
    clearTimeout(flash.t);
    flash.t = setTimeout(updateStatus, 4000);
  }

  // ---- displayed data -----------------------------------------------------
  function computeRows() {
    const f = S.filter.trim().toLowerCase();
    let r = S.all.filter((e) => (S.showHidden || !e.system) && (!f || e.name.toLowerCase().includes(f)));
    const { key, dir } = S.sort;
    const cmp = {
      name: (a, b) => a.name.localeCompare(b.name, "vi", { sensitivity: "base", numeric: true }),
      mtime: (a, b) => a.mtime - b.mtime,
      kind: (a, b) => kindLabel(a).localeCompare(kindLabel(b), "vi") || a.name.localeCompare(b.name, "vi"),
      size: (a, b) => a.size - b.size,
    }[key];
    r = r.slice().sort((a, b) => (b.is_dir - a.is_dir) || cmp(a, b) * dir); // folders always first
    S.rows = r;
  }

  function refresh() {
    computeRows();
    renderCrumbs(); renderSide(); renderHead(); renderList(true); updateStatus();
    root.querySelector('[data-a="back"]').disabled = S.idx <= 0;
    root.querySelector('[data-a="fwd"]').disabled = S.idx >= S.hist.length - 1;
    root.querySelector('[data-a="up"]').disabled = S.path === ROOT;
    root.querySelector('[data-a="hidden"]').classList.toggle("on", S.showHidden);
  }

  function renderCrumbs() {
    crumbsEl.textContent = "";
    const add = (label, path) => {
      const b = el("button", "fm-crumb", label);
      b.onclick = () => go(path);
      crumbsEl.appendChild(b);
    };
    add("Máy tính", ROOT);
    crumbsEl.appendChild(el("span", "fm-sep", "›"));
    add("Ổ C:", ROOT);
    let acc = "C:";
    for (const part of S.path.split("\\").slice(1).filter(Boolean)) {
      acc += "\\" + part;
      crumbsEl.appendChild(el("span", "fm-sep", "›"));
      add(part, acc);
    }
    crumbsEl.scrollLeft = crumbsEl.scrollWidth;
  }

  function renderSide() {
    sideEl.textContent = "";
    sideEl.appendChild(el("div", "fm-side-h", "Truy cập nhanh"));
    const u = `C:\\users\\${S.user}`;
    for (const [icon, label, sub] of [["🖥", "Màn hình nền", "Desktop"], ["⬇", "Tải xuống", "Downloads"], ["📄", "Tài liệu", "Documents"], ["🖼", "Hình ảnh", "Pictures"]]) {
      const p = `${u}\\${sub}`;
      const b = el("button", "fm-side-i" + (same(S.path, p) ? " on" : ""));
      b.append(el("span", "fm-si", icon), el("span", null, label));
      b.onclick = () => go(p);
      sideEl.appendChild(b);
    }
    sideEl.appendChild(el("div", "fm-side-h", "Máy tính này"));
    const c = el("button", "fm-side-i fm-drive" + (S.path === ROOT ? " on" : ""));
    c.append(el("span", "fm-si", "💽"), el("span", null, "Ổ C:"));
    const i = S.info;
    if (i && i.total_gb > 0) {
      const used = Math.max(0, Math.min(100, ((i.total_gb - i.free_gb) / i.total_gb) * 100));
      const bar = el("div", "fm-bar");
      const fill = el("i"); fill.style.width = used + "%"; bar.appendChild(fill);
      c.append(bar, el("small", null, `${i.free_gb.toFixed(0)} GB trống / ${i.total_gb.toFixed(0)} GB`));
    }
    c.onclick = () => go(ROOT);
    sideEl.appendChild(c);
  }

  function renderHead() {
    headEl.textContent = "";
    headEl.classList.toggle("hidden", S.view !== "list");
    if (S.view !== "list") return;
    for (const [key, label, cls] of [["name", "Tên", "c-name"], ["mtime", "Ngày sửa", "c-date"], ["kind", "Loại", "c-kind"], ["size", "Kích thước", "c-size"]]) {
      const h = el("button", "fm-h " + cls, label + (S.sort.key === key ? (S.sort.dir > 0 ? " ▲" : " ▼") : ""));
      h.onclick = () => {
        S.sort = { key, dir: S.sort.key === key ? -S.sort.dir : 1 };
        refresh();
      };
      headEl.appendChild(h);
    }
  }

  // ---- virtualized rendering ----------------------------------------------
  const grid = () => S.view === "grid";
  const cols = () => (grid() ? Math.max(1, Math.floor((scrollEl.clientWidth - 8) / CELL_W)) : 1);
  const cellH = () => (grid() ? CELL_H : ROW_H);

  function renderList(reset) {
    const n = S.rows.length, c = cols(), h = cellH();
    emptyEl.classList.toggle("hidden", n > 0);
    if (!n) emptyEl.textContent = S.err ? "Không đọc được thư mục: " + S.err : (S.filter ? "Không có mục nào khớp." : "Thư mục này trống.");
    spacer.style.height = Math.ceil(n / c) * h + "px";
    spacer.classList.toggle("grid", grid());
    if (reset) spacer.textContent = "";
    paint();
  }

  let painted = "";
  function paint() {
    const n = S.rows.length, c = cols(), h = cellH();
    const top = scrollEl.scrollTop, vh = scrollEl.clientHeight;
    const r0 = Math.max(0, Math.floor(top / h) - BUFFER);
    const r1 = Math.ceil((top + vh) / h) + BUFFER;
    const a = r0 * c, b = Math.min(n, r1 * c);
    const sig = `${a}-${b}-${c}-${S.view}-${S.rows.length}-${S.path}-${S.sort.key}${S.sort.dir}-${S.filter}-${S.showHidden}`;
    if (sig === painted && spacer.childElementCount) return;
    painted = sig;
    const frag = document.createDocumentFragment();
    for (let i = a; i < b; i++) {
      const e = S.rows[i];
      const it = el("div", "fm-item" + (e.system ? " dim" : "") + (S.sel.has(e.win_path) ? " sel" : ""));
      it.dataset.i = i;
      it.style.top = Math.floor(i / c) * h + "px";
      if (grid()) {
        it.style.left = (i % c) * CELL_W + 4 + "px";
        it.append(el("div", "fm-gi", ICON[e.kind] || ICON.file), el("div", "fm-gn", e.name));
      } else {
        it.append(
          el("span", "c-name", ""), el("span", "c-date", fmtDate(e.mtime)),
          el("span", "c-kind", kindLabel(e)), el("span", "c-size", e.is_dir ? "" : fmtSize(e.size)));
        it.firstChild.append(el("span", "fm-ni", ICON[e.kind] || ICON.file), el("span", "fm-nn", e.name));
      }
      it.title = e.name;
      frag.appendChild(it);
    }
    spacer.textContent = "";
    spacer.appendChild(frag);
  }
  let raf = 0;
  scrollEl.addEventListener("scroll", () => { cancelAnimationFrame(raf); raf = requestAnimationFrame(paint); });
  new ResizeObserver(() => { painted = ""; if (S.rows.length) renderList(true); }).observe(scrollEl);

  function paintSel() {
    for (const it of spacer.children) it.classList.toggle("sel", S.sel.has(S.rows[+it.dataset.i]?.win_path));
    updateStatus();
  }

  function updateStatus() {
    const n = S.rows.length, k = S.sel.size;
    if (k === 1) {
      const e = S.all.find((x) => S.sel.has(x.win_path));
      stL.textContent = e ? `${e.name} · ${kindLabel(e)}${e.is_dir ? "" : " · " + fmtSize(e.size)}` : "";
    } else {
      stL.textContent = k > 1 ? `Đã chọn ${k} / ${n} mục` : `${n} mục`;
    }
    const i = S.info;
    stR.textContent = i && i.total_gb > 0 ? `Ổ C:: còn ${i.free_gb.toFixed(1)} GB trống / ${i.total_gb.toFixed(0)} GB` : "";
  }

  // ---- select & open --------------------------------------------------------
  const itemAt = (ev) => {
    const it = ev.target.closest(".fm-item");
    return it ? { i: +it.dataset.i, e: S.rows[+it.dataset.i] } : null;
  };
  function select(i, ev) {
    const e = S.rows[i];
    if (!e) return;
    if (ev?.shiftKey && S.anchor >= 0) {
      S.sel = new Set(S.rows.slice(Math.min(S.anchor, i), Math.max(S.anchor, i) + 1).map((x) => x.win_path));
    } else if (ev && (ev.metaKey || ev.ctrlKey)) {
      S.sel.has(e.win_path) ? S.sel.delete(e.win_path) : S.sel.add(e.win_path);
      S.anchor = i;
    } else {
      S.sel = new Set([e.win_path]); S.anchor = i;
    }
    paintSel();
  }
  async function openEntry(e) {
    if (e.is_dir) return go(e.win_path);
    flash(`Đang mở ${e.name}…`);
    try {
      const to = await invoke("open_path", { winPath: e.win_path });
      if (to) { await go(S.path, { push: false }); flash(`Đã giải nén vào ${to}`); }
    } catch (err) { flash("Lỗi: " + err); }
  }
  spacer.addEventListener("click", (ev) => { const x = itemAt(ev); if (x) select(x.i, ev); });
  spacer.addEventListener("dblclick", (ev) => { const x = itemAt(ev); if (x) openEntry(x.e); });
  scrollEl.addEventListener("click", (ev) => { if (!ev.target.closest(".fm-item")) { S.sel.clear(); paintSel(); } });

  // ---- right-click menu ---------------------------------------------------
  const closeCtx = () => ctxEl.classList.add("hidden");
  function showCtx(ev, items) {
    ev.preventDefault();
    ctxEl.textContent = "";
    for (const [label, fn] of items) {
      if (!label) { ctxEl.appendChild(el("div", "fm-ctx-sep")); continue; }
      const d = el("div", "fm-ctx-i", label);
      d.onclick = () => { closeCtx(); fn(); };
      ctxEl.appendChild(d);
    }
    const r = root.getBoundingClientRect();
    ctxEl.classList.remove("hidden");
    ctxEl.style.left = Math.min(ev.clientX - r.left, r.width - 220) + "px";
    ctxEl.style.top = Math.min(ev.clientY - r.top, r.height - ctxEl.offsetHeight - 6) + "px";
  }
  const copyPath = (p) => navigator.clipboard.writeText(p).then(() => flash("Đã sao chép đường dẫn"), () => flash("Không sao chép được"));
  const reveal = (p) => invoke("reveal_in_finder", { winPath: p }).catch((e) => flash("Lỗi: " + e));
  scrollEl.addEventListener("contextmenu", (ev) => {
    const x = itemAt(ev);
    if (x) {
      if (!S.sel.has(x.e.win_path)) select(x.i);
      showCtx(ev, [
        [x.e.is_dir ? "Mở" : "Mở bằng DBox", () => openEntry(x.e)],
        ["", null],
        ["Mở trong Finder", () => reveal(x.e.win_path)],
        ["Sao chép đường dẫn", () => copyPath(x.e.win_path)],
        ["", null],
        ["Thuộc tính", () => properties(x.e)],
      ]);
    } else {
      showCtx(ev, [
        ["Làm mới", reload],
        ["Mở thư mục này trong Finder", () => reveal(S.path)],
        ["Sao chép đường dẫn thư mục", () => copyPath(S.path)],
      ]);
    }
  });
  root.addEventListener("pointerdown", (ev) => { if (!ev.target.closest(".fm-ctx")) closeCtx(); }, true);

  function properties(e) {
    dlgEl.textContent = "";
    const box = el("div", "fm-dlg-box");
    box.appendChild(el("div", "fm-dlg-t", "Thuộc tính"));
    for (const [k, v] of [["Tên", e.name], ["Loại", kindLabel(e)], ["Đường dẫn", e.win_path],
      ["Kích thước", e.is_dir ? "—" : `${fmtSize(e.size)} (${e.size.toLocaleString("vi-VN")} byte)`],
      ["Ngày sửa", fmtDate(e.mtime) || "—"], ["Ẩn/hệ thống", e.system ? "Có" : "Không"]]) {
      const r = el("div", "fm-dlg-r");
      r.append(el("b", null, k), el("span", null, v));
      box.appendChild(r);
    }
    const ok = el("button", "fm-btn", "Đóng");
    ok.onclick = () => dlgEl.classList.add("hidden");
    box.appendChild(ok);
    dlgEl.appendChild(box);
    dlgEl.classList.remove("hidden");
  }

  // ---- toolbar & shortcuts --------------------------------------------------
  root.querySelector(".fm-tools").addEventListener("click", (ev) => {
    const a = ev.target.closest("[data-a]")?.dataset.a;
    if (a === "back") back();
    else if (a === "fwd") fwd();
    else if (a === "up") up();
    else if (a === "hidden") { S.showHidden = !S.showHidden; S.sel.clear(); refresh(); }
    else if (a === "view") {
      S.view = grid() ? "list" : "grid";
      root.querySelector('[data-a="view"]').textContent = grid() ? "☰" : "▦";
      painted = ""; scrollEl.scrollTop = 0; refresh();
    }
  });
  searchEl.addEventListener("input", () => { S.filter = searchEl.value; S.sel.clear(); scrollEl.scrollTop = 0; refresh(); });
  root.addEventListener("keydown", (ev) => {
    if (ev.target === searchEl) { if (ev.key === "Escape") { searchEl.value = ""; searchEl.dispatchEvent(new Event("input")); root.focus(); } return; }
    if (ev.key === "Escape") { closeCtx(); dlgEl.classList.add("hidden"); return; }
    if (ev.altKey && ev.key === "ArrowLeft") return back();
    if (ev.altKey && ev.key === "ArrowRight") return fwd();
    if (ev.key === "Backspace") { ev.preventDefault(); return up(); }
    if ((ev.metaKey || ev.ctrlKey) && ev.key === "f") { ev.preventDefault(); return searchEl.focus(); }
    if ((ev.metaKey || ev.ctrlKey) && ev.key === "a") { ev.preventDefault(); S.sel = new Set(S.rows.map((x) => x.win_path)); return paintSel(); }
    if (ev.key === "Enter") { const e = S.rows[S.anchor]; if (e) openEntry(e); return; }
    const c = cols();
    const step = { ArrowDown: c, ArrowUp: -c, ArrowRight: grid() ? 1 : 0, ArrowLeft: grid() ? -1 : 0 }[ev.key];
    if (step) {
      ev.preventDefault();
      const i = Math.min(S.rows.length - 1, Math.max(0, (S.anchor < 0 ? (step > 0 ? -step : 0) : S.anchor) + step));
      select(i, ev.shiftKey ? ev : null);
      const t = Math.floor(i / c) * cellH();
      if (t < scrollEl.scrollTop) scrollEl.scrollTop = t;
      else if (t + cellH() > scrollEl.scrollTop + scrollEl.clientHeight) scrollEl.scrollTop = t + cellH() - scrollEl.clientHeight;
      paint(); paintSel();
    }
  });

  invoke("fm_info").then((i) => { S.info = i; S.user = i.user; refresh(); }).catch(() => {});
  root.focus();
  return S;
}

window.openFileManager = openFileManager;
listen("open-filemanager", (e) => openFileManager(e.payload || undefined));
