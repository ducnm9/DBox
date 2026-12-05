# Knob catalogue

Per-game scope first: a knob should reach only the game it is for. Background and sources:
`docs/research/wine-customization-report.md`, `docs/research/performance-optimization.md`.

## DXMT (D3D10/11 → Metal)

DXMT reads `dxmt.conf` from the process working directory (the game folder; probe prints it).
Wrap keys in `[<exe>]` so only that exe uses them. Env vars (`DXMT_*`) may not reach a game
started by a launcher, so prefer the file. Line `Found config file: dxmt.conf` in the DBox app
log proves it loaded.

| Key | Values | Use for |
|---|---|---|
| `d3d11.preferredMaxFrameRate` | divisor of refresh rate: 30/40/60/120 | Uneven pacing, heat. FC Online: 60 |
| `dxmt.shaderMetalVersion` | `310`, `320` | GPU hang or wrong rendering from a shader. FC Online: 310 fixed the hang |
| `d3d11.sampleNaNToZero` | `True` | Flickering/black pixels, NaN texture coords |
| `d3d11.defuseFma` | `True` | Precision artefacts (z-fighting, shimmering) |
| `d3d11.ignoreMapFlagNoWait` | `True` | Hitches/crash around buffer maps |
| `d3d11.metalSpatialUpscaleFactor` | 1.0–2.0, needs env `DXMT_METALFX_SPATIAL_SWAPCHAIN=1` | CPU-bound: render lower, upscale on GPU |
| `dxgi.customVendorId`, `dxgi.customDeviceId`, `dxgi.customDeviceDesc` | hex, string | Game refuses the GPU or picks a bad preset |
| `dxgi.forceSDR` | `True` | Washed-out HDR |
| `dxgi.handleAltTab` | `True` | Exclusive fullscreen Alt/Cmd+Tab trouble |

Env only: `DXMT_LOG_LEVEL` (debug logs), `DXMT_SHADER_CACHE=0` (rule out a bad cache),
`DXMT_SHADER_CACHE_PATH`. Shader caches live in `$(getconf DARWIN_USER_CACHE_DIR)dxmt/<exe>/`,
one `shaders_<metalversion>.db` per Metal version (expect a first-run stutter after switching).

## D3D9 and older (wined3d → OpenGL)

`HKCU\Software\Wine\AppDefaults\<exe>\Direct3D`: `csmt`, `VideoMemorySize`,
`VideoPciVendorID`/`VideoPciDeviceID`, `SampleCount`, `MaxShaderModel*`,
`CheckFloatConstants`, `strict_shader_math`. `renderer=vulkan` was slower in every DBox test.

## Windowing and input (`AppDefaults\<exe>\Mac Driver`)

`LeftCommandIsCtrl`/`RightCommandIsCtrl`, `LeftOptionIsAlt`, `UseConfinementCursorClipping`,
`CursorClippingLocksWindows`, `AllowVerticalSync`, `CaptureDisplaysForFullscreen`.
`RetinaMode` is prefix-wide (not per exe): test it with every app before keeping.

## DLLs and Windows version

`AppDefaults\<exe>\DllOverrides` (`native,builtin` for DLLs the game ships),
`AppDefaults\<exe>\Version` (`win7`, `win10`…) when a game checks the OS.

## Process and sync (environment of the launch)

`WINEMSYNC=1` (all Wine processes must share it; no gain for FC Online), `WINENCPU`,
`WINE_LARGE_ADDRESS_AWARE` (32-bit games only), `WINEDEBUG=err+all,+timestamp,+pid` for
diagnosis.

## Game's own settings

Resolution, quality, MSAA, frame limit in the game's ini. The GPU is rarely the bottleneck
(M-series GPU, game CPU-bound under Rosetta): raising graphics usually costs little FPS. Keep
windowed mode (`WINDOWED_RULES`).

## Not knobs

RAM or VRAM size (a 64-bit game already sees all memory), Apple D3DMetal (licence forbids
commercial redistribution), D3D12 (no DXMT support).
