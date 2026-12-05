// Reusable HTML window frame (File Manager is the first client).
//   const w = createWindow({ title, width, height, icon, onClose });
//   w.body      content area (DOM) where you render the UI
//   w.setTitle(t), w.focus(), w.close()
// The frame has a title bar (drag to move inside the DBox screen), edge/corner drag to resize, a maximize button
// and a close button. All windows live in #winlayer; main.js watches the "hidden" class of #winlayer to
// report the overlay (set_overlay), so Wine windows are not raised over this frame.
import "./window.css";

const layer = () => document.querySelector("#winlayer");
const MIN_W = 360, MIN_H = 240;
const open = new Set();

function syncLayer() {
  layer().classList.toggle("hidden", open.size === 0);
}

export function createWindow({ title = "", width = 860, height = 540, icon = "", onClose } = {}) {
  const L = layer();
  const el = document.createElement("section");
  el.className = "hw";
  el.innerHTML = `
    <header class="hw-bar">
      <span class="hw-ico"></span><span class="hw-title"></span>
      <button class="hw-btn hw-max" title="Phóng to / thu nhỏ">▢</button>
      <button class="hw-btn hw-close" title="Đóng">✕</button>
    </header>
    <div class="hw-body"></div>
    <i class="hw-rz" data-d="e"></i><i class="hw-rz" data-d="s"></i><i class="hw-rz" data-d="se"></i>`;
  el.querySelector(".hw-ico").textContent = icon;
  const titleEl = el.querySelector(".hw-title");
  titleEl.textContent = title;

  const bounds = () => L.getBoundingClientRect();
  const b0 = bounds();
  const w0 = Math.min(width, b0.width - 20), h0 = Math.min(height, b0.height - 20);
  const n = open.size;
  el.style.width = w0 + "px";
  el.style.height = h0 + "px";
  el.style.left = Math.max(0, (b0.width - w0) / 2 + n * 24) + "px";
  el.style.top = Math.max(0, (b0.height - h0) / 2 + n * 24) + "px";
  L.appendChild(el);
  open.add(el);
  syncLayer();

  const api = {
    el,
    body: el.querySelector(".hw-body"),
    setTitle: (t) => { titleEl.textContent = t; },
    focus() { if (L.lastElementChild !== el) L.appendChild(el); },
    close() {
      if (!open.has(el)) return;
      open.delete(el);
      el.remove();
      syncLayer();
      onClose?.();
    },
  };
  el.addEventListener("pointerdown", () => api.focus(), true);
  el.querySelector(".hw-close").onclick = api.close;

  // Drag to move (kept inside the frame).
  const bar = el.querySelector(".hw-bar");
  let maxed = null;
  function drag(ev, onMove) {
    ev.preventDefault();
    const sx = ev.clientX, sy = ev.clientY;
    const r = { l: el.offsetLeft, t: el.offsetTop, w: el.offsetWidth, h: el.offsetHeight };
    const move = (e) => onMove(e.clientX - sx, e.clientY - sy, r, bounds());
    const up = () => { removeEventListener("pointermove", move); removeEventListener("pointerup", up); };
    addEventListener("pointermove", move);
    addEventListener("pointerup", up);
  }
  bar.addEventListener("pointerdown", (ev) => {
    if (ev.target.closest(".hw-btn") || maxed) return;
    drag(ev, (dx, dy, r, b) => {
      el.style.left = Math.min(Math.max(0, r.l + dx), Math.max(0, b.width - r.w)) + "px";
      el.style.top = Math.min(Math.max(0, r.t + dy), Math.max(0, b.height - r.h)) + "px";
    });
  });
  // Resize.
  el.querySelectorAll(".hw-rz").forEach((h) => h.addEventListener("pointerdown", (ev) => {
    if (maxed) return;
    const d = h.dataset.d;
    drag(ev, (dx, dy, r, b) => {
      if (d.includes("e")) el.style.width = Math.min(Math.max(MIN_W, r.w + dx), b.width - r.l) + "px";
      if (d.includes("s")) el.style.height = Math.min(Math.max(MIN_H, r.h + dy), b.height - r.t) + "px";
    });
  }));
  // Maximize.
  const toggleMax = () => {
    if (maxed) {
      Object.assign(el.style, maxed); maxed = null; el.classList.remove("hw--max");
    } else {
      maxed = { left: el.style.left, top: el.style.top, width: el.style.width, height: el.style.height };
      Object.assign(el.style, { left: "0px", top: "0px", width: "100%", height: "100%" });
      el.classList.add("hw--max");
    }
  };
  el.querySelector(".hw-max").onclick = toggleMax;
  bar.addEventListener("dblclick", (ev) => { if (!ev.target.closest(".hw-btn")) toggleMax(); });
  return api;
}
