DBox - run Windows apps and games on Apple Silicon Macs
=======================================================

Install
  1. Drag DBox.app onto the Applications folder.
  2. Open DBox from Applications.

If macOS says DBox "cannot be opened" or "is damaged"
  Builds that are not notarized by Apple are blocked by Gatekeeper. Either right-click
  DBox.app > Open > Open, or run once in Terminal:
      xattr -dr com.apple.quarantine /Applications/DBox.app

First launch
  - Rosetta 2 is required (Windows programs are x86/x64):
      softwareupdate --install-rosetta --agree-to-license
    WARNING: Apple ends general Rosetta support in macOS 28. DBox is expected to stop working
    there, so do not upgrade macOS if you rely on it. Supported: macOS 14 to 27.
  - DBox is for personal research and education only, with no warranty. See DISCLAIMER.md.
  - DBox asks for Accessibility permission (System Settings > Privacy & Security >
    Accessibility). It needs it to place Windows program windows inside the DBox frame.
    Unsigned/ad-hoc builds must be re-allowed after each update.
  - Click "Thiết lập" (Setup) and create the virtual C: drive. This takes about a minute.

Where your data lives
  ~/Library/Application Support/DBox/runtime/prefix-cx   virtual C: drive (apps, games, saves)
  ~/Library/Logs/DBox                                    logs and crash reports

Uninstall
  Quit DBox, delete /Applications/DBox.app, and (to remove installed Windows programs)
  ~/Library/Application Support/DBox and ~/Library/Logs/DBox.

Licenses
  DBox embeds Wine (LGPL-2.1+), DXMT (MIT) and other open-source components.
  See THIRD_PARTY_NOTICES.md.
