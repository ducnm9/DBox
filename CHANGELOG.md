# Changelog

All notable changes to DBox are listed here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow
[Semantic Versioning](https://semver.org/).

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
