# Rosetta 2 and macOS 28

DBox's Wine runtime and DXMT are built for **x86_64** and run on Apple Silicon through Rosetta 2.
Without Rosetta, DBox cannot run any Windows program.

## What Apple says

Source: Apple Support, "Using Intel-based apps on a Mac with Apple silicon"
(<https://support.apple.com/en-gb/102527>, page dated 22 September 2026).

- Rosetta is available on every Apple Silicon Mac running **macOS 27 or earlier**.
- Starting with **macOS 28**, Rosetta only works for certain older, unmaintained games that depend
  on Intel-based frameworks. Other Intel apps will no longer run.
- On macOS 27, opening an Intel app may show a warning that Intel app support is ending.
- Install Rosetta: open an Intel app and click Install when prompted, or run
  `softwareupdate --install-rosetta`. Both need an internet connection.
- The page does not mention kernel extensions, virtualization or AVX.

## What this means for DBox

| macOS | Status |
|---|---|
| 14 to 27 | Supported (needs Rosetta installed). Verified on 27.2.1. |
| 28 and later | **Expected not to work.** Apple's exception for old games is not something DBox can rely on. |

Do not upgrade to macOS 28 if you depend on DBox. This is the biggest long-term risk of the
project, not a bug that a release can fix.

## Rules for contributors

- Do not add features that need more x86_64-only components than the project already has.
- Keep the runtime build (`scripts/build-wine-cx.sh`, `packaging/build-runtime.sh`) reproducible,
  so the project can switch architecture without losing the recipe.
- Treat "works without Rosetta" as the long-term goal when choosing designs.

## Options to investigate (not started)

These are research items, not commitments. None is known to work on macOS today.

1. **Native arm64 Wine with an x86 translator.** Wine runs natively on arm64, but Windows x86/x64
   programs still need an instruction translator (for example FEX or Box64-style). Whether one can
   run inside a macOS process with Wine's memory layout needs testing.
2. **Arm virtual machine** running Linux or Windows on Apple's Virtualization framework. It
   costs more RAM and disk and loses the in-window desktop that DBox builds on.
3. **Watch other projects** (CrossOver, Gcenx builds, Whisky and similar) and follow whichever
   approach proves workable. DXMT would have to follow the same change of architecture.

## Checks DBox should do (planned)

- At startup, detect whether Rosetta is installed and show the install command if it is not.
- On macOS 28 or later, say clearly that Rosetta-based Windows support is not available.
- Warn before the user upgrades macOS (README and first-run screen).
