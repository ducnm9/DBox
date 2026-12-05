---
name: game-tuning
description: Bring a Windows game up on DBox and tune it, one knob at a time, into a per-game rule. Use when the user tries a new game, asks to optimise a game ("tối ưu", "mượt hơn", "thử game mới"), or reports a game freezing, stuttering, crashing or running slow ("đơ", "treo", "giật", "lag").
---

# Game tuning

Every change is a **knob**: one setting, turned alone, measured before and after. A knob that
helps becomes a per-game **rule** in DBox code; a knob that doesn't is reverted and written down.
The knob catalogue is in [KNOBS.md](KNOBS.md). The game's file `docs/apps/<game>.md` is the
**profile**: its single source of truth (template in `docs/apps/README.md`).

Measure with the **probe**: `python3 scripts/game-probe.py <exe>` (read-only; prints CPU, RAM,
threads, GPU use, seconds since the game's last GPU submission, stuck GPU-wait threads,
`dxmt.conf`, shader caches, leftover processes in the game folder; saves a `sample`).

## Steps

1. **Identify.** Find the real game exe (not the launcher), its folder in the C: drive, and fill
   the profile header: exe, launcher, anti-cheat processes, PE32/PE32+, Large Address Aware,
   graphics API (imports `d3d9`, `d3d11`/`dxgi`, `d3d12`, `vulkan-1`, `opengl32`).
   Done when: every header row of the profile is filled from a command output, not a guess.
   `d3d12` means no DBox path exists today; stop and report that.

2. **Baseline.** Clean slate first: no leftover process from an earlier session (probe lists
   them; ask the user before `kill`). The user plays one fixed scene (e.g. first 2 minutes of a
   match); you run the probe during it and note `MTL_HUD_ENABLED=1` FPS if the user reports it.
   Done when: the profile has a dated baseline row with the probe numbers and the game's own
   graphics settings (its ini/config).

3. **Diagnose** the symptom with the table below. Run the probe *while* the problem is on
   screen, before anything is closed. Done when: the cause is named with the probe/log line that
   shows it, or the profile states which evidence is still missing.

   | Symptom | Probe/log evidence | Next |
   |---|---|---|
   | Freeze, GPU 90%+, last GPU submission > 5 s ago, a thread in `waitUntilCompleted` | GPU hang inside DXMT | DXMT shader/sync knobs |
   | Freeze, GPU idle, CPU low | CPU-side deadlock | `sample` stacks; Wine sync knobs |
   | Freeze, wineserver gone | Wine died | `~/Library/Logs/DiagnosticReports/wine-*.ips` |
   | Stutter on first scenes, smooth later | Shader compilation | Keep cache; frame pacing |
   | Uneven frame times, game uncapped | Pacing | `d3d11.preferredMaxFrameRate` |
   | Low FPS, one game thread ~100% CPU, GPU low | CPU-bound (Rosetta) | Raise game graphics freely; MetalFX |
   | Black or Mac-covering fullscreen | Display mode | `WINDOWED_RULES`, `EmulateModeset` |
   | Launcher black content area | Embedded Chromium | CEF rule (automatic) |
   | Launcher spins, protector error | Builtin VC++ runtime | VC runtime rule (automatic) |
   | "run multiple times" / anti-cheat refuses | Leftover anti-cheat process | Kill leftovers with consent |

4. **Turn one knob.** Pick it from KNOBS.md, apply it the least invasive way (hand-edited
   `dxmt.conf` or registry, not code), have the user replay the baseline scene, probe again.
   Done when: the profile's optimisation table has a row for this knob with before, after, and
   kept/reverted. Repeat this step per knob; revert a knob that did not help before the next.

5. **Encode.** For each kept knob, add a per-game rule keyed on the game exe:
   `DXMT_RULES` (dxmt.conf), `WINDOWED_RULES` (game ini), or `AppDefaults\<exe>` registry
   (DLL overrides, Direct3D, Mac Driver) in `ui/src-tauri/src/importer.rs`, with a comment
   citing the evidence. Add a unit test like `cau_hinh_dxmt_theo_game`, run
   `cargo test` in `ui/src-tauri`, update the profile, the `docs/apps/README.md` table and
   `CHANGELOG.md` (Unreleased). Done when: tests pass, and after a DBox restart the probe shows
   the setting live (e.g. `dxmt.conf` content, log line `Found config file: dxmt.conf`).

6. **Confirm and commit.** The user plays a full session with the rules active. Commit only
   after the user confirms it plays well; stage files by name.
