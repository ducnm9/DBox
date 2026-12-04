# Research: running Windows software on Apple Silicon Macs

Market, technology and licensing research behind DBox's direction. Items marked **[unverified]**
were not confirmed against primary sources during this research. Vendor blogs (Parallels,
Kyvenza) are biased; check Apple and Microsoft documentation before major decisions.

## 1. Two kinds of product

"Windows on a Mac" products fall into two groups that compete in different markets.

| | Virtual machine | Compatibility layer (Wine) |
|---|---|---|
| Examples | Parallels Desktop, VMware Fusion, UTM, VirtualBox | CrossOver, Whisky (discontinued), DBox |
| Real Windows inside | Yes (Windows 11 on Arm) | No; Wine reimplements the Windows API |
| Windows license needed | Yes | No |
| Compatibility | High (it is Windows) | Medium, varies per program |
| Recent DirectX games | Limited | Often better (D3D-to-Metal/Vulkan translation) |
| Cost to build | Very high (hypervisor, devices, GPU, integration) | Moderate (packaging, UX, per-app fixes) |

**DBox is a compatibility-layer product.** It competes with CrossOver, not with Parallels. The
opening for it is "run Windows programs without Windows and without a Windows license".

## 2. What Parallels Desktop actually has

- Runs Windows 11 on Arm in a VM, virtualised directly on the Apple Silicon CPU. x86-to-Arm
  translation happens inside Windows (Microsoft's Prism), not in the VM app.
  ([Kyvenza, dev.to](https://dev.to/deland/two-translation-layers-and-a-tpm-you-have-to-fake-windows-on-apple-silicon-15of))
- Microsoft-authorised for Windows 11 on Arm on Apple Silicon
  ([Parallels](https://www.parallels.com/blogs/parallels-desktop-26-3/)). Each install still needs
  a valid Windows license
  ([Parallels](https://www.parallels.com/products/desktop/microsoft-authorized-solution-windows-11-arm/)).
- Years of in-house device models (TPM, UEFI, GPU, network, file sharing): the real barrier to entry.
- Mac integration: Coherence (Windows windows as Mac apps), drag and drop, clipboard, shared folders.
  ([WindowsForum summary](https://windowsforum.com/news/parallels-desktop-26-enterprise-grade-mac-windows-virtualization-for-2026.402615/))
- Graphics: DirectX 11.1 and OpenGL 4.3 inside the Windows 11 VM (Parallels 27).
  ([Parallels](https://www.parallels.com/blogs/windows-11-utm-apple-silicon/))
- Pricing: Standard $99.99/year or $219.99 perpetual; Pro $119.99/year; Business $149.99/year.
  ([Macworld](https://www.macworld.com/article/668146/parallels-desktop-review.html))
- Acknowledged limits: no nested virtualisation, some recent games fail (graphics, architecture
  or anti-cheat), some x86/x64 apps still fail.
  ([Parallels](https://www.parallels.com/blogs/windows-11-utm-apple-silicon/))

## 3. Apple's two virtualisation APIs

- **Virtualization.framework** (high level): Apple provides devices, boot and a paravirtual Metal
  GPU. Suited to Linux and macOS guests. **No virtual TPM**, and an Apple Developer Forums thread
  says Windows 11 is not supported by it on macOS Sequoia.
  ([Apple Forums](https://developer.apple.com/forums/thread/784051))
- **Hypervisor.framework** (low level): vCPUs and memory only; devices come from your own code or
  QEMU. ([Apple Forums](https://developer.apple.com/forums/thread/739477))
- So Windows 11 needs QEMU + Hypervisor.framework + swtpm + EDK2 with Secure Boot keys (the UTM
  approach), or a custom device model like Parallels and VMware have.
- Apple Silicon cannot virtualise x86 at near-native speed. x86 guests are emulated and much slower.

## 4. Competitors and price pressure

- **VMware Fusion:** free for personal, education and commercial use (check Broadcom's current
  terms); needs a Broadcom account to download.
  ([ComputingForGeeks](https://computingforgeeks.com/parallels-vs-utm-vs-vmware-fusion/))
- **UTM:** free and open source; version 5 beta has experimental DirectX 12.
- **VirtualBox:** supports Windows 11 on Arm guests on Arm hosts.
- **CrossOver (CodeWeavers):** the commercial Wine product, and the practical successor to Whisky,
  which stopped development in April 2025.
  ([shattered.io](https://shattered.io/at/windows-spiele-apple-silicon-crossover-2026/))

A free, decent VM already exists, so "a cheaper Parallels" is a hard sell. The gap is a
**no-Windows, no-license** experience that is simpler and more local than CrossOver.

## 5. Licensing: what can sink a commercial product

- **D3DMetal (Apple Game Porting Toolkit)** may be redistributed for **non-commercial use only**
  (sections 2A, 2C), and only unmodified.
  ([d3dmetal-redistributable](https://github.com/dbc-hbin/d3dmetal-redistributable),
  [Apple Forums](https://developer.apple.com/forums/thread/856386))
- The App Store rejects bundles containing Apple's `com.apple.D3DMetal` framework.
- **Consequence:** selling DBox with D3DMetal bundled would breach the license. DBox uses DXMT
  (MIT up to v0.80) instead. See [../wine-runtime.md](../wine-runtime.md).
- **Wine is LGPL-2.1-or-later.** Distributed binaries need the corresponding source. CrossOver's
  Wine sources are published by CodeWeavers under the same license. **[have counsel review]**
- Windows on Arm has no clear retail license path for end users
  ([MacHow2](https://machow2.com/activate-windows-arm-vm/)). A VM product pushes that problem to
  the user.

## 6. Platform risks

- Wine on Apple Silicon runs x86_64 code through **Rosetta 2**. Apple has said it will narrow
  Rosetta in future macOS releases **[unverified; read the WWDC25 announcement]**. This is an
  existential risk for every Wine-based product.
- Kernel-mode anti-cheat does not run under Wine. Arm VMs face anti-cheat blocks as well.
- Managing windows through the Accessibility API (`dock.rs`) needs a user permission and may
  break between macOS versions.

## 7. Directions for DBox

**A. Premium compatibility layer.** Moderate cost, fast to market. Differentiators: a local
(Vietnamese) UX, a tested catalog of locally popular software (accounting, remote support, input
methods, game launchers), one-click installs, per-app configuration. Risks: Rosetta, compatibility.

**B. Real VM.** Needs QEMU+HVF or a custom hypervisor, TPM, GPU, Coherence-style integration and
guest tools. A small team cannot catch Parallels, and VMware and UTM are free. Not recommended first.

**C. Hybrid.** Wine first; an Arm VM (packaged UTM/QEMU, user-supplied Windows license) as a
fallback for programs Wine cannot run. It is the only path to "runs almost everything", but should
start only after A is solid.

**Recommendation:** do A, measure the success rate on a concrete list of target programs, then
decide on C. Do not position DBox against Parallels without a VM. Position it as "run Windows
programs without Windows".

## 8. Product model

These are the conclusions about what the product should be:

1. One small download (DMG), drag to Applications.
2. A window holding a Windows-style desktop (branded wallpaper, My Computer, Recycle Bin, app
   shortcuts) rather than a bare launcher.
3. Each Windows program in its own window, listed on the DBox taskbar.
4. Quitting closes Windows programs one by one so nothing loses data.
5. Programs installed by dropping their installer onto the desktop.
6. Must-check details: text encoding of old East-Asian games (locale/codepage), old 32-bit
   programs, and Vietnamese input (UniKey) with a Mac keyboard.

## 9. Open questions

1. Read the GPTK license and Apple's Rosetta policy in full.
2. Benchmark against a CrossOver trial on the same program list.
3. Keep the compatibility table current: program, Wine version, DLL overrides, issues.
4. Interview 5-10 Mac users in Vietnam: which programs they need, what they use today, what they
   would pay.
5. Legal: LGPL obligations for Wine, redistribution of Wine Staging libraries, trademark.
