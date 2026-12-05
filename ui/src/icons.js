// DBox's unified SVG icon set. All use currentColor (color set via CSS `color`),
// viewBox 24x24, stroke 1.6, no hard-coded colors. Usage: icon("folder") or ICONS.folder.
const svg = (body, cls) =>
  `<svg class="i i-${cls}" viewBox="0 0 24 24" width="24" height="24" fill="none" stroke="currentColor" ` +
  `stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${body}</svg>`;

const defs = {
  computer: `<rect x="3" y="4" width="18" height="12" rx="2"/><path d="M9 20h6M12 16v4"/>`,
  folder: `<path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/>`,
  bin: `<path d="M4 7h16M10 7V4h4v3M6 7l1 13h10l1-13M10 11v6M14 11v6"/>`,
  drive: `<rect x="3" y="8" width="18" height="9" rx="2"/><path d="M3 13h18M16.5 15.5h.01"/>`,
  exe: `<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M3 9h18M6.5 6.5h.01M9.5 6.5h.01"/>`,
  lnk: `<path d="M14 4h6v6M20 4l-9 9"/><path d="M18 14v4a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h4"/>`,
  zip: `<path d="M6 3h8l5 5v11a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z"/><path d="M11 3v2M13 7h-2M11 9h2M13 11h-2M11 13h2"/><rect x="10" y="15" width="3" height="3" rx=".6"/>`,
  img: `<rect x="3" y="4" width="18" height="16" rx="2"/><circle cx="9" cy="10" r="1.6"/><path d="M21 16l-5-5-9 9"/>`,
  dll: `<path d="M12 3l8 4.5v9L12 21l-8-4.5v-9z"/><path d="M12 12l8-4.5M12 12L4 7.5M12 12v9"/>`,
  file: `<path d="M6 3h8l5 5v11a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z"/><path d="M14 3v5h5M8 13h8M8 17h6"/>`,
  back: `<path d="M15 5l-7 7 7 7"/>`,
  forward: `<path d="M9 5l7 7-7 7"/>`,
  up: `<path d="M5 15l7-7 7 7"/>`,
  list: `<path d="M8 6h13M8 12h13M8 18h13M3.5 6h.01M3.5 12h.01M3.5 18h.01"/>`,
  grid: `<rect x="4" y="4" width="7" height="7" rx="1"/><rect x="13" y="4" width="7" height="7" rx="1"/><rect x="4" y="13" width="7" height="7" rx="1"/><rect x="13" y="13" width="7" height="7" rx="1"/>`,
  search: `<circle cx="11" cy="11" r="6.5"/><path d="M16 16l5 5"/>`,
  close: `<path d="M6 6l12 12M18 6L6 18"/>`,
};

export const ICONS = Object.fromEntries(Object.entries(defs).map(([k, v]) => [k, svg(v, k)]));

/** Icon by name; an unknown name falls back to the "file" icon. */
export const icon = (name) => ICONS[name] || ICONS.file;

/** Icon for an app in the list (Wine app key) by type. */
const APP_ICON = { notepad: "file", wordpad: "file", winefile: "computer", control: "exe", wineconsole: "exe",
  taskmgr: "exe", regedit: "dll", firefox: "exe", "7zip": "zip", notepadpp: "file", unikey: "exe" };
export const appIcon = (key) => icon(APP_ICON[key] || "exe");
