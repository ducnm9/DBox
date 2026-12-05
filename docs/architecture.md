# Architecture

DBox is a Tauri 2 app (Rust back end, HTML/JS front end) that drives Wine through a small set of
shell scripts. Wine runs in **rootless** mode: every Windows window is a real macOS window, and
DBox keeps those windows inside its own frame. There is no virtual machine and no Windows code.

```
┌──────────────────────── DBox.app ────────────────────────┐
│  ui/src (HTML/JS)   desktop, Start menu, taskbar, dialogs  │
│        │ tauri invoke / events                             │
│  ui/src-tauri (Rust)                                       │
│    main.rs      commands, Wine/prefix selection, Wine config│
│    dock.rs      window adoption (Accessibility API)         │
│    apprun.rs    launching, per-run logs, run states         │
│    importer.rs  drag-and-drop import, compatibility rules   │
│    lnk.rs  orphan.rs  report.rs  dlog.rs  compat.rs  paths.rs│
│        │ bash                                              │
│  scripts/*.sh   config, prefix creation, launch, builds     │
│        │                                                    │
│  runtime/wine-cx-<ver>   Wine (CrossOver sources) + DXMT    │
└────────────────────────────────────────────────────────────┘
         │ Rosetta 2 (x86_64)
   Windows programs ── winemac.drv windows ── adopted by dock.rs
```

## Modules

| Module | Responsibility |
|---|---|
| `main.rs` | Tauri commands, Wine backend selection, prefix path, Wine registry configuration at startup, quit flow, dev hooks |
| `paths.rs` | Dev mode (running from the repo) versus release mode (running from DBox.app); where scripts, runtime, prefix and logs live |
| `dock.rs` | Finds Wine processes and their windows, adopts them into the frame, keeps the taskbar list, syncs move/minimize/raise |
| `apprun.rs` | Starts a program through `scripts/run-desktop.sh`, writes one log per run, detects window/exit/crash/no-window, recognises known Wine errors |
| `importer.rs` | Imports dropped files into the C: drive, detects installers, reads desktop and Start Menu shortcuts, holds the compatibility rules |
| `lnk.rs` | Parser for Windows `.lnk` shortcuts (MS-SHLLINK) |
| `orphan.rs` | Detects Windows processes whose wineserver is gone |
| `report.rs` | Builds the bug-report zip and removes personal data from it |
| `dlog.rs` | DBox's own rotating log (`~/Library/Logs/DBox/dbox.log`) |
| `compat.rs` | Command-line compatibility runner (`dbox --compat list.tsv --out result.jsonl`) |

## Window management (`dock.rs`)

The DBox frame owns no Windows windows. Wine creates ordinary macOS windows, and every 100 ms
`dock.rs` does the following:

1. Lists Wine processes. It recognises them by the executable they run (`wine`,
   `wine-preloader`), not by the name shown in `ps`. A program started without its exe name on the
   command line (Garena starts `fczf.exe` this way) would otherwise be missed.
2. Reads their windows through the Accessibility API. Each window is identified by its
   `CGWindowID` (`_AXUIElementGetWindow`), which stays stable across minimize and restore.
3. Adopts standard windows, dialogs, and large borderless main windows. A new window is cascaded
   or centred in the frame. Resizable windows are shrunk to fit. A fixed-size window that is
   larger than the frame (a game) makes DBox grow its frame to fit.
4. Keeps adopted windows inside the frame. They follow it when it moves and minimize or restore
   with it. Fullscreen windows are left alone.
5. Keeps the stacking order. When DBox is clicked, it hands activation back to the topmost Windows
   program after 0.5 s and raises the rest. A plain `AXRaise` cannot put a window above the active
   app.

The taskbar is built from the adopted windows. Accessibility permission is required. Without it
the windows still work but stay outside the frame.

## Launching and logs (`apprun.rs`)

`start_app` adds the compatibility arguments, then runs `bash scripts/run-desktop.sh <target>
<args>` with `DBOX_CAPTURE=1`. The script `exec`s Wine, so the child pid is the Windows program.
Every run gets a log file with a header (macOS version, Wine version, exe architecture, imported
graphics DLLs, effective `WINEDEBUG`). A watcher thread then records the first window, the exit
code, and any recognised errors. See [debugging.md](debugging.md).

Quitting DBox sends `WM_CLOSE` to every Windows program (`taskkill` without `/f`) and shows the
remaining programs in the taskbar. It does not use `wineboot -e`, which shows its own "Waiting
for program" dialog after 5 s.

## Wine backends and data

| | `cx` (default, shipped) | `staging` (dev only) |
|---|---|---|
| Wine | built from CrossOver 26.2.0 sources (`wine-11.0`) | Gcenx Wine Staging 11.21 |
| Direct3D 10/11 | DXMT v0.80 (Metal) | not available |
| C: drive | `runtime/prefix-cx` | `runtime/prefix` |

The choice is stored in `runtime/backend`, and `DBOX_BACKEND` overrides it. A backend that is
not installed is never selected. Release builds ship only `cx`, so the switch is hidden.

| | Dev (from the repo) | Release (DBox.app) |
|---|---|---|
| Scripts, catalog | `scripts/`, `apps/` | `DBox.app/Contents/Resources/{scripts,apps}` |
| Wine | `runtime/wine-cx-*` | `DBox.app/Contents/Resources/runtime/wine-cx-*` (read-only) |
| C: drive, backend choice | `runtime/` | `~/Library/Application Support/DBox/runtime/` |
| Script logs | `log/` | `~/Library/Logs/DBox/scripts/` |
| DBox and app logs | `~/Library/Logs/DBox/` | `~/Library/Logs/DBox/` |

At startup `paths::export_for_scripts` puts `RUNTIME_DIR`, `LOG_DIR`, `DL_DIR` and
`DBOX_CX_WINE` into DBox's environment, so `scripts/config.sh` resolves the same locations.

## Wine configuration DBox enforces

Applied by `scripts/create-prefix.sh` and checked again at every DBox start:

- **No `Z:` drive.** Wine maps `Z:` to `/` when it creates a prefix. DBox removes it, and dropped
  files are copied into the C: drive instead. The user folders (Desktop, Documents…) are real
  folders, not links to the Mac home.
- **`WineDbg\ShowCrashDialog=0`:** a crash dialog never appears in rootless mode, so without this
  a crashed app looks like it hangs forever.
- **`X11 Driver\EmulateModeset=y`:** apps that change resolution only think they did. The Mac
  display mode never changes, which prevents black screens and displaced Mac windows.
- **`winemenubuilder.exe` disabled** (via `WINEDLLOVERRIDES` at launch), so installers do not
  create fake apps in `~/Applications`.
- **No Wine virtual desktop** (`Explorer\Desktop` removed). `winemac.drv` cannot draw it, and it
  shows a stray taskbar outside DBox.

## Compatibility rules (`importer.rs`)

| Rule | Trigger | Action | Why |
|---|---|---|---|
| Embedded Chromium | `libcef.dll` within 3 folder levels of the exe | add `--disable-gpu --disable-gpu-compositing` | CEF's GPU compositing renders a black content area under Wine on macOS (Garena) |
| Bundled VC++ runtime | `vcruntime140.dll` next to the exe | `AppDefaults\<exe>\DllOverrides` = `native,builtin` for the bundled runtime DLLs | Themida-protected programs fail with Wine's builtin runtime (FC Online launcher spins at 99% CPU) |
| Windowed mode | `WINDOWED_RULES` table (FC Online: `customoptions.ini FULLSCREEN=0`) | rewrite the config at startup, at each launch and every 10 s | fullscreen games cover the Mac screen above every window |
| DXMT per-game config | `DXMT_RULES` table (FC Online: `fczf.exe`) | write `dxmt.conf` next to the exe (DXMT reads it from the working directory), only if missing or created by DBox | FC Online runs uncapped and CPU-bound under Rosetta; `d3d11.preferredMaxFrameRate = 60` lets Metal pace frames evenly |

The rules are keyed on files found by scanning the C: drive, so they also apply when another
launcher starts the program. `docs/research/fc-online-case-study.md` explains how each FC Online
rule was found.
