# Changelog

All notable changes to DBox are listed here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow
[Semantic Versioning](https://semver.org/).

## [Unreleased]

## [0.3.1] - 2026-12-19

### Fixed
- Processes left behind by a dead game are detected and offered for closing (`LEFTOVER_RULES`
  in `importer.rs`). For FC Online these are the XIGNCODE3 processes `xcoronahost.xem` and
  `xxd-0.xem`, which made the next launch fail with `E0191014` ("game client being run multiple
  times"). They count as leftovers once neither `fczf.exe` nor `fclauncher.exe` runs and they are
  older than 30 seconds.
- Orphan detection now sees programs whose command line has no exe name (FC Online's `fczf.exe`,
  started by Garena as `-garenaToken …`): the name comes from the program file the process maps.
  Before, such a game stayed running for a day after its wineserver died.

## [0.3.0] - 2026-12-05

### Added
- Per-game DXMT settings (`DXMT_RULES` in `importer.rs`). DBox writes `dxmt.conf` next to a known
  game exe, where DXMT reads it from the working directory, so the settings reach games that a
  launcher starts. A file without DBox's marker line belongs to the user and is never overwritten.
- FC Online (`fczf.exe`): `d3d11.preferredMaxFrameRate = 60` for even frame pacing, and
  `dxmt.shaderMetalVersion = 310` after the game hung the GPU on a command buffer that never
  completed with Metal 3.2 shaders. One full match ran smoothly with these settings.
- `scripts/game-probe.py <exe>`: read-only probe of a running or frozen game (CPU, RAM, GPU use,
  time since the game's last GPU submission, threads stuck waiting on the GPU, `dxmt.conf`, shader
  caches, leftover processes such as anti-cheat). Saves a `sample` next to the app logs.
- Game tuning workflow for agents (`.kiro/skills/game-tuning/`): identify, baseline, diagnose,
  one knob at a time, encode as a per-game rule, confirm. `KNOBS.md` lists every setting.
- Research notes: Wine customization points and performance (`docs/research/`).

### Changed
- FC Online status: playable (one full match). Notes on the GPU hang and on XIGNCODE3 processes
  left behind after killing a frozen game (error `E0191014` on the next launch).

## [0.2.0] - 2026-12-05

### Added
- File Manager inside DBox: browse the virtual C: drive in a list or grid with breadcrumb,
  back/forward/up, search, sorting, quick-access folders and a context menu ("Mở trong Finder",
  copy path, properties). My Computer, the C: icon, the Start menu and dropped folders open it
  instead of winefile or Finder. winefile stays in the Start menu as an advanced tool.
- Reusable in-app window frame (title bar, move, resize, close) that stays above Wine windows.
- Import dialog: dropped files are listed with their detected action, destination and size
  before anything runs. The action can be changed, copying and extraction show progress and
  can be cancelled, and errors stay visible. New "Mở file…" entry in the Start menu.
- Desktop icon menu: rename, delete (shortcut only, the app stays installed), open file
  location, uninstall when the program has an uninstaller.
- Broken shortcuts (target no longer exists) are dimmed, and the Start menu can clean them up.
- Start menu groups: "App của tôi" and "Công cụ Windows".
- Firefox 161.0.1, 7-Zip 25.01 and Notepad++ 8.9.9.1 installers ship inside DBox.app, pinned by
  SHA-256 in `packaging/apps.lock`, so they install without a network connection.

### Changed
- One SVG icon set for the desktop and Start menu, and design tokens (CSS variables) for
  colors, spacing, radii and shadows.
- Wine's built-in tools no longer leave `.bat` files on the Windows desktop. Old ones created
  by DBox are removed.

### Fixed
- Catalog apps did not install with the CrossOver runtime: the installer was started by its Mac
  path, which Wine cannot map without `Z:`, and Wine crashed (exit 139). Installers are now
  copied into the C: drive and started by their `C:\` path.

## [0.1.0] - 2026-12-04

First public build.

### Added
- Windows-style desktop in a Mac window: desktop icons (including installed programs' desktop and
  Start Menu shortcuts), Start menu, taskbar, notifications.
- Windows programs run through Wine in rootless mode and are kept inside the DBox frame (follow,
  clamp, minimize/restore, stacking order). Fixed-size windows larger than the frame grow it.
- Controlled quit: every Windows program is asked to close first, with the remaining ones shown
  in the taskbar.
- Embedded Wine runtime built from the CrossOver 26.2.0 sources, with DXMT v0.80 for Direct3D 10/11
  on Metal, plus Wine Gecko and Wine Mono. No separate download.
- Install by drag and drop: `.exe`, `.msi`, `.zip` and folders are copied into the virtual C:
  drive. Installers run, and portable programs are added to the desktop.
- Compatibility rules: GPU compositing off for embedded-Chromium apps, bundled VC++ runtime
  preferred over Wine's builtin one, known games kept in windowed mode, display-mode changes
  emulated.
- Diagnostics: per-run logs, run states, recognised Wine errors with explanations, diagnostic
  presets, orphan-process detection, bug-report export with personal data removed.
- Free app catalog (Firefox, 7-Zip, Notepad++, UniKey) and Wine's built-in tools.

### Security
- The Mac disk is no longer visible to Windows programs (`Z:` removed). User folders in the C:
  drive are real folders, not links to the Mac home folder.

### Verified
- FC Online through the Garena launcher: install, login, lobby (Themida launcher, XIGNCODE3,
  Direct3D 11).
- Notepad++, Firefox, UniKey, Wine built-in tools; Direct3D 9 and 11 test programs (32- and 64-bit).

### Known limits
- Apple Silicon and macOS 14 or later only; requires Rosetta 2.
- No Direct3D 12. Kernel-mode anti-cheat does not run.
- Ad-hoc signed builds show a Gatekeeper warning and must be re-allowed for Accessibility after
  each update.
- Installing catalog apps blocks the UI until the installer finishes.
