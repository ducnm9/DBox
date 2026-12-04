# Disclaimer

> This document is not legal advice. It describes the intent and limits of this project. If you need certainty about your legal rights, consult a lawyer where you live.

## 1. Intended use: personal research and education only

DBox is an experimental engineering project. It explores how to run Windows programs on macOS with Wine, Direct3D-to-Metal translation (DXMT), and how to embed application windows inside a single frame.

- Use it **only for personal, research and educational purposes**, on your own computer.
- Do **not** use it commercially, redistribute it commercially, offer it as a service to third parties, or bundle it with copyrighted software for sale.
- It is not designed, tested or guaranteed for production or business use, or for anything where a failure could cause harm to people, money or important data.

## 2. No warranty

The software is provided **"as is"**, without warranty of any kind, express or implied, including merchantability, fitness for a particular purpose, and non-infringement. To the fullest extent permitted by law, the authors and contributors are **not liable** for any direct, indirect, incidental or consequential damages (data loss, hardware problems, account bans, lost profits, and so on) arising from the use of, or inability to use, the software.

You use it at your own risk. Back up your data before experimenting.

## 3. No affiliation

DBox is **not** affiliated with, sponsored by, or endorsed by Microsoft, Apple, CodeWeavers (CrossOver), the Wine project, the DXMT authors, Garena, Nexon, EA, Tencent/ACE, or any game or software publisher. All product names, trademarks and logos (Windows, macOS, CrossOver, FC Online, Garena, Firefox, and others) belong to their respective owners and are mentioned only to describe compatibility.

## 4. Legal and account risks

### 4.1 Copyright and software licenses

- DBox contains **no** Windows code and does not redistribute Windows files. You must have the legal right to every Windows program you install and run.
- Bundled open-source components (Wine/CrossOver sources under the LGPL, DXMT v0.80 under the MIT license, and others) remain under their own licenses. See `THIRD_PARTY_NOTICES.md`. If you redistribute a build, you are responsible for complying with those licenses (for example, making LGPL source available).
- Applications in the catalog (Firefox, 7-Zip, Notepad++, Unikey, and others) are downloaded by DBox directly from their developers' servers to your computer. Their licenses are between you and those developers.

### 4.2 Terms of service (ToS/EULA) of games and online services

- Many games and services **prohibit or do not support** running through a compatibility layer such as Wine, or prohibit modifying game files or settings. Running them through DBox **may violate the publisher's terms**.
- Consequences can include refused support, **account suspension or permanent bans**, and loss of items and purchases. DBox and its authors accept **no responsibility** for these outcomes.
- Some compatibility features in DBox (forcing windowed mode for certain games, overriding runtime DLLs) change a game's configuration file or the way libraries are loaded. These are compatibility adjustments to make a program run under Wine. They are not intended for cheating.

### 4.3 Anti-cheat software

- DBox does **not** include, and will **not** accept contributions that implement, any means to bypass, spoof, disable, patch or evade anti-cheat software (for example Anti-Cheat Expert). If a game requires an anti-cheat that does not work under Wine, that is the publisher's limitation. The only legitimate option is to run the game on real Windows.
- Using DBox to cheat in games, or adding tools for that purpose, is prohibited. All responsibility lies with the person who does so.

### 4.4 Local law

Laws on copyright, reverse engineering, interoperability and computer misuse differ between countries. You are responsible for making sure your use is lawful where you live.

## 5. Technical and safety risks

- **Wine is not a security sandbox.** Windows programs in DBox run with the permissions of your macOS user account. DBox removes the `Z:` drive and separates the user folders to reduce accidental exposure, but a program that tries can still reach your system. **Do not run untrusted software**, especially files from unknown sources. Windows malware can harm your data.
- **Accessibility permission.** To place windows inside its frame, DBox needs the macOS Accessibility permission, which lets an app control other apps' windows. Grant it only if you trust the DBox build you are running, and revoke it when you no longer need it.
- **Private API.** DBox calls an undocumented macOS function (`_AXUIElementGetWindow`). A future macOS release may break it.
- **No compatibility guarantee.** Many programs will be slow, glitchy, crash or hang. Unsaved data may be lost when you quit or when Wine processes are terminated.
- **Disk space and performance.** The virtual C: drive and games can take tens of gigabytes. Running through Rosetta 2 and graphics translation can heat your Mac and drain the battery.
- **Rosetta 2 and macOS 28.** DBox's runtime is x86_64 and depends on Rosetta 2. Apple states that from macOS 28 Rosetta only supports certain older games, so DBox is expected to stop working on macOS 28 and later. Do not upgrade if you rely on it. See `docs/rosetta.md`.
- **macOS and Apple Silicon updates.** Other changes by Apple can also stop DBox or Wine from working at any time, and there is no commitment to fix them.

## 6. Privacy

- DBox has no server of its own and does not send your data anywhere. Logs are stored locally in `~/Library/Logs/DBox/`.
- The **"Export bug report"** feature creates a zip file in `~/Downloads` containing logs, machine information and Wine configuration. DBox tries to remove your username and home folder, but it **does not guarantee** that all sensitive data is removed (for example, tokens in a launcher's command-line arguments). **Open and review the file yourself before sharing it with anyone.**
- The Windows applications you run may connect to the network and collect data under their own policies.

## 7. User acknowledgement

By using DBox you confirm that you:

1. have read and understood this document;
2. use it only for personal, research and educational purposes;
3. run only software you have the legal right to use;
4. will not use DBox to break the law, violate third-party terms, or cheat;
5. accept all risks and responsibility arising from your use, and will not hold the authors or contributors liable.

## 8. Takedown and contact

If you are a rights holder and believe something in this repository infringes your rights, please open an issue or contact the project maintainer with specific details. The material will be reviewed and removed where appropriate.
