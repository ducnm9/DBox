# Development

## Prerequisites

- Apple Silicon Mac, macOS 14 to 27, Rosetta 2 (not supported on macOS 28+, see [rosetta.md](rosetta.md))
- Rust (stable), Node 20, Xcode command line tools
- Homebrew. Building Wine also needs `mingw-w64 bison freetype gnutls sdl2 vulkan-headers`.

`bash scripts/check-deps.sh` checks the machine.

## First setup

```bash
bash scripts/setup-wine.sh           # Wine Staging 11.21 -> runtime/wine-staging (sha256-pinned)
bash scripts/build-wine-cx.sh        # Wine from CrossOver 26.2.0 sources -> runtime/wine-cx-26.2.0
bash scripts/create-prefix.sh        # C: drive for the selected backend (installs DXMT for cx)
cd ui && npm install && npm run tauri dev
```

`build-wine-cx.sh` takes 30-60 minutes the first time. Its log is `log/build-wine-cx.log`.
`docs/wine-runtime.md` explains the recipe. Without it, DBox runs on Wine Staging (Direct3D 9
only).

When run from the repo, DBox keeps everything in the repo. See the data table in
[architecture.md](architecture.md#wine-backends-and-data). `DBOX_ROOT=<repo>` forces dev mode from
anywhere.

## Scripts

All scripts source `scripts/config.sh`, which resolves paths, the backend and the Wine binary.
User-facing messages are in Vietnamese, like the UI.

| Script | Purpose |
|---|---|
| `check-deps.sh` | Check Apple Silicon, Rosetta, Homebrew, Wine and disk space |
| `setup-wine.sh` | Download Wine Staging (dev backend, and the library source for the cx build) |
| `build-wine-cx.sh [version]` | Build Wine from the CrossOver sources |
| `install-dxmt.sh <wine dir> <prefix or -> [version]` | Install DXMT into a cx Wine. `--remove` restores Wine's d3d11. |
| `create-prefix.sh` | Create and configure the C: drive (no Z:, no crash dialog, EmulateModeset, DXMT) |
| `run-desktop.sh [target] [args]` | Run a built-in command or an `.exe` (`DBOX_CAPTURE=1` sends output to stdout) |
| `provision-apps.sh [key|builtins|all]` | Download and install apps from `apps/catalog.tsv` |

Useful variables: `DBOX_BACKEND=cx|staging`, `WINEPREFIX`, `WINEDEBUG`, and `DBOX_LOG=debug`
(DBox debug log, including every window `dock.rs` sees).

## Tests

```bash
bash tests/dx/build.sh && bash tests/crash/build.sh   # test programs (needs mingw-w64)
cd ui/src-tauri
cargo test --bin dbox                                 # unit tests, no Wine needed
cargo test --bin dbox -- --include-ignored            # also runs real programs through Wine
DBOX_TEST_KILL_SERVER=1 cargo test --bin dbox -- --ignored tat_mo_coi_that
    # creates and kills an orphan. HARD-KILLS wineserver: every open Windows program dies.

# Compatibility runner (~70 s for 11 programs), one JSON line per program:
ui/src-tauri/target/debug/dbox --compat tests/compat/apps.tsv --out /tmp/compat.jsonl
```

| Test program | What it checks |
|---|---|
| `tests/dx/dxtest.c` | Direct3D 9/11 rendering, windowed/fullscreen/borderless, fps; `run-matrix.sh` runs the matrix |
| `tests/crash/crashtest.c` | Exit codes, segfault, unimplemented API, hang, no window |
| `tests/crash/missingdll.c` | Missing-DLL detection |
| `tests/compat/apps.tsv` | Programs and expected outcomes for the compatibility runner |

Some unit tests read local data (a real installer in `dl/`, Garena's shortcut in the C: drive)
and skip silently when it is missing.

## Dev hooks (debug builds only)

- `DBOX_AUTORUN="Name|/path/app.exe|args;Name 2|notepad|"` starts programs at launch, to
  exercise the error UI without clicking.
- `DBOX_AUTODROP="/path/a.exe;/path/b.zip"` simulates dropping files onto DBox. It runs again on
  every Rust rebuild in `tauri dev`.

## Pitfalls

- Always pass `WINEPREFIX` when running `wineserver -k`. Otherwise it targets `~/.wine`.
- A `tauri dev` rebuild restarts DBox. Running Windows programs survive, but they are adopted
  again as new windows.
- Free port 1420 (`lsof -ti tcp:1420 | xargs kill`) if vite does not start.
- The Accessibility permission is tied to the binary's signature. A rebuilt dev binary may need
  to be allowed again.
