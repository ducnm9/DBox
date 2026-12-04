# Per-app notes

One file per Windows program that needs attention in DBox. Each file records what works, which
DBox rules apply, open issues, and optimisation ideas with their status. Long investigations go in
[../research/](../research/); these files link to them instead of repeating them.

| App | Status | Notes |
|---|---|---|
| FC Online (Garena) | Playable to the lobby; matches not yet tested | [fc-online.md](fc-online.md) |

Status words: **playable** (works end to end), **partial** (starts, but has gaps), **broken**.

## Template

Copy this into `docs/apps/<app>.md`:

```markdown
# <App name>

| | |
|---|---|
| Status | playable / partial / broken (date, DBox version, runtime) |
| Install | how it gets into the C: drive, size |
| Executables | main exe, launcher, anti-cheat processes |
| Graphics | DirectX version, 32/64-bit |

## How to run
Steps a user follows.

## DBox rules that apply
Rule -> why (link the code or research doc).

## Known issues
- Symptom, cause if known, workaround.

## Optimisation ideas
| Idea | Expected gain | Status | Result |
|---|---|---|---|

## How to test
What to check after a change, and how to measure it.
```
