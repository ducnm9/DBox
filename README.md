<p align="center">
  <img src="assets/icon.png" alt="DBox logo" width="128" height="128">
</p>

<h1 align="center">DBox</h1>

<p align="center"><em>Game virtualization for Mac. Windows apps and games on Apple Silicon, without a Windows license or a virtual machine.</em></p>

<p align="center">
  <img src="assets/banner.jpg" alt="DBox: Game Virtualization for Mac" width="720">
</p>

DBox runs Windows apps and games on Apple Silicon Macs without a Windows license or a virtual
machine. It opens a Windows-style desktop in a Mac window. Each Windows program runs through Wine
in its own window, which DBox keeps inside its frame and lists on its taskbar.

Verified on an M1 Max with macOS 27.2: Notepad++, Firefox, UniKey, the Garena launcher, and
FC Online (Themida-protected launcher, XIGNCODE3 anti-cheat, Direct3D 11) from login to the lobby.

## Features

- **Windows desktop in a Mac window:** desktop icons, Start menu, taskbar, and controlled quit.
  Quitting asks every Windows program to close first, so games and documents can save.
- **Windows inside the frame:** DBox uses the macOS Accessibility API to place, move, minimize and
  raise Wine's windows together with the DBox frame.
- **DirectX 9/10/11:** Wine built from the CrossOver sources plus [DXMT](https://github.com/3Shain/dxmt),
  which translates Direct3D 10/11 to Metal. D3D9 goes through Wine's OpenGL renderer.
- **Install by drag and drop:** drop an `.exe`, `.msi`, `.zip` or folder onto DBox. Installers
  run, and portable apps land on the Windows desktop.
- **Isolated C: drive:** the Mac disk is not mapped as a Windows drive (no `Z:`).
- **Compatibility rules:** for example, DBox disables GPU compositing for apps built on embedded
  Chromium, uses the VC++ runtime that ships with an app, and keeps known games in windowed mode.
  It never lets an app change the Mac display mode.
- **Diagnostics:** a log for every run, recognised Wine errors explained in the UI, a diagnostic
  mode per app, and an exportable bug report with personal data removed.

## Install

1. Download `DBox-<version>-macos-arm64.dmg` from the releases page.
2. Drag **DBox** onto **Applications**, then open it.
3. Install Rosetta 2 if needed: `softwareupdate --install-rosetta --agree-to-license`.
4. Grant DBox **Accessibility** access when asked (System Settings › Privacy & Security).
5. DBox checks the Mac on first launch (Rosetta, Accessibility, free space) and creates the
   virtual C: drive by itself. It then offers optional apps (Firefox, 7-Zip, Notepad++). Reopen
   it any time from **Start › Thiết lập** (Setup).

If the build is not notarized, macOS blocks the first launch. Right-click DBox › Open, or run
`xattr -dr com.apple.quarantine /Applications/DBox.app`. See `packaging/README-FIRST.txt`.

### Accessibility permission

DBox needs the macOS **Accessibility** permission to keep Windows windows inside its frame.

1. In the setup window, click **Cấp quyền…** (Grant) or **Mở Cài đặt** (Open Settings).
2. Turn on **DBox** under System Settings › Privacy & Security › Accessibility.
3. The setup window checks again every few seconds. Click **↻ Kiểm tra lại** to check at once.

If DBox is switched on but the setup window still shows a red mark, the list may hold an entry
from an older build (builds are ad-hoc signed, so each one has a different signature):

1. Click **Đặt lại quyền** (Reset permission) and grant it again, or
2. Click **Khởi động lại DBox** (Restart DBox), or
3. Remove DBox from the Accessibility list with the **−** button, add it back, and reopen DBox.

You can close the setup window with **Đóng** / **Để sau** (Later) and reopen it from
**Start › Thiết lập**. Without this permission DBox still starts, but Windows windows are not
placed inside the frame.

**Requirements:** Apple Silicon Mac (M1 or later), macOS 14 to 27, Rosetta 2, about 2 GB of disk
for DBox plus whatever your apps need (FC Online needs about 45 GB). The UI is in Vietnamese.

> **Warning: macOS 28.** Apple says Rosetta 2 stops working for most Intel apps from macOS 28.
> DBox's runtime is x86_64, so it is expected to stop working there. Do not upgrade if you rely
> on DBox. Details: [docs/rosetta.md](docs/rosetta.md).

> **Personal research and education only.** DBox is an experiment, provided as is, with no
> warranty. Running games through Wine can break a publisher's terms and get accounts banned.
> Read [DISCLAIMER.md](DISCLAIMER.md) before use.

## Build from source

```bash
bash scripts/check-deps.sh                  # Apple Silicon, Rosetta, Homebrew, disk space
bash scripts/setup-wine.sh                  # Wine Staging 11.21 into runtime/ (~230 MB)
brew install mingw-w64 bison freetype gnutls sdl2 vulkan-headers
bash scripts/build-wine-cx.sh               # Wine from the CrossOver sources (30-60 min)
cd ui && npm install && npm run tauri dev   # run DBox from the repo
```

`docs/development.md` covers the scripts, tests and dev hooks. `docs/release.md` covers
packaging, signing and the CI/CD pipeline.

## Repository layout

```
ui/                 DBox app (Tauri 2: Rust in ui/src-tauri, HTML/JS in ui/src)
scripts/            Wine engine scripts (setup, build, prefix, launch); shipped inside DBox.app
apps/catalog.tsv    free apps offered in the Start menu
packaging/          release scripts: runtime archive, app bundle, DMG, signing
tests/              DirectX and crash test programs, compatibility list
docs/               architecture, development, release, debugging, research
.github/workflows/  CI, runtime build, release
```

These are local and git-ignored: `runtime/` (Wine builds and virtual C: drives), `dl/`
(downloads), `log/` and `dist/` (release output).

## Documentation

| Document | Contents |
|---|---|
| [docs/architecture.md](docs/architecture.md) | Components, window management, data locations, compatibility rules |
| [docs/development.md](docs/development.md) | Dev setup, scripts, tests, dev hooks |
| [docs/release.md](docs/release.md) | Versioning, packaging, signing, notarization, CI/CD |
| [docs/debugging.md](docs/debugging.md) | Logs, run states, recognised errors, diagnostic mode, bug reports |
| [docs/rosetta.md](docs/rosetta.md) | Rosetta 2 dependency, macOS 28 risk, options |
| [DISCLAIMER.md](DISCLAIMER.md) | Intended use, no warranty, legal and account risks |
| [docs/wine-runtime.md](docs/wine-runtime.md) | Building Wine from the CrossOver sources, DXMT, benchmarks |
| [docs/apps/](docs/apps/) | Per-app notes: status, applied rules, known issues, optimisation ideas |
| [docs/research/](docs/research/) | Market and licensing research, DirectX/UX review, FC Online case study |
| [CHANGELOG.md](CHANGELOG.md) | Release notes |
| [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) | Licenses of the embedded components |

## Limits

- DBox runs what Wine runs. It is not a virtual machine and contains no Windows code.
- Kernel-mode anti-cheat drivers do not run under Wine. DBox does not try to bypass anti-cheat.
- No Direct3D 12 yet (DXMT covers 10/11).
- Wine is not a security sandbox. Windows programs run as your macOS user.
- DBox depends on Rosetta 2 to run x86/x64 Windows code. Apple ends general Rosetta support in
  macOS 28, so DBox supports macOS 14 to 27 only ([docs/rosetta.md](docs/rosetta.md)).
