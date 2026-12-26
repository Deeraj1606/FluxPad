# FluxPad

[![Release](https://img.shields.io/github/v/release/Deeraj1606/FluxPad?label=Release&color=0071EC)](https://github.com/Deeraj1606/FluxPad/releases/latest)
[![License: MIT](https://img.shields.io/badge/License-MIT-30D158.svg)](LICENSE)
[![Platform](https://img.shields.io/badge/Platform-Windows%2010%20%7C%2011%20(x64)-0078D6.svg)](#system-requirements)
[![Open Source](https://img.shields.io/badge/Free%20%26%20Open%20Source-Yes-5CB8FF.svg)](#license--open-source)

**FluxPad** is a **free and open-source** native Rust desktop utility for **Windows 10 (1809+) and Windows 11** that turns any Precision Touchpad into a fast, **Alt-activated** Liquid Glass command surface — featuring a **locked global top dock**, a silky-smooth **dynamic 1–12 slot Roulette wheel**, deep **DaVinci Resolve** project/folder & page integration, a **custom duotone vector icon pack**, **dedicated 8-sample custom gestures**, **chained `If / Else` automations**, **trackpad signatures (`PNG` + `CF_DIB`)**, and **offline Windows handwriting**.

Anyone is free to **use, study, edit, fork, and redistribute** FluxPad under the **MIT License**.

---

## Download (Release `v2.2.0`)

| Package | Direct Download | Best For |
| --- | --- | --- |
| **Setup Installer (Recommended)** | [**Download `FluxPad-Setup-2.2.0.exe`**](https://github.com/Deeraj1606/FluxPad/releases/download/v2.2.0/FluxPad-Setup-2.2.0.exe) | Per-user install (no admin rights), shortcuts, Windows startup, and **Settings → Apps** uninstall |
| **Standalone Executable** | [**Download `FluxPad.exe`**](https://github.com/Deeraj1606/FluxPad/releases/download/v2.2.0/FluxPad.exe) | Single self-contained EXE — run immediately with zero install or runtimes |
| **Portable Bundle (.zip)** | [**Download `FluxPad-Portable-2.2.0.zip`**](https://github.com/Deeraj1606/FluxPad/releases/download/v2.2.0/FluxPad-Portable-2.2.0.zip) | Ready-to-unzip portable package (`FluxPad.exe`, `LICENSE`, `PORTABLE.txt`) |
| **Standalone Uninstaller** | [**Download `FluxPad-Uninstall-2.2.0.exe`**](https://github.com/Deeraj1606/FluxPad/releases/download/v2.2.0/FluxPad-Uninstall-2.2.0.exe) | Cleanly remove FluxPad, shortcuts, startup, and optionally saved settings |
| **Checksums** | [**Download `SHA256SUMS.txt`**](https://github.com/Deeraj1606/FluxPad/releases/download/v2.2.0/SHA256SUMS.txt) | Verify download integrity |

> Browse full release notes on the [**FluxPad v2.2.0 Release page**](https://github.com/Deeraj1606/FluxPad/releases/tag/v2.2.0).

---

## What's New in `v2.2.0`

- **Locked Global Top Dock (`Alt + 1 finger` on Top):** Stays identical across every application — **Screenshot · Mute · Play/Pause · Open Antigravity** (auto-detected, customizable globally in **Settings**). All app- and page-specific shortcuts live strictly on the **2-finger Roulette** wheel.
- **Custom Duotone Vector Icon Pack (`src/icons.rs`):** 40+ SF/Lucide-inspired rounded-cap vector icons shared identically between the native Win32 Liquid Glass overlays and the control panel UI (sidebar navigation, Global Top Dock cards, DaVinci Resolve hub, interactive Roulette preview wheel, and a **36-icon custom picker** per Roulette slot).
- **Silky-Smooth Dynamic Roulette Wheel (`1..=12` slots):** No forced slot count — keep 1 shortcut or up to 12. Features cached fonts & precomputed wedge masks, cross-faded highlights, a continuous polar dial dot, adaptive low-pass centroid smoothing, **finger-count rebase** (stops `2 → 1` lift jumps), **30% angular hysteresis**, and a **65 ms pre-liftoff lock**.
- **Deep DaVinci Resolve Integration:** Auto-discovers your real Resolve Project Library (`dblist.conf`, `recentprojects.conf`, and `Projects/`), exposing your **top 5 recent folders** and **top 3 recent projects**, plus dedicated 2-finger wheels across **all 7 workspace pages** (`Media`, `Cut`, `Edit`, `Fusion`, `Color`, `Fairlight`, `Deliver`) and `Home` with `Shift+2..8` page sync.
- **Dedicated `Custom gestures` Page Restored:** Full 8-sample trainer with 3×3 guide pad, fading sample overlays, vector thumbnails, tolerance slider (`0.08..=0.55`), **Global default scope**, one-click **`Move to Global`** promotion for app-scoped gestures, and a live match diagnostic readout (`Matched` / `Closest` score vs. tolerance).
- **Handwriting-to-Text (`Write words`) Overhaul:** Preserves true aspect ratio on both the hardware trackpad (`physical_mm`) and the wide in-app dotted writing pad, supports single-tap dot strokes (`i`, `j`, `.`), pre-warms the offline Windows Ink host, throttles live overlay redraws (~60 Hz), and adds **top-3 clickable candidate chips** + **`Undo stroke`**.
- **Rock-Solid Clipboard History (`Win+V`) & Emoji Picker (`Win+.`):** Releases all conflicting L/R modifiers with the unassigned **MenuMaskKey (`0xE8`)**, steps `Win+*` chords cleanly, defers shell popups until physical `Alt` lifts (preventing premature close/focus loss), hides overlays instantly with zero fade race, ignores synthetic injected events inside `kb_hook`, and surfaces UIPI errors clearly.
- **Signatures (`PNG` + `CF_DIB` Fallback):** Saves crisp transparent 800×300 PNGs locally and copies both `"PNG"` (transparency) and white-backed 32-bit `CF_DIB` fallback to the clipboard with retry and leak-safe cleanup.
- **Lean Presets & True Tray-Only Hide:** Native CoreAudio **Mute active app / browser tab** (works in Chrome, Edge, Brave, Firefox, VLC, Spotify with zero extensions), BOM-safe config loading, and zero taskbar buttons when minimized to tray or launched with `--tray`.

---

## Installation Area & Guidelines

### System Requirements
- **OS:** Windows 10 (version 1809 / build 17763 or newer) or Windows 11 (64-bit)
- **Hardware:** Laptop or external Windows Precision Touchpad (HID digitizer touchpad)
- **Privileges:** Standard user account (**no administrator rights required**)
- **Runtimes:** None (statically linked CRT — runs out of the box on clean Windows 10 & 11 PCs)

### Option 1: Standard Installation (Recommended)
1. Download [**`FluxPad-Setup-2.2.0.exe`**](https://github.com/Deeraj1606/FluxPad/releases/download/v2.2.0/FluxPad-Setup-2.2.0.exe).
2. Double-click `FluxPad-Setup-2.2.0.exe` to open **FluxPad Setup**.
   - *If Windows SmartScreen shows **"Windows protected your PC"** (normal for free, unsigned open-source releases):* click **More info** → **Run anyway**.
3. Choose your preferred options (Start Menu shortcut, Desktop shortcut, Start with Windows, Launch after install).
4. Click **Install**, then **Finish**.
5. FluxPad installs to `%LOCALAPPDATA%\Programs\FluxPad\` alongside its uninstaller and registers in **Windows Settings → Apps**.

### Option 2: Standalone or Portable Run (No Install)
- **Standalone:** Download [**`FluxPad.exe`**](https://github.com/Deeraj1606/FluxPad/releases/download/v2.2.0/FluxPad.exe) and run it directly from any folder.
- **Portable ZIP:** Download [**`FluxPad-Portable-2.2.0.zip`**](https://github.com/Deeraj1606/FluxPad/releases/download/v2.2.0/FluxPad-Portable-2.2.0.zip), extract anywhere, and run `FluxPad.exe`.

### Option 3: Silent / Automated Install
```powershell
.\FluxPad-Setup-2.2.0.exe /S
```

### Verify Your Download (SHA-256)
```powershell
Get-FileHash .\FluxPad-Setup-2.2.0.exe -Algorithm SHA256
Get-FileHash .\FluxPad.exe -Algorithm SHA256
Get-FileHash .\FluxPad-Portable-2.2.0.zip -Algorithm SHA256
Get-FileHash .\FluxPad-Uninstall-2.2.0.exe -Algorithm SHA256
```
Expected hashes from [`dist/SHA256SUMS.txt`](dist/SHA256SUMS.txt):
```text
2234a90b83114c67d70d0075b1004cfd3bf0ed98f1bb3012eacbbb89ba4b3fae  FluxPad.exe
76fa0098ad20f83107b507f7f9fbe679558b02e19d296ac3740bb47ddcc74c65  FluxPad-Portable-2.2.0.zip
34528f6163492f708a38eeebcb8dba7bfcbf6da9a25f3057d4bd0647dd6859f3  FluxPad-Setup-2.2.0.exe
0facbe0935ae830b8d4b4ac6cd856c50d8579955920e4ae45c19d689e8c25bef  FluxPad-Uninstall-2.2.0.exe
```

### Updating from `v1.x` / `v2.0.x`
Run `FluxPad-Setup-2.2.0.exe` — it stops any running instance, updates in place, and keeps your saved settings, custom gestures, workflows, and signatures intact.

### Uninstalling
- **Via Windows Settings:** **Settings → Apps → Installed apps → FluxPad → Uninstall**.
- **Via Standalone Uninstaller:** run [**`FluxPad-Uninstall-2.2.0.exe`**](https://github.com/Deeraj1606/FluxPad/releases/download/v2.2.0/FluxPad-Uninstall-2.2.0.exe).
- **Silent Uninstall:**
  ```powershell
  .\FluxPad-Uninstall-2.2.0.exe /S
  # Add --remove-settings to also wipe saved settings, workflows, signatures, and gestures:
  .\FluxPad-Uninstall-2.2.0.exe /S --remove-settings
  ```

---

## Controls

| Gesture | Action |
| --- | --- |
| **Alt + Top edge (1 finger)** | Locked **Global Top Dock**: **Screenshot · Mute · Play/Pause · Open Antigravity** |
| **Alt + 2 fingers (anywhere comfortable)** | Open the **per-app / per-page Roulette wheel** (`1..=12` slots) at cursor; glide to choose, lift to run |
| **Alt + Left edge** | Brightness (or Timeline Zoom / Horizontal Scroll per profile) |
| **Alt + Right edge** | System volume (or custom mode per profile) |
| **Alt + Bottom edge** | Media seek, Frame Step (`Left`/`Right`), J/K/L shuttle, or Horizontal Scroll |
| **Alt + Shift + Draw** | Trigger a custom trained 8-sample gesture |
| **Esc** or release **Alt** | Cancel active gesture / exit Write words immediately |

---

## Architecture

- **`src/input.rs`** — Universal HID Precision Touchpad parser (Serial/Parallel/Hybrid, hotplug, auto-bounds, physical mm dimensions), `WH_KEYBOARD_LL` (ignoring injected keys), `WH_MOUSE_LL` optional cursor lock, `EVENT_SYSTEM_FOREGROUND` + `EVENT_OBJECT_NAMECHANGE` title hook, tray-only hide, and retry-safe clipboard helper.
- **`src/engine.rs`** — Always-awake gesture engine: locked global top dock, smoothed 2-finger Roulette with rebase & pre-liftoff lock, shell popup deferral (`pending_shell_action`), Write words throttling, custom gesture diagnostics, and DaVinci Resolve context tracking.
- **`src/icons.rs`** — Shared 40+ icon duotone vector pack rendered identically in both `overlay.rs` and `ui.rs`.
- **`src/overlay.rs`** — Dual-HWND Win32 `UpdateLayeredWindow` Liquid Glass compositor with cached fonts, precomputed wedge masks, live polar dial dot, `hide_instant()`, and damped spring physics.
- **`src/resolve.rs`** — Local DaVinci Resolve library scanner (`dblist.conf`, `recentprojects.conf`, folder/project recency) and all 8 workspace page presets.
- **`src/win_actions.rs`** — MenuMaskKey (`0xE8`) stepped `SendInput` hotkeys, modifier-safe Unicode typing, wheel zoom/scroll, CoreAudio per-app/tab mute, mic mute, audio output switcher, power state, dark mode toggle, Lock PC, and running app discovery.
- **`src/handwriting.rs`** — Offline Windows 10/11 `InkRecognizerContainer` bridge with aspect-ratio correction, dot support, pre-warming, and top-3 candidates.
- **`src/signature.rs`** — Velocity-tapered calligraphy renderer, transparent PNG saver, and `PNG` + `CF_DIB` clipboard paste helper.
- **`src/automation.rs`** — Condition evaluator & async nested `If / Else` workflow runner.
- **`src/ui.rs`** — 10-page control panel (`Home`, `Roulette`, `DaVinci Resolve`, `Profiles`, `Automations`, `Signatures`, `Write words`, `Trackpad`, `Custom gestures`, `Settings`).
- **`installer/` & `uninstaller/`** — Self-contained Windows 10 & 11 Setup and Uninstall executables (zero admin required).

---

## Build from Source

Requires the **Rust stable MSVC toolchain** and **Visual Studio Build Tools with the Windows 10/11 SDK**.

```powershell
cargo test --offline
$env:RUSTFLAGS = "-C target-feature=+crt-static"
cargo build --release --offline
New-Item -ItemType Directory -Force dist | Out-Null
Copy-Item target\release\fluxpad.exe dist\FluxPad.exe -Force
cargo build --release --offline --manifest-path uninstaller\Cargo.toml
Copy-Item uninstaller\target\release\fluxpad-uninstall.exe dist\FluxPad-Uninstall-2.2.0.exe -Force
cargo build --release --offline --manifest-path installer\Cargo.toml
Copy-Item installer\target\release\fluxpad-setup.exe dist\FluxPad-Setup-2.2.0.exe -Force
```

---

## Data Locations & Privacy

- **Settings & profiles:** `%LOCALAPPDATA%\FluxPad\settings.json`
- **Signatures:** `%LOCALAPPDATA%\FluxPad\signatures\`
- **Screenshots:** `Pictures\FluxPad`
- **Privacy:** Zero telemetry, zero analytics, zero cloud sync, and zero runtime network connections.

---

## License & Open Source

FluxPad is **free and open-source software** released under the [**MIT License**](LICENSE).
