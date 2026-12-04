# Logging and debugging

## Overview

| Layer | What it does | Source |
|---|---|---|
| 1. Per-run log | One log file per program launch, with context in the header | `ui/src-tauri/src/apprun.rs` |
| 2. Run tracking | Detects first window, exit, crash, failure to start, no window | `apprun.rs` |
| 3. Known errors | Turns Wine error lines into plain messages; compatibility runner | `apprun.rs` (`match_line`), `compat.rs` |
| 4. Diagnostics and reports | Runs a program with verbose Wine channels; exports a bug report with personal data removed | `apprun.rs` (`diag_preset`), `report.rs` |
| 5. DBox log | `dbox.log` with levels and rotation; UI JavaScript errors go there too | `dlog.rs` |
| + Orphans | Finds Windows programs whose wineserver is gone | `orphan.rs` |

## Where the logs are

| File | Contents |
|---|---|
| `~/Library/Logs/DBox/dbox.log` | DBox events: launches and results, quit, orphans, compatibility rules applied, UI errors. Rotates at 2 MB (`dbox.1.log`, `dbox.2.log`). |
| `~/Library/Logs/DBox/apps/<app>-<time>.log` | One file per launch. The 20 newest are kept, up to 5 MB each (100 MB in diagnostic mode). |
| `~/Library/Logs/DBox/apps/<app>-chandoan-<time>.log` | A diagnostic-mode run. |
| `~/Library/Logs/DBox/apps/<app>-<time>.sample.txt` | Stack sample (`sample`), taken automatically when a program has run 30 s without a window. |
| `~/Library/Logs/DBox/scripts/` (release) or `log/` (dev) | Output of the setup scripts. |
| `~/Downloads/DBox-bao-cao-<time>.zip` | Bug report (see below). |

The DBox log level defaults to `info`. `DBOX_LOG=debug` adds every Windows window that `dock.rs`
inspects (process, role, size, position, adopted or not).

## In the UI

- **Taskbar notice** when a program crashes, fails to start or opens no window, with **Xem log**
  (open in Console) and **Báo cáo** (export a report for that run).
- **Orphans:** "… không còn phản hồi (Wine đã dừng giữa chừng)" with **Đóng chúng** (close them).
- **Right-click an app icon › Mở ở chế độ chẩn đoán** runs it in a diagnostic preset (table below).
- **Start menu › Báo cáo lỗi** exports a report covering the last 5 runs.

## Reading a run log

```
# DBox: Game thử 32-bit
# thời gian   : 2026-12-04 10:21:02 +0700
# lệnh        : /…/tests/crash/crashtest32.exe segv
# macOS       : 27.2.1 (26B131), Apple M1 Max
# Wine        : wine-11.0 (…/bin/wine)
# exe         : x86, DLL đồ hoạ: (không import trực tiếp)      <- 32/64-bit, DirectX DLLs imported
# imports     : kernel32.dll …                                 <- DLLs needed at load time
# WINEDEBUG   : err+all,fixme-all                              <- the Wine environment actually used
# ----------------------------------------------------------------------
[DBox] lưu ý: App 32-bit: …                                     <- inferred from the .exe before launch
[DBox] có cửa sổ sau 1.0 giây                                   <- time to first window
wine: Unhandled page fault on write access to 00000000 …       <- real Wine output
[DBox] phát hiện: App bị crash (…)                             <- recognised error
[DBox] kết thúc sau 7 giây, mã thoát Some(5), trạng thái Some(Crashed)
```

Lines starting with `[DBox]` are written by DBox. Everything else is Wine or program output.

## Run states

| State | Meaning |
|---|---|
| `starting` | Running, no window yet |
| `running` | Has a window |
| `no_window` | Over 30 s without a window (hung or background). A stack sample is taken. |
| `exited` | Exited. An `exit_code` finding is still added if it had a window and exited with an error code. |
| `crashed` | Crashed, or called a Windows function Wine does not implement |
| `failed` | Missing DLL or .NET, broken C: drive, or an error exit before any window |

When DBox closes a program itself (quit, test runner), the exit code is not an error
(`closed_by_dbox`).

## Recognised errors

Each pattern comes from a real log line or the Wine source, and is covered by the test
`nhan_dien_loi_tu_log_that`.

| Kind | Signature | Message |
|---|---|---|
| `missing_api` | `unimplemented function KERNEL32.dll.X` | The program calls Windows function X, which Wine lacks |
| `missing_dll` | `import_dll Library X.dll (…) not found` | X.dll is missing; suggests the Visual C++ / .NET / DirectX runtime by name |
| `missing_mono` | `Wine Mono is not installed` | .NET program without Wine Mono |
| `broken_prefix` | `wine: could not load kernel32.dll` | Broken C: drive |
| `load_fail` | `err:module:… could not load X, status …` | DLL present but failed to load |
| `crash` | `Unhandled page fault` / `Unhandled exception` / `Unhandled stack overflow` / `err:seh:… unable to dispatch exception` | Crash |
| `wine_diag` | `err:winediag:…` | Wine configuration warning |
| `exit_code` | Non-zero exit | Exited with error code N |
| `wine_crash` | Wine process killed by a signal (SIGSEGV…), unless DBox closed it | Wine stopped abruptly |
| `no_window` | 30 s without a window | Possibly hung or running in the background |
| `dx11` | Imports `d3d10/11.dll` on the staging backend, or `d3d12.dll` | Not supported; suggests the cx backend |
| `arch32` | 32-bit exe | Slower; D3D9 may be unstable |

**Adding an error:** take the exact Wine log line, add a branch to `match_line` (`apprun.rs`), add
the line to the test `nhan_dien_loi_tu_log_that`, and add the kind to `ORDER` in `ui/src/main.js`
if it needs display priority.

## Diagnostic presets

| Preset | WINEDEBUG | Use for |
|---|---|---|
| Crash / won't open | `err+all,fixme-all,+seh,+loaddll,+module` | Crashes, nothing opens, missing DLLs |
| Graphics | `err+all,fixme-all,+d3d,+dxgi,+d3d9,+d3d11,+opengl` | Black screen, rendering glitches |
| Audio | `err+all,fixme-all,+dsound,+mmdevapi,+winmm,+coreaudio` | No sound |
| Network | `err+all,fixme-all,+winsock,+winhttp,+wininet,+secur32,+crypt` | Login or connection failures |

A preset applies to one run. Logs can be large (capped at 100 MB).

## Bug report (zip)

`system.txt` (macOS, chip, RAM, Rosetta, Wine, C: drive, drive mappings, relevant registry keys),
`runs.json` (recent runs), `windows.json` (open windows), `apps/` (logs and stack samples),
`dbox.log`. Before zipping, the home directory becomes `~` and the user name becomes `<user>`,
including in file names.

## Orphans

A Windows process is an orphan when it uses the wineserver directory of a DBox C: drive
(`/tmp/.wine-<uid>/server-<dev>-<inode>/`, checked with `lsof`) and either:
- no wineserver is alive for that C: drive (the `socket` file is not trusted, because it survives a
  hard kill), or
- it started before the current wineserver (Wine processes cannot reconnect to a new server).

DBox checks every 10 s. Processes of other Wine installations are ignored.

## Low-level techniques that worked

- **Busy process, no window:** `sample <pid> 3` shows where each thread spins. For Windows code,
  attach with `lldb -p <pid>` (works under Rosetta), `thread list`, then `register read` and
  `x/8i $pc` on the spinning thread. Always `detach`: a killed debug session leaves the process
  stopped (`TX` in `ps`) until its `debugserver` is killed.
- **Exception flow:** `WINEDEBUG=+seh,+timestamp` lists every exception and every vectored handler
  call. A `calling handler` line without a matching `returned` means the handler never came back.
- **Memory layout:** `WINEDEBUG=+virtual` logs every allocation (`map_view got mem …`). Compare a
  faulting address with recent allocations.
- **Who owns a window:** `CGWindowListCopyWindowInfo` gives the owner pid. `ps -o comm=` may show a
  command-line fragment instead of the exe name.
- **Dumping unpacked code:** `lldb -p <pid> -o "memory read --force --binary --outfile f.bin <start> <end>"`,
  then `objdump -D -b binary -m i386:x86-64 --adjust-vma=<start>`.

`docs/research/fc-online-case-study.md` walks through a full investigation using these.

## Known limits

- winedbg does not write a backtrace to the log: only the fault address.
- Direct3D 11 failures leave no trace in Wine's log. DBox infers them from the `d3d11.dll` import,
  so programs that load DirectX dynamically are not flagged.
- Built-in commands (`notepad`) run through `start.exe`, so the exit code is `start.exe`'s.
- Bug reports are saved locally only.
