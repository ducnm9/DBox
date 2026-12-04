# Wine runtime: CrossOver sources + DXMT

## Why build Wine

Plain Wine (including Wine Staging) cannot run Direct3D 11 games on macOS. macOS only offers
OpenGL 4.1, so Wine's renderer stops at feature level 9_3. [DXMT](https://github.com/3Shain/dxmt)
translates Direct3D 10/11 to Metal. It needs `winemac.drv` entry points that only CrossOver's Wine
exports (otherwise: "Wine has no exported symbols needed by DXMT"). CodeWeavers publishes the
CrossOver sources under the LGPL, so DBox builds Wine from them.

Apple's D3DMetal is not an option for a commercial product: its license allows non-commercial
redistribution only.

## Build

```bash
brew install mingw-w64 bison freetype gnutls sdl2 vulkan-headers
bash scripts/setup-wine.sh            # Wine Staging: source of the x86_64 support libraries
bash scripts/build-wine-cx.sh 26.2.0  # 30-60 min first time; log: log/build-wine-cx.log
bash scripts/install-dxmt.sh runtime/wine-cx-26.2.0 runtime/prefix-cx   # create-prefix.sh does this
```

Result: `runtime/wine-cx-26.2.0` (`wine-11.0`, exports `macdrv_functions`), with Wine Gecko 2.47.4
and Wine Mono 10.4.1. For releases, `packaging/build-runtime.sh` adds DXMT to a clean copy and
archives it (see [release.md](release.md)).

The recipe follows [srimanachanta/winecx-dist](https://github.com/srimanachanta/winecx-dist) and
[sowoky/osxEQL](https://github.com/sowoky/osxEQL), with these differences:

| Problem | Fix in `build-wine-cx.sh` |
|---|---|
| No Intel Homebrew (installing it needs sudo) | x86_64 libraries come from the Wine Staging build; headers come from ARM Homebrew (only the needed directories, since some ARM headers are architecture-specific) |
| `/usr/bin/clang` builds arm64 even under `arch -x86_64` | `CC="clang -arch x86_64"` |
| `--with-opengl` requires EGL (not on macOS) | Flag omitted; `winemac.drv` still builds OpenGL through CGL (D3D9 needs it) |
| configure records library names as `libfreetype.dylib (compatibility version …)`, so Wine cannot load FreeType/GnuTLS at run time | Set every library's install name to `@rpath/<versioned file>` before configure (`WINE_CHECK_SONAME` needs a `/` before the name) |
| The build tool `sfnt2fon` cannot load FreeType; SIP strips `DYLD_*` for `arch`/`make` | Symlink the libraries into the build directory (dyld searches the current directory) |
| Creating a C: drive opens the "Wine Mono Installer" dialog | Ship Gecko/Mono at the exact versions Wine asks for (`dlls/appwiz.cpl/addons.c`) |

## Measurements

M1 Max, macOS 27.2.1, `tests/dx/dxtest.c`. The fps numbers compare configurations; they do not
predict a specific game.

| Case | Wine Staging 11.21 | CrossOver 26.2.0 + DXMT v0.80 |
|---|---|---|
| D3D11 64-bit (windowed / fullscreen / borderless) | fails (9_3, crash) | **works, feature level 11_0**, ~120 fps (display refresh cap) |
| D3D11 32-bit | fails | **works, 11_0**, ~120 fps |
| GPU name seen by the program | "NVIDIA GeForce 6800" (fake) | **Apple M1 Max** (D3D11), "GeForce 8800 GTX" (D3D9) |
| D3D9 64-bit, 20000 triangles | 420 fps | **616-635 fps** |
| D3D9 32-bit, 5000 triangles | 55 fps; 4 tries: crash, pass, hang, hang | **stable 6/6**, but 15 fps |
| D3D9 32-bit, 20000 triangles | always hangs | passes, 4 fps |
| Compatibility suite (`tests/compat/apps.tsv`) | 8/11 | **9/11** (the 2 failures are deliberate) |

32-bit D3D9 on the CrossOver build scales with triangle count in both x87 and SSE2 builds. The
cost is moving vertex data from 32-bit to 64-bit through OpenGL, not x87 emulation. Real games
send less data per frame than this test (at 200 triangles it still reaches 339 fps).

The Wine Vulkan renderer (`WINE_D3D_CONFIG=renderer=vulkan`, via MoltenVK) was slower in every
case and hung on 32-bit D3D9, so DBox does not use it.

## Real programs

- **Garena + FC Online:** installer (27.7 GB zip, extracted in 52 s), Garena launcher, login, game
  lobby. It needed three compatibility rules, described in
  [research/fc-online-case-study.md](research/fc-online-case-study.md).
- `msync` (CrossOver's Mach-port synchronisation, `WINEMSYNC=1`) made no difference for FC Online,
  so DBox leaves it off. If you enable it, wineserver and every client must share the setting.

## Known limits

- **Running an .exe outside every virtual drive crashes CrossOver's Wine** (SIGSEGV, exit 139).
  DBox copies dropped files into the C: drive, and the test runner copies programs into
  `C:\dbox-tests\`. DBox reports this case as `wine_crash`.
- No Direct3D 12 (DXMT covers 10/11).
- **The runtime is x86_64 and needs Rosetta 2**, which Apple ends for general use in macOS 28.
  See [rosetta.md](rosetta.md).
- Each backend has its own C: drive, so apps installed under one are not visible under the other.

## Licenses

- Wine (CrossOver sources): LGPL-2.1-or-later. Releases ship the unmodified source location and
  this build script; see `THIRD_PARTY_NOTICES.md`.
- DXMT v0.80: MIT (the last release before the move to LGPL).
- x86_64 libraries from the Gcenx Wine Staging build: each under its own license (listed in
  `THIRD_PARTY_NOTICES.md`).
