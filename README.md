# FluxPad

[![Release](https://img.shields.io/github/v/release/Deeraj1606/FluxPad?label=Release&color=0071EC)](https://github.com/Deeraj1606/FluxPad/releases/latest)
[![License: MIT](https://img.shields.io/badge/License-MIT-30D158.svg)](LICENSE)
[![Platform](https://img.shields.io/badge/Platform-Windows%2010%20%7C%2011%20(x64)-0078D6.svg)](#system-requirements)
[![Open Source](https://img.shields.io/badge/Free%20%26%20Open%20Source-Yes-5CB8FF.svg)](#license--open-source)

**FluxPad** is a **free and open-source** native Rust desktop app for **Windows 10 (1809+) and Windows 11** that turns any Precision Touchpad into a fast, **Alt-activated** command surface — with a **10-slot Liquid Glass Roulette wheel**, deep **DaVinci Resolve** & per-app auto-profiles, **chained `If / Else` automations**, **trackpad signatures**, and **offline Windows handwriting**.

Anyone is free to **use, study, edit, fork, and redistribute** FluxPad under the **MIT License**.

---

## Download (Release `v2.0.0`)

| Package | Direct Download | Best For |
| --- | --- | --- |
| **Installer (Recommended)** | [**Download `FluxPad-Setup-2.0.0.exe`**](https://github.com/Deeraj1606/FluxPad/releases/download/v2.0.0/FluxPad-Setup-2.0.0.exe) | Per-user install (no admin rights), shortcuts, Windows startup, and **Settings → Apps** uninstall |
| **Portable Executable** | [**Download `FluxPad.exe`**](https://github.com/Deeraj1606/FluxPad/releases/download/v2.0.0/FluxPad.exe) | Run directly without installing (statically linked CRT — no extra runtimes needed) |
| **Standalone Uninstaller** | [**Download `FluxPad-Uninstall-2.0.0.exe`**](https://github.com/Deeraj1606/FluxPad/releases/download/v2.0.0/FluxPad-Uninstall-2.0.0.exe) | Cleanly remove FluxPad, shortcuts, startup, and optionally saved settings |
| **Checksums** | [**Download `SHA256SUMS.txt`**](https://github.com/Deeraj1606/FluxPad/releases/download/v2.0.0/SHA256SUMS.txt) | Verify download integrity |

> Browse full release notes on the [**FluxPad v2.0.0 Release page**](https://github.com/Deeraj1606/FluxPad/releases/tag/v2.0.0).

---

## What's New in `v2.0.0`

- **10-Slot Circular Liquid Glass Roulette Wheel:** Hold **Alt** and touch **2 fingers in the centre** (or switch trigger to `Alt + Ctrl`) to open a spring-animated 10-wedge circular menu right at your cursor. Spin to pick any shortcut, app, DaVinci Resolve action, workflow, signature, or Write words — lift to run, return to center / press `Esc` to cancel.
- **DaVinci Resolve Deep Integration (Priority #1) & Per-App Auto-Profiles:** Zero-CPU foreground window hook (`EVENT_SYSTEM_FOREGROUND`) automatically switches top dock, 10-slot Roulette, side modes, and bottom mode for **DaVinci Resolve (`Resolve.exe`)**, **Adobe Premiere Pro**, **VS Code**, **Web Browsers**, and **Global (Default)** — plus create custom profiles from any running app.
  - *DaVinci Resolve defaults:* Cut (`Shift+3`), Edit (`Shift+4`), Fusion (`Shift+5`), Color (`Shift+6`), Fairlight (`Shift+7`), Deliver (`Shift+8`), Split (`Ctrl+B`), Ripple Delete (`Shift+Delete`), Mark In (`I`), Mark Out (`O`), left-edge **Timeline Zoom**, bottom-edge **Frame Step** (`Left`/`Right`).
- **Automation Workflows (`If / Else`, Chains, Delays, Flags):** Visual workflow builder supporting action chains, millisecond delays, toast notifications, toggle flags, and conditional branches (`ActiveApp`, `WindowTitle`, `MediaIsPlaying`, `AudioIsMuted`, `MicIsMuted`, `VolumeAbove/Below`, `OnBattery`, `TimeBetween`, `FlagSet`), with **`.fluxpad` JSON import/export**.
- **Trackpad Signature Studio:** Draw handwritten signatures with velocity-tapered calligraphy ink (4 ink colors, light/dark paper preview), saved locally as crisp transparent 800×300 PNGs under `%LOCALAPPDATA%\FluxPad\signatures\`, with one-click copy or auto `Ctrl+V` paste.
- **Write Words (100% Offline):** Built-in Windows 10/11 `InkRecognizerContainer` bridge recognizes handwritten words drawn on the trackpad and types them via Unicode `SendInput` (and/or copies to clipboard), plus a quick text snippets library.
- **Product-Grade UI Rework & Deep Customization:** 8 focused pages (`Home`, `Roulette`, `Profiles`, `Automations`, `Signatures`, `Write words`, `Trackpad`, `Settings`), **6 WCAG-safe accent themes**, **4 Liquid Glass materials** (`Regular`, `Clear`, `Frosted`, `Tinted`), **3 UI densities**, **font scaling (90%–125%)**, customizable Roulette radius/labels/trigger, optional **cursor lock while Alt gesture active**, and independent non-destructive toast window.
- **True System-Tray Hide (Taskbar Duplicate Fixed):** Closing FluxPad (or launching with `--tray`) now strips `WS_EX_APPWINDOW`, sets `WS_EX_TOOLWINDOW`, and hides the window so **zero taskbar button** appears while waiting in the background. Right-click the tray icon → **Exit FluxPad** to quit.

---

## Installation Area & Guidelines

### System Requirements
- **OS:** Windows 10 (version 1809 / build 17763 or newer) or Windows 11 (64-bit)
- **Hardware:** Laptop or external Windows Precision Touchpad (HID digitizer touchpad)
- **Privileges:** Standard user account (**no administrator rights required**)
- **Runtimes:** None (built with static CRT — works out of the box on fresh Windows 10 & 11 installs)

### Option 1: Standard Installation (Recommended)
1. Download [**`FluxPad-Setup-2.0.0.exe`**](https://github.com/Deeraj1606/FluxPad/releases/download/v2.0.0/FluxPad-Setup-2.0.0.exe).
2. Double-click `FluxPad-Setup-2.0.0.exe` to open **FluxPad Setup**.
   - *If Windows SmartScreen shows **"Windows protected your PC"** (normal for free, unsigned open-source releases):* click **More info** → **Run anyway**.
3. Choose your preferred options (Start Menu shortcut, Desktop shortcut, Start with Windows, Launch after install).
4. Click **Install**, then **Finish**.
5. FluxPad installs to `%LOCALAPPDATA%\Programs\FluxPad\` alongside its uninstaller and registers in **Windows Settings → Apps**.

### Option 2: Portable Run (No Install)
1. Download [**`FluxPad.exe`**](https://github.com/Deeraj1606/FluxPad/releases/download/v2.0.0/FluxPad.exe).
2. Place it in any folder and double-click to launch.

### Option 3: Silent / Automated Install
```powershell
.\FluxPad-Setup-2.0.0.exe /S
```

### Verify Your Download (SHA-256)
```powershell
Get-FileHash .\FluxPad-Setup-2.0.0.exe -Algorithm SHA256
Get-FileHash .\FluxPad.exe -Algorithm SHA256
Get-FileHash .\FluxPad-Uninstall-2.0.0.exe -Algorithm SHA256
```
Expected hashes from [`dist/SHA256SUMS.txt`](dist/SHA256SUMS.txt):
```text
05bf4fa8e8b8b9776fc910b9e7b12816e119216c1bdf7cbc8129bb9502237c24  FluxPad.exe
c20061319d012b75d8df196dc07af16144f11862f3d27d0d6449c41f4a38b0c8  FluxPad-Setup-2.0.0.exe
bc6c78b0ff3415f5c6048b15d406653c6e8ab5685dcac26697b46c0e1918828d  FluxPad-Uninstall-2.0.0.exe
```

### Updating from `v1.x`
Run `FluxPad-Setup-2.0.0.exe` — it safely stops any running instance, replaces the executable in place, and **automatically migrates** your existing `v1.x` settings, zones, shortcuts, and gestures into the new **Global (Default)** profile.

### Uninstalling
- **Via Windows Settings:** **Settings → Apps → Installed apps → FluxPad → Uninstall**.
- **Via Standalone Uninstaller:** run [**`FluxPad-Uninstall-2.0.0.exe`**](https://github.com/Deeraj1606/FluxPad/releases/download/v2.0.0/FluxPad-Uninstall-2.0.0.exe).
- **Silent Uninstall:**
  ```powershell
  .\FluxPad-Uninstall-2.0.0.exe /S
  # Add --remove-settings to also wipe saved settings, workflows, signatures, and gestures:
  .\FluxPad-Uninstall-2.0.0.exe /S --remove-settings
  ```

---

## Controls

| Gesture | Action |
| --- | --- |
| **Alt + 2 fingers in centre** | Open the **10-slot Liquid Glass Roulette wheel** at cursor; glide to choose, lift to run |
| **Alt + Top edge** | Slide across the 4 profile quick-dock slots and lift to run |
| **Alt + Left edge** | Brightness (or Timeline Zoom / Horizontal Scroll per profile) |
| **Alt + Right edge** | System volume (or custom mode per profile) |
| **Alt + Bottom edge** | Media seek, Frame Step (`Left`/`Right`), J/K/L shuttle, or Horizontal Scroll |
| **Alt + Shift + Draw** | Trigger a custom trained gesture |
| **Esc** or release **Alt** | Cancel active gesture / exit Write words immediately |

---

## Architecture

- **`src/input.rs`** — Universal HID Precision Touchpad parser (Serial/Parallel/Hybrid, hotplug, auto-bounds), `WH_KEYBOARD_LL`, optional `WH_MOUSE_LL` cursor lock, `EVENT_SYSTEM_FOREGROUND` hook, and true tray-only hide.
- **`src/engine.rs`** — Always-awake gesture engine: 2-finger centroid Roulette, per-app auto-switching, Write words commit loop, async workflow dispatch, and exact dwell/repeat timers.
- **`src/overlay.rs`** — Dual-HWND Win32 `UpdateLayeredWindow` Liquid Glass compositor (main overlay + independent non-destructive toast) with 4× RGSS anti-aliasing, damped spring physics, and optional live desktop blur.
- **`src/win_actions.rs`** — Native hotkey macros (`SendInput`), Unicode typing, wheel zoom/horizontal scroll, mic mute toggle, audio output switcher (`IPolicyConfig`), power telemetry, dark mode toggle, Lock PC, and running app discovery.
- **`src/automation.rs`** — Condition evaluator & async nested `If / Else` workflow runner.
- **`src/signature.rs`** — Velocity-tapered calligraphy renderer, transparent 800×300 PNG saver, and `"PNG"` clipboard paste helper.
- **`src/handwriting.rs`** — Persistent PowerShell WinRT `Windows.UI.Input.Inking.InkRecognizerContainer` bridge (100% offline).
- **`src/ui.rs`** — Flagship 8-page customizable Settings app (6 accents, 4 glass styles, 3 densities, font scaling, interactive 10-wedge Roulette editor, zone mapper, workflow builder, Signature Studio, Write words tester).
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
Copy-Item uninstaller\target\release\fluxpad-uninstall.exe dist\FluxPad-Uninstall-2.0.0.exe -Force
cargo build --release --offline --manifest-path installer\Cargo.toml
Copy-Item installer\target\release\fluxpad-setup.exe dist\FluxPad-Setup-2.0.0.exe -Force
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
