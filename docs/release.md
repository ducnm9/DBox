# Release process

A release is one DMG, `DBox-<version>-macos-arm64.dmg`, containing `DBox.app` with the Wine
runtime embedded (about 1 GB installed, 360 MB compressed). Users need nothing else except
Rosetta 2.

## Pieces

| File | Role |
|---|---|
| `packaging/release.env` | Pinned versions: CrossOver sources, DXMT, Wine Staging, runtime archive name and sha256 |
| `packaging/build-runtime.sh` | Builds Wine (or reuses it with `--reuse`), installs DXMT into a clean copy, writes `DBOX_RUNTIME`, creates `dist/dbox-runtime-<id>-macos-x86_64.tar.xz` |
| `packaging/package-app.sh` | Builds the Tauri app, embeds `scripts/`, `apps/`, the runtime and the notices, signs inside-out, creates the DMG, optionally notarizes |
| `packaging/entitlements.plist` | Hardened-runtime entitlements for Developer ID builds (JIT, unsigned executable memory, library validation off: Wine needs all three) |
| `packaging/README-FIRST.txt` | Copied into the DMG: install, Gatekeeper, permissions, data locations |
| `.github/workflows/ci.yml` | On push and PR: shell syntax, test programs, frontend build, unit tests, release build |
| `.github/workflows/runtime.yml` | Manual: builds the runtime and publishes it under the release tag `runtime-<id>` |
| `.github/workflows/release.yml` | On tag `v*`: tests, downloads the pinned runtime, packages, signs/notarizes when secrets exist, publishes the GitHub release |

The runtime is built separately because a Wine build takes 30-60 minutes and changes rarely.
App releases download the pinned archive and verify its sha256.

## Versioning

DBox uses semantic versioning. The version appears in three files, which must match:
`ui/src-tauri/tauri.conf.json`, `ui/src-tauri/Cargo.toml` and `ui/package.json`. The release
workflow refuses a tag that does not match `tauri.conf.json`. Each release has a section in
`CHANGELOG.md`, which becomes the release notes.

## Cutting a release

1. Update the version in the three files and add a `## [x.y.z] - date` section to `CHANGELOG.md`.
2. If the runtime changed (new CrossOver or DXMT version in `release.env`): run the **Build Wine
   runtime** workflow, copy the sha256 from its summary into `RUNTIME_SHA256`, and commit.
3. Tag and push: `git tag vX.Y.Z && git push origin vX.Y.Z`.
4. The **Release** workflow publishes the DMG, its `.sha256` and `THIRD_PARTY_NOTICES.md`.

## Building locally

```bash
bash packaging/build-runtime.sh --reuse     # or without --reuse for a full Wine build
bash packaging/package-app.sh               # ad-hoc signed DMG in dist/
SIGN_IDENTITY="Developer ID Application: …" NOTARY_PROFILE=dbox-notary bash packaging/package-app.sh
```

`SKIP_UI_BUILD=1` reuses the last Tauri build. A locally built runtime has a different sha256 from
the CI one. Keep `RUNTIME_SHA256` in `release.env` matched to the archive that is published.

## Signing and notarization

Without signing secrets, the workflow signs ad hoc. The DMG works, but other Macs show a
Gatekeeper warning on first launch, and macOS asks for the Accessibility permission again after
every update. For public releases, configure these repository secrets:

| Secret | Value |
|---|---|
| `MACOS_CERTIFICATE_P12` | base64 of a *Developer ID Application* certificate (.p12) |
| `MACOS_CERTIFICATE_PASSWORD` | its password |
| `MACOS_SIGN_IDENTITY` | e.g. `Developer ID Application: Example Ltd (TEAMID)` |
| `APPLE_ID`, `APPLE_TEAM_ID`, `APPLE_APP_PASSWORD` | Apple ID, team ID and an app-specific password for `notarytool` |

`package-app.sh` signs every Mach-O file in the runtime first, then the app, with the hardened
runtime and `entitlements.plist`. It then signs, notarizes and staples the DMG.

## Verifying a build

1. `codesign --verify --strict --deep DBox.app`
2. Run the bundled binary in compatibility mode against a throw-away home directory. This
   exercises the release paths without touching your own data:
   ```bash
   export HOME=/tmp/dbox-home RUNTIME_DIR="$HOME/Library/Application Support/DBox/runtime" \
          LOG_DIR="$HOME/Library/Logs/DBox/scripts" DL_DIR="$HOME/Library/Application Support/DBox/downloads" \
          DBOX_CX_WINE=DBox.app/Contents/Resources/runtime/wine-cx-26.2.0/bin/wine
   bash DBox.app/Contents/Resources/scripts/create-prefix.sh
   DBox.app/Contents/MacOS/dbox --compat tests/compat/apps.tsv --out /tmp/compat.jsonl
   ```
3. Open the app once: setup, Accessibility prompt, a program opening inside the frame, quit.

## License obligations

Wine is LGPL-2.1-or-later. Every release must keep `THIRD_PARTY_NOTICES.md` (shipped in the app
and the DMG) and must keep the corresponding source available: the unmodified CrossOver source
archive plus `scripts/build-wine-cx.sh`. If this repository is private, publish the build script
with each runtime release, or honour the written offer in the notices. Do not add Apple's
D3DMetal (non-commercial redistribution only).
