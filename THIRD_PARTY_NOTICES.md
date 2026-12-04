# Third-party notices

DBox releases embed a Wine runtime and several open-source components. Each keeps its own
license. This file lists them and explains where to get the corresponding source code.

The runtime lives in `DBox.app/Contents/Resources/runtime/wine-cx-<version>/`. Its exact
component versions are recorded in the `DBOX_RUNTIME` file in that directory.

## Wine (CrossOver sources)

- License: GNU Lesser General Public License, version 2.1 or later (LGPL-2.1-or-later).
- Version: Wine built from the CodeWeavers CrossOver 26.2.0 source release (reports `wine-11.0`).
- Source: <https://media.codeweavers.com/pub/crossover/source/crossover-sources-26.2.0.tar.gz>
  (only `sources/wine` is used). DBox does not modify the Wine sources. The exact build
  recipe (configure flags, library setup) is `scripts/build-wine-cx.sh` in the DBox repository.
- Written offer: on request, we provide the complete corresponding source for any Wine binary
  we distribute, for at least three years after the release that contained it.

## DXMT

- License: MIT. Version v0.80 (the last MIT-licensed release).
- Source: <https://github.com/3Shain/dxmt/releases/tag/v0.80>
- Installed files: `d3d11.dll`, `dxgi.dll`, `d3d10core.dll`, `winemetal.dll`, `winemetal.so`.
  The Wine originals are kept as `*.dll.wined3d`.

## Wine Gecko and Wine Mono

- Wine Gecko 2.47.4: Mozilla Public License 2.0. Source: <https://dl.winehq.org/wine/wine-gecko/2.47.4/>
- Wine Mono 10.4.1: MIT for Mono itself; bundled class libraries carry their own permissive
  licenses (listed in the Wine Mono distribution). Source:
  <https://github.com/wine-mono/wine-mono/releases/tag/wine-mono-10.4.1>

## Support libraries (x86_64)

Taken from the Wine Staging 11.21 build by Gcenx
(<https://github.com/Gcenx/macOS_Wine_builds/releases/tag/11.21>), which builds them from
MacPorts. Sources are available from the upstream projects below or from MacPorts.

| Library | License |
|---|---|
| Brotli | MIT |
| bzip2 | bzip2 license (BSD-style) |
| FreeType | FreeType License (FTL) or GPL-2.0, at your option |
| GMP | LGPL-3.0-or-later or GPL-2.0-or-later |
| GnuTLS | LGPL-2.1-or-later |
| ICU 76 | Unicode License v3 |
| libffi | MIT |
| libiconv / libcharset | LGPL-2.1-or-later |
| libidn2 | LGPL-3.0-or-later or GPL-2.0-or-later |
| libinotify-kqueue | MIT |
| libintl (gettext) | LGPL-2.1-or-later |
| libpcap | BSD-3-Clause |
| libpng | libpng License |
| libtasn1 | LGPL-2.1-or-later |
| libunistring | LGPL-3.0-or-later or GPL-2.0-or-later |
| libxml2, libxslt, libexslt | MIT |
| LZ4 | BSD-2-Clause |
| MacPorts legacy-support | BSD/MIT-style (see the project) |
| MoltenVK | Apache-2.0 |
| Nettle / Hogweed | LGPL-3.0-or-later or GPL-2.0-or-later |
| p11-kit | BSD-3-Clause |
| SDL2 | zlib |
| Vulkan loader | Apache-2.0 |
| XZ Utils (liblzma) | 0BSD / public domain |
| zlib | zlib |
| Zstandard | BSD-3-Clause (or GPL-2.0) |

## Bundled Windows application installers

DBox.app ships the unmodified official installers listed in `packaging/apps.lock` (exact URL
and SHA-256 of each file) so they install without a network connection. DBox runs them inside
its virtual C: drive; it does not modify them.

- Mozilla Firefox 161.0.1 (Vietnamese, win64): Mozilla Public License 2.0. Source:
  <https://archive.mozilla.org/pub/firefox/releases/161.0.1/source/>. "Firefox" is a trademark
  of the Mozilla Foundation; DBox redistributes the unmodified build.
- 7-Zip 25.01 (x64): GNU LGPL 2.1-or-later, with the unRAR restriction and BSD-3-Clause parts
  as described in the 7-Zip `License.txt`. Source: <https://www.7-zip.org/download.html>.
- Notepad++ 8.9.9.1 (x64): GNU GPL 3.0-or-later. Source:
  <https://github.com/notepad-plus-plus/notepad-plus-plus/tree/v8.9.9.1>. On request we also
  provide the corresponding source for the exact installer we ship.

## DBox application

- Tauri 2 and its Rust and JavaScript dependencies: MIT or Apache-2.0 (see
  `ui/src-tauri/Cargo.lock` and `ui/package-lock.json` for the full list).

## Not included

DBox does not ship Apple's D3DMetal (Game Porting Toolkit), whose license allows only
non-commercial redistribution, or any Microsoft Windows components.
