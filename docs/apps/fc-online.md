# FC Online (Garena, Vietnam)

| | |
|---|---|
| Status | **Playable**: one full match ran smoothly with the DXMT rule below (2026-12-05, DBox 0.2.0+, runtime cx-26.2.0 + DXMT v0.80). Before the rule the game froze in 3D scenes (GPU hang). |
| Install | Drop `GarenaPC_FCOVN_<id>_Installer_<date>.zip` (27.7 GB) onto DBox. Garena installs to `C:\Program Files (x86)\Garena`, the game to `C:\Garena\Games\32837` (about 28 GB, real files in `mojitodata\`). The extracted installer can be deleted afterwards. |
| Executables | `Garena.exe` (launcher, embedded Chromium `gxxcef.exe`), `gxxsvc.exe` (Garena service), `fclauncher.exe` (Themida-protected), `fczf.exe` (the game; shows as `-garenaToken` in `ps`), `cefproczf.exe` (in-game web views) |
| Anti-cheat | XIGNCODE3: `XIGNCODE\xcoronahost.xem`, `Xigncode\xxd-0.xem` |
| Graphics | Direct3D 11, 64-bit, fixed 1280x752 window |

## How to run

1. Open **Garena** from the DBox desktop and log in.
2. Open FC Online and press **Chơi** (PLAY).
3. The game opens as a window inside DBox (the frame grows to fit it).

Always start from Garena's PLAY button. Replaying an old `fclauncher.exe` command line uses
expired tokens, and the game shows "Hết phiên đăng nhập" (session expired) and closes.

## DBox rules that apply

| Rule | Why | Code |
|---|---|---|
| `--disable-gpu --disable-gpu-compositing` for Garena | CEF GPU compositing renders a black content area | `importer::compat_args` |
| Bundled VC++ runtime `native,builtin` for `fclauncher.exe`, `fczf.exe`, `cefproczf.exe` | Themida fails with Wine's builtin runtime: the launcher spins at 99% CPU with no window | `importer::bundled_vc_runtime` |
| `customoptions.ini` `FULLSCREEN=0`, rewritten every 10 s | The game writes fullscreen after PLAY; fullscreen covers the Mac screen and goes black | `importer::WINDOWED_RULES` |
| `EmulateModeset=y` (all apps) | Mode changes stay virtual; the Mac display never changes | `main::ensure_crash_config` |
| `dxmt.conf` next to `fczf.exe`: `d3d11.preferredMaxFrameRate = 60`, `dxmt.shaderMetalVersion = 310` | With Metal 3.2 shaders the game hung the GPU: frame stopped, GPU at 99% until the game was killed, thread `dxmt-finish-thr` in `waitUntilCompleted`, last GPU submission minutes old. 310 removed it; 60 gives even pacing | `importer::DXMT_RULES` |
| Process recognised by executable, frame grows for fixed-size windows | `fczf.exe` has no exe name in `ps`; its window is larger than the frame | `dock.rs` |

Full investigation: [../research/fc-online-case-study.md](../research/fc-online-case-study.md).

## Known issues

- **After quitting, Garena leaves orphan processes** (`gxxsvc.exe`, `services.exe`, `svchost.exe`…).
  DBox shows "không còn phản hồi" with **Đóng chúng**. A clean shutdown of Garena's service
  should be part of DBox's quit flow.
- **Window size is fixed at 1280x752.** On a 1728-point-wide Retina screen the game uses about
  three quarters of the width.
- Enabling fullscreen in the game's own settings still makes that session fullscreen (the Mac
  display mode no longer changes). The next launch is windowed again.
- **Killing a frozen game leaves XIGNCODE3 running** (`xcoronahost.xem` at ~100% CPU, `xxd-0.xem`). The next launch fails with `E0191014` "Blocked due to the game client being run multiple times". DBox detects them (`importer::LEFTOVER_RULES`) about 30-40 s after the game and `fclauncher.exe` are gone, and shows a notice with **Đóng chúng**.
- Not tested: audio, game controllers, long sessions. The Linux community port
  reports in-match freezes on older Wine versions; watch for that.

## Optimisation ideas

| Idea | Expected gain | Status | Result |
|---|---|---|---|
| Play a full match; check for freezes | Know where we stand | Done 2026-12-05 | Froze twice (GPU hang) with defaults; one smooth match after the DXMT rule |
| `dxmt.shaderMetalVersion = 310` | Avoid the GPU hang | Kept | No freeze in one full match |
| `d3d11.preferredMaxFrameRate = 60` | Even frame pacing | Kept | Not measured separately |
| Larger window: set `SCREEN_WIDTH`/`SCREEN_HEIGHT` in `customoptions.ini` to a size that fits the screen (e.g. 1600x900) and add it to the windowed rule | Bigger, sharper picture | To do | |
| Retina: try `RetinaMode=y` (winemac) with a matching game resolution | Sharper text and UI | To do | |
| DXMT shader cache in a fixed path (`DXMT_SHADER_CACHE_PATH`) | Fewer stutters on first scenes | To investigate | Cache now in `$(getconf DARWIN_USER_CACHE_DIR)dxmt/fczf.exe/`, `shaders_310.db` and `shaders_320.db` |
| One-click "FC Online" desktop icon that opens Garena straight to the game page | Fewer steps | Idea | |
| Close Garena's service cleanly when DBox quits | No orphan processes | To do | |
| `WINEMSYNC=1` (CrossOver Mach-port sync) | Lower CPU in sync-heavy code | Tried | No effect on the launcher deadlock; not tested for in-match performance |
| Allocate above 4 GB for high-entropy-VA programs (ntdll patch) | Was a fix candidate for Themida | Tried, reverted | Not the cause; not needed |

## How to test

1. Start Garena from DBox, log in, press PLAY.
2. Check `ps -axo pid,pcpu,comm`: `fclauncher.exe` should drop to low CPU within a minute, and
   `-garenaToken` (the game) should appear.
3. The window "FC ONLINE" should be inside the DBox frame, on the DBox taskbar, not fullscreen.
4. `~/Library/Logs/DBox/dbox.log` shows the applied rules (`[compat]` lines).
5. For performance work, record fps in the same match mode before and after a change.
6. During a match (or a freeze, before closing anything): `python3 scripts/game-probe.py fczf.exe`.
   Workflow: `.kiro/skills/game-tuning/`.
