# Case study: FC Online (Garena) on DBox

FC Online is a Direct3D 11 game published through the Garena launcher. Its launcher is protected
by Themida, and the game uses the XIGNCODE3 anti-cheat. It went from "nothing happens after PLAY"
to playable in the lobby with three generic fixes and no change to the game or the anti-cheat.

Test machine: M1 Max, macOS 27.2.1. Runtime: Wine from CrossOver 26.2.0 sources + DXMT v0.80.

## Timeline of problems

| # | Symptom | Root cause | Fix in DBox |
|---|---|---|---|
| 1 | Garena window content is black | Embedded Chromium (CEF) GPU compositing does not work under Wine on macOS | `--disable-gpu --disable-gpu-compositing` for any exe with `libcef.dll` nearby |
| 2 | Installer leaves no desktop shortcut | It only writes Start Menu shortcuts | Show Start Menu `.lnk` shortcuts on the DBox desktop (`lnk.rs`) |
| 3 | After PLAY, `fclauncher.exe` uses 99% CPU forever, no window | Themida fails with Wine's builtin VC++ runtime and deadlocks itself | Use the VC++ runtime DLLs bundled with the game (`native,builtin`) |
| 4 | The game goes fullscreen and the screen turns black | `FULLSCREEN=1` plus a real display-mode change | `EmulateModeset` for every app, and force `FULLSCREEN=0` |
| 5 | The game window is not adopted into the frame | Garena starts `fczf.exe` without its name on the command line, so `ps` shows `-garenaToken` | Recognise Wine processes by their executable (`proc_pidpath`) |
| 6 | The window is larger than the frame | Fixed 1280x752 window | Grow the DBox frame to fit fixed-size windows |
| - | "Hết phiên đăng nhập" (session expired) | Testing by relaunching an old `fclauncher` command line; the login tokens expire | None needed: always start the game from Garena's PLAY button |

## The Themida deadlock (problem 3)

This was the hard one. The method generalises to other protected programs.

### 1. Where is it spinning?

`sample <pid>` showed a single Windows thread busy at one address inside the `.themida` section,
running in Rosetta's JIT. Attaching `lldb -p` and disassembling at `$pc` gave:

```
lock cmpxchg dword ptr [rbx+rbp], ecx   ; try to take a lock (0 -> 1)
je   acquired
pause
jmp  retry
```

The lock word was already 1, and the process had only one Windows thread. Nobody else could
release it, so the thread held the lock and was waiting for it again: re-entry.

### 2. Why did it re-enter?

`WINEDEBUG=+seh,+timestamp` showed:

```
dispatch_exception code=c0000005 (EXCEPTION_ACCESS_VIOLATION) addr=00000001401434D7
  info[1]=0000000100CAEC9C
call_vectored_handlers calling handler at 000000014017B99B   <- never "returned"
```

Themida's code faulted while holding the lock. Wine dispatched the fault to Themida's vectored
exception handler, and that handler tried to take the same lock. The registers of the spinning
thread matched this: one held the faulting address and another held the handler address.

Two earlier exceptions in the log (`EXCEPTION_FLT_DIVIDE_BY_ZERO` raised through
`kernelbase!RaiseException`) were Themida's own anti-debug probes and were handled normally.

### 3. Why did that address fault?

`WINEDEBUG=+virtual` showed the allocation just before the fault: `0xc70000-0xcb5000`. The faulting
address `0x1_00CAEC9C` has low 32 bits `0x00CAEC9C`, which lies inside that block. The high half
was off by exactly one. A second run on another Wine build (allocation `0x1410000-0x1456000`,
fault `0x1_0144EDEC`) confirmed the pattern. Themida's virtual machine computed the high half of a
pointer wrongly.

### 4. Dead ends

These were tried and rejected, each with evidence:

| Hypothesis | Test | Result |
|---|---|---|
| Synchronisation bug, as seen on Linux Wine 11.20 | `WINEMSYNC=1` | Same deadlock |
| Bottom-up allocations below 4 GB (the exe is `HIGH_ENTROPY_VA`; on Linux Wine frees the low reserve, on macOS it does not) | Patched `ntdll` to allocate above 4 GB | First fault gone, a different garbage pointer followed. Reverted. |
| TEB fields read through `%gs` (on macOS `%gs` points at the pthread TSD; Wine mirrors only `Self`, TLS and `PEB`) | Scanned the unpacked image for `gs:` reads; checked thread stack ranges | Not the source of the bad pointer |
| Raw `syscall` from protector code (Wine's macOS SIGSYS handler assumes Wine's stub layout) | Searched traces for `SIGSYS` | None occurred |
| Wine version regression | Same test on Wine 11.0, Staging 11.21 and CrossOver 26.2 | Fails on all macOS builds |

### 5. The cause

A community guide for another Themida-protected game on Apple Silicon noted that Themida rejects
Wine's builtin Visual C++ runtime ("Wrong DLL present") and works with the genuine one. The
FC Online trace showed `vcruntime140.dll`, `msvcp140.dll`, `concrt140.dll` and
`vcruntime140_1.dll` loaded from the game folder as **builtin**: Wine replaced the genuine copies
shipped with the game. With `WINEDLLOVERRIDES="vcruntime140,msvcp140,…=n,b"` the launcher passed
Themida at 1.5% CPU, started XIGNCODE3 and opened the game window.

### 6. Making it permanent

The launcher is started by Garena, not by DBox, so an environment variable is not enough. DBox
scans the C: drive for executables that have `vcruntime140.dll` next to them and writes
`HKCU\Software\Wine\AppDefaults\<exe>\DllOverrides` (`native,builtin` for each bundled runtime
DLL). Wine applies per-exe defaults however the program is started. The scan runs at startup and
at every launch (`importer::bundled_vc_runtime`, `main::ensure_vc_runtime_overrides`).

## Fullscreen (problems 4-6)

- The game writes `FULLSCREEN=1` to `mojitodata\customoptions.ini` after PLAY. In fullscreen it
  changes the display mode, and its window covers the Mac screen at a level above every window.
- `HKCU\Software\Wine\X11 Driver\EmulateModeset=y` (read by `win32u` for every driver, including
  `winemac.drv`) makes mode changes virtual: the program believes the resolution changed and the
  Mac display never changes. This alone removed the black screen.
- No generic switch makes every game windowed: each stores the setting its own way. DBox keeps a
  table of known game settings (`importer::WINDOWED_RULES`) and rewrites them at startup, at each
  launch and every 10 s, so the next PLAY starts windowed even if the game wrote fullscreen.

## Anti-cheat

XIGNCODE3 (`xcoronahost.xem`, `xxd-0.xem`) starts and does not block the lobby. DBox does not
modify, hide from or bypass it. Full matches have not been tested yet.

## Lessons

1. A busy loop in protected code is often a protector deadlocking on its own exception. Look for
   a vectored handler that never returns.
2. Protectors verify runtime DLLs. Prefer the DLLs a program ships with over Wine's builtins.
3. Launchers start the real program in ways DBox does not control. Apply per-exe settings in the
   registry and recognise processes by their executable, not their command line.
4. Test with the real flow (log in, press PLAY). Replayed command lines carry expired tokens.
