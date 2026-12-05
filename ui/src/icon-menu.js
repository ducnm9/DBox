// Desktop shortcut management: items added to the right-click menu (#ctxmenu), the confirm /
// rename dialog, and the "Dọn shortcut hỏng" button in the Start menu.
// Deleting a shortcut does NOT uninstall the app.
import { invoke } from "@tauri-apps/api/core";

// Small dialog reusing the .modal/.dialog style. Returns a Promise: true/the entered value, or null if cancelled.
function dialog({ title, text, input, ok = "OK", danger = false }) {
  return new Promise((resolve) => {
    const m = document.createElement("div");
    m.className = "modal";
    m.style.zIndex = 70;
    m.innerHTML = `<div class="dialog"><div class="dlg-ico">🗂</div><div class="dlg-title"></div>
      <div class="dlg-text"></div><input class="dlg-input" style="display:none;width:100%;margin-top:10px;padding:5px;box-sizing:border-box">
      <div class="dlg-btns"><button class="dbtn">Huỷ</button><button class="dbtn ${danger ? "dbtn--danger" : "dbtn--primary"}"></button></div></div>`;
    m.querySelector(".dlg-title").textContent = title;
    m.querySelector(".dlg-text").textContent = text || "";
    const inp = m.querySelector(".dlg-input");
    const [cancel, okb] = m.querySelectorAll("button");
    okb.textContent = ok;
    if (input !== undefined) { inp.style.display = ""; inp.value = input; }
    const done = (v) => { m.remove(); resolve(v); };
    cancel.onclick = () => done(null);
    okb.onclick = () => done(input !== undefined ? inp.value : true);
    m.onclick = (e) => { e.stopPropagation(); if (e.target === m) done(null); };
    inp.onkeydown = (e) => { if (e.key === "Enter") okb.click(); else if (e.key === "Escape") done(null); e.stopPropagation(); };
    document.body.appendChild(m);
    if (input !== undefined) { inp.focus(); inp.select(); } else okb.focus();
  });
}

// deps: { toast, refresh }
export function addIconMenuItems(ctx, a, deps) {
  if (a.kind !== "desktop" || !a.path) return;
  const item = (label, fn, cls = "ctx-item") => {
    const d = document.createElement("div");
    d.className = cls; d.textContent = label;
    if (fn) d.onclick = () => { ctx.classList.add("hidden"); fn(); };
    ctx.appendChild(d);
  };
  const fail = (e) => deps.toast("Lỗi: " + e, 5000);
  item("", null, "ctx-sep");
  item("Đổi tên…", async () => {
    const v = await dialog({ title: "Đổi tên", input: a.name, ok: "Đổi tên" });
    if (v === null || !v.trim() || v.trim() === a.name) return;
    try { await invoke("rename_shortcut", { path: a.path, newName: v }); await deps.refresh(); }
    catch (e) { fail(e); }
  });
  item(a.icon === "lnk" ? "Xoá shortcut (không gỡ cài đặt app)" : "Xoá khỏi desktop (không gỡ cài đặt app)", async () => {
    const ok = await dialog({
      title: `Xoá "${a.name}"?`,
      text: "Chỉ xoá biểu tượng này. App vẫn còn trong ổ C: và chưa được gỡ cài đặt.",
      ok: "Xoá", danger: true,
    });
    if (!ok) return;
    try { await invoke("delete_shortcut", { path: a.path }); await deps.refresh(); }
    catch (e) { fail(e); }
  });
  if (typeof window.openFileManager === "function" && a.location) {
    item("Mở vị trí tệp", () => window.openFileManager(a.location));
  }
  if (a.uninstall) {
    const [target, args] = a.uninstall;
    item("Gỡ cài đặt…", async () => {
      const ok = await dialog({ title: `Gỡ cài đặt "${a.name}"?`, text: "Chạy trình gỡ cài đặt của app.", ok: "Gỡ cài đặt", danger: true });
      if (!ok) return;
      invoke("open_app", { target, name: `Gỡ ${a.name}`, args: args || [], loose: true }).catch(fail);
    });
  }
  if (a.broken) {
    item("", null, "ctx-sep");
    item("Dọn tất cả shortcut hỏng…", () => cleanBroken(deps));
  }
}

export async function cleanBroken(deps) {
  let n = 0;
  try { n = await invoke("count_broken_shortcuts"); } catch (e) { deps.toast("Lỗi: " + e, 5000); return; }
  if (!n) { deps.toast("Không có shortcut hỏng."); return; }
  const ok = await dialog({
    title: "Dọn shortcut hỏng",
    text: `Có ${n} shortcut trỏ tới file không còn tồn tại. Xoá các shortcut này?\nChỉ xoá shortcut, không ảnh hưởng app hay dữ liệu.`,
    ok: `Xoá ${n} shortcut`, danger: true,
  });
  if (!ok) return;
  try {
    const done = await invoke("clean_broken_shortcuts");
    deps.toast(`Đã dọn ${done} shortcut hỏng.`);
    await deps.refresh();
  } catch (e) { deps.toast("Lỗi: " + e, 5000); }
}

// Add a button to the Start menu footer (without editing index.html).
export function initCleanButton(deps) {
  const foot = document.querySelector("#startmenu .sm-foot");
  if (!foot || foot.querySelector("#btn-clean-broken")) return;
  const b = document.createElement("button");
  b.id = "btn-clean-broken";
  b.className = "sm-btn";
  b.textContent = "🧹 Dọn shortcut hỏng";
  b.onclick = () => { document.querySelector("#startmenu").classList.add("hidden"); cleanBroken(deps); };
  foot.appendChild(b);
}
