# Review: DirectX support and UX (December 2026)

Test machine: Apple M1 Max, macOS 27.2.1, Wine Staging 11.21 (Gcenx, x86_64 through Rosetta 2).
Test program: `tests/dx/dxtest.c` (see `tests/dx/build.sh`, `tests/dx/run-matrix.sh`). It draws
spinning triangles, reports fps every second, and exits. The fps numbers compare
configurations; they do not predict a specific game.

> **Status since this review:** Direct3D 11 works with Wine built from the CrossOver sources plus
> DXMT ([../wine-runtime.md](../wine-runtime.md)). The `Z:` drive is gone, drag-and-drop install
> exists, Start Menu shortcuts appear on the desktop, and fullscreen games stay windowed. The
> remaining items are marked below.

## 1. DirectX on Wine Staging (OpenGL renderer)

| Program | API | Mode | Result |
|---|---|---|---|
| 64-bit, 5000 triangles | D3D9 | windowed | 948 fps |
| 64-bit, 5000 triangles | D3D9 | exclusive fullscreen | 817 fps |
| 64-bit, 5000 triangles | D3D9 | borderless fullscreen | 703 fps |
| 64-bit, 2000 triangles | D3D9 | windowed | 1108 fps |
| 32-bit SSE2, 2000 triangles | D3D9 | windowed | 302 fps |
| 32-bit x87 (default), 2000 triangles | D3D9 | windowed | 134 fps |
| 32-bit, 5000 triangles | D3D9 | windowed | 55 fps when it runs; 4 tries: crash, pass, hang, hang |
| 32-bit, 20000 triangles | D3D9 | windowed | always hangs |
| 64-bit | D3D11 | any | **fails**: only feature level 9_3, shader model 4.0 cannot be created, hangs |

Wine's Vulkan path (`WINE_D3D_CONFIG=renderer=vulkan`, via MoltenVK) was worse: D3D9 64-bit only
117 fps, D3D9 32-bit hung 4 times out of 4, and D3D11 was still 9_3 and hung.

### Conclusions

1. **64-bit D3D9 works well**, windowed and fullscreen.
2. **32-bit programs are slow and unstable.** This matters most for older games, most of which
   are 32-bit.
   - About 3.7x slower than 64-bit even with SSE2: every DirectX call crosses Wine's 32-to-64-bit
     (WoW64) layer.
   - x87 floating point (the default for old 32-bit compilers) costs another 2x: Rosetta 2
     emulates x87 slowly.
   - Random crashes and hangs with large vertex data. The same happens without DBox running, so it
     is a Wine issue. Hypothesis (unverified): OpenGL buffers mapped outside the 4 GB range that
     32-bit code can address.
3. **D3D11 cannot work on plain Wine on macOS.** macOS only has OpenGL 4.1, so Wine stops at
   feature level 9_3; D3D11 games need 10_0/11_0 or later. A D3D11-to-Metal layer is required.
4. **Programs see the GPU as "NVIDIA GeForce 6800"** (a 2004 card). Wine does not recognise the
   "Apple" OpenGL vendor and reports a placeholder, so games with minimum-GPU checks may refuse to
   start. The Vulkan path reports "Apple M1 Max" correctly.

### Options for D3D11

| Option | License | Status |
|---|---|---|
| DXMT ([3Shain/dxmt](https://github.com/3Shain/dxmt)) | MIT up to v0.80, LGPL after: can be bundled | **Chosen.** Requires Wine from the CrossOver sources; works at feature level 11_0 |
| DXVK-macOS ([Gcenx/DXVK-macOS](https://github.com/Gcenx/DXVK-macOS)) | zlib: can be bundled | Not tried. Old (DXVK 1.10 based) |
| D3DMetal (Apple GPTK) | Non-commercial only | Cannot be bundled. Internal testing only |

## 2. Features and UX

### Fixed during the review

| Bug | Cause | Fix |
|---|---|---|
| Programs started by a Unix path (every installed app, games) were **not adopted into the frame** | `dock.rs` only matched process names like `C:\...` | Match any name ending in `.exe` (later: match the Wine executable itself) |
| Borderless windows (Firefox, game launchers) were **not adopted** | Their role is `AXUnknown`, filtered like menus and tooltips | Accept them if they are the main window (`AXMain`), large enough and on screen |
| Firefox and Notepad++ showed as **installed** but opened File Manager | An installer in `dl/` counted as installed | Installed only when the `.exe` exists in the C: drive |
| Command Prompt **opened no window** | `cmd` runs headless with output to the log | Use `wineconsole` |

### Open issues, by priority

**High**
1. ~~`Z:` maps to `/`~~ (fixed: removed, files are copied in).
2. **Installing an app freezes DBox.** `provision` runs synchronously on the main thread; Firefox
   takes about a minute, during which the UI and window raising stop. Run it in the background
   with progress.
3. **Borderless windows larger than the frame overflow it** (Firefox 1288x979 in a 1280x724 frame):
   Wine refuses to resize them through Accessibility. Fixed-size game windows now grow the frame
   instead.
4. ~~No way to install the user's own `.exe`~~ (fixed: drag and drop).

**Medium**
5. "My Computer" opens Wine's Windows 3.1-style File Manager, unlike the rest of the UI. A
   Windows 11-style explorer drawn by DBox would match.
6. ~~No desktop shortcut after installing~~ (fixed: desktop and Start Menu shortcuts are shown).
7. "C: drive" opens Finder (outside DBox). "Recycle Bin" only says "empty".
8. No context menu, no search in the Start menu.
9. Taskbar buttons are text only (no app icon); long names like `C:\windows\system32\cmd.exe`.
10. About 0.5 s after clicking the DBox desktop, activation passes to the Windows program, so the
    menu bar often says "Wine" and Cmd+Q belongs to the Windows program. Quit DBox with the red
    button.

**Low (polish)**
11. The translucent shape on the right of the desktop looks like a rendering glitch.
12. Emoji icons look inconsistent and unprofessional.
13. Each Windows program has its own icon in the Dock and in Cmd+Tab.

### Verified working

- UniKey 4.6 (Vietnamese text in its UI renders correctly; fixed-size window centred).
- Firefox (after install), adopted into the frame.
- Command Prompt, Notepad, File Manager, Minesweeper.
- Start menu, app list, installed state.
- Window management regression suite (13/13: placement, follow frame, stay in frame, taskbar,
  minimize/restore, controlled quit).
