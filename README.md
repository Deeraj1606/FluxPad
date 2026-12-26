# FluxPad

[![Release](https://img.shields.io/github/v/release/Deeraj1606/FluxPad?label=Release&color=0071EC)](https://github.com/Deeraj1606/FluxPad/releases/latest)
[![License: MIT](https://img.shields.io/badge/License-MIT-30D158.svg)](LICENSE)
[![Platform](https://img.shields.io/badge/Platform-Windows%2010%20%7C%2011%20(x64)-0078D6.svg)](#system-requirements)
[![Open Source](https://img.shields.io/badge/Free%20%26%20Open%20Source-Yes-5CB8FF.svg)](#license--open-source)

**FluxPad** is a **free and open-source** native Rust desktop app for **Windows 10 (1809+) and Windows 11** that turns your laptop touchpad into an instant, **Alt-activated** control surface — featuring an always-awake low-CPU backend and an Apple **Liquid Glass** floating overlay.

Anyone is free to **use, study, edit, fork, and redistribute** FluxPad under the **MIT License**.

---

## Download (Final Release `v1.1.0`)

| Package | Direct Download | Best For |
| --- | --- | --- |
| **Installer (Recommended)** | [**Download `FluxPad-Setup-1.1.0.exe`**](https://github.com/Deeraj1606/FluxPad/releases/download/v1.1.0/FluxPad-Setup-1.1.0.exe) | Per-user install (no admin rights), shortcuts, Windows startup, and **Settings → Apps** uninstall |
| **Portable Executable** | [**Download `FluxPad.exe`**](https://github.com/Deeraj1606/FluxPad/releases/download/v1.1.0/FluxPad.exe) | Run directly without installing (statically linked CRT — no extra runtimes needed) |
| **Standalone Uninstaller** | [**Download `FluxPad-Uninstall-1.1.0.exe`**](https://github.com/Deeraj1606/FluxPad/releases/download/v1.1.0/FluxPad-Uninstall-1.1.0.exe) | Cleanly remove FluxPad, shortcuts, startup, and optionally saved settings |
| **Checksums** | [**Download `SHA256SUMS.txt`**](https://github.com/Deeraj1606/FluxPad/releases/download/v1.1.0/SHA256SUMS.txt) | Verify download integrity |

> Browse all release notes and files on the [**FluxPad Releases page**](https://github.com/Deeraj1606/FluxPad/releases/tag/v1.1.0).

> **New in `v1.1.0` — Universal Touchpad Support:** Rebuilt HID parser for **all Windows Precision Touchpads and external trackpads** (Dell, HP, Lenovo, ASUS, Acer, Surface, Razer, ELAN, Synaptics, Goodix, Alps, Apple Magic Trackpad, etc.) — supports Serial, Parallel, and Hybrid reporting modes, signed/high-res/range-encoded X/Y axes, hot-plug detection (`WM_INPUT_DEVICE_CHANGE`), automatic per-device calibration, physical size readout, and one-click device diagnostics (`--probe-devices` or **Settings → Copy diagnostics**).

---

## Installation Area & Guidelines

### System Requirements
- **OS:** Windows 10 (version 1809 / build 17763 or newer) or Windows 11 (64-bit)
- **Hardware:** Laptop with a Windows Precision Touchpad (HID digitizer touchpad)
- **Privileges:** Standard user account (**no administrator rights required**)
- **Runtimes:** None (built with static CRT — works out of the box on fresh Windows 10 & 11 installs)

### Option 1: Standard Installation (Recommended)
1. Download [**`FluxPad-Setup-1.1.0.exe`**](https://github.com/Deeraj1606/FluxPad/releases/download/v1.1.0/FluxPad-Setup-1.1.0.exe).
2. Double-click `FluxPad-Setup-1.1.0.exe` to open **FluxPad Setup**.
   - *If Windows SmartScreen shows **"Windows protected your PC"** (normal for free, unsigned open-source releases):* click **More info** → **Run anyway**.
3. Choose your preferred options (all enabled by default):
   - **Create Start Menu shortcut**
   - **Create Desktop shortcut**
   - **Start FluxPad with Windows**
   - **Launch FluxPad after installation**
4. Click **Install**, then **Finish**.
5. FluxPad installs to `%LOCALAPPDATA%\Programs\FluxPad\` alongside its companion uninstaller and registers in **Windows Settings → Apps**.

### Option 2: Portable Run (No Install)
1. Download [**`FluxPad.exe`**](https://github.com/Deeraj1606/FluxPad/releases/download/v1.1.0/FluxPad.exe).
2. Place it in any folder you like and double-click to launch.
3. Optional: enable **Start FluxPad with Windows** inside **Settings** in the app.

### Option 3: Silent / Automated Install
```powershell
.\FluxPad-Setup-1.1.0.exe /S
```

### Verify Your Download (SHA-256)
```powershell
Get-FileHash .\FluxPad-Setup-1.1.0.exe -Algorithm SHA256
Get-FileHash .\FluxPad.exe -Algorithm SHA256
Get-FileHash .\FluxPad-Uninstall-1.1.0.exe -Algorithm SHA256
```
Expected hashes from [`dist/SHA256SUMS.txt`](dist/SHA256SUMS.txt):
```text
020cd24f59f8943e51541e66a92d11ac9cde65c1bead41755c1945fbc336990e  FluxPad.exe
7b950a99dba3b66be6ab1ede8c082c5a2cf984d952580457010f10020ca51621  FluxPad-Setup-1.1.0.exe
b919a3d7b5ad917ec32a3c518f594ac40b032a1013dc3e6f796daa6fa423b571  FluxPad-Uninstall-1.1.0.exe
```

### Updating
Download and run the latest `FluxPad-Setup-1.1.0.exe` — it safely stops any running instance, replaces the binary in place, and keeps all your settings and custom gestures intact.

### Uninstalling
- **Via Windows Settings:** **Settings → Apps → Installed apps → FluxPad → Uninstall**.
- **Via Standalone Uninstaller:** download and run [**`FluxPad-Uninstall-1.1.0.exe`**](https://github.com/Deeraj1606/FluxPad/releases/download/v1.1.0/FluxPad-Uninstall-1.1.0.exe). Check **Also remove saved settings and custom gestures** if you want a full wipe.
- **Silent Uninstall:**
  ```powershell
  .\FluxPad-Uninstall-1.1.0.exe /S
  # Add --remove-settings to also remove saved settings and gestures:
  .\FluxPad-Uninstall-1.1.0.exe /S --remove-settings
  ```

### Troubleshooting
- **Window minimized / "missing":** Clicking **×** hides FluxPad to the system tray (bottom-right near the clock). Click the FluxPad tray icon to reopen it; right-click → **Exit FluxPad** to quit completely.
- **Overlay glass blur looks solid:** FluxPad follows Windows transparency settings. Enable **Settings → Personalization → Colors → Transparency effects** for live desktop backdrop blurring behind the floating Liquid Glass overlays.
- **Brightness not responding:** FluxPad uses a pre-warmed WMI CIM bridge with DDC/CI fallback; some external monitors require DDC/CI enabled in the monitor's OSD menu.

---

## Controls

Hold **Alt** and touch your trackpad with one finger:

| Gesture | Action |
| --- | --- |
| **Alt + Top edge** | Slide horizontally across the 4 shortcut slots and lift to trigger (default: Antigravity, Pause, Mute / Unmute, Screenshot) |
| **Alt + Left edge** | Swipe vertically for screen brightness |
| **Alt + Right edge** | Swipe vertically for master system volume |
| **Alt + Bottom edge** | Push left or right to seek media (hold to repeat) |
| **Alt + Shift + Draw** | Trigger a custom trained gesture |
| **Centre** | Safe area — normal cursor behavior |
| **Esc** or release **Alt** | Cancel active gesture immediately |

---

## Custom Gestures

Open **Custom gestures**, enter a name, select an action, and click **Record 8 samples**. Hold **Alt + Shift** and draw each sample on your trackpad, lifting between strokes. Open strokes preserve drawing direction; closed shapes align cyclically for accurate matching.

---

## Architecture

- **`src/input.rs`** — High-priority Raw Input HID decoder with zero-allocation buffer reuse, sleep/wake recovery, and non-blocking `WH_KEYBOARD_LL` modifier watcher.
- **`src/engine.rs`** — Always-awake gesture engine thread with exact dwell and repeat-seek timers, decoupled from the GUI.
- **`src/overlay.rs`** — Native Win32 `UpdateLayeredWindow` per-pixel alpha Liquid Glass overlays with 4× rotated-grid supersampling, damped spring physics, optional live desktop blur, and `Condvar` sleep (~0% CPU idle).
- **`src/actions.rs` & `src/brightness.rs`** — Persistent COM audio endpoint cache, pre-warmed coalesced brightness lane, and async PNG screenshot capture (`Pictures\FluxPad`).
- **`src/ui.rs` & `src/icon.rs`** — Adaptive Windows 10/11 Light/Dark control panel with 4× MSAA, native Segoe UI, custom sliders, 2×2 shortcut grid, live trackpad visualizer, and close-to-tray.
- **`src/win_theme.rs`** — OS build detection (`RtlGetVersion`), dark-mode attr `20`→`19` fallback, Win11 DWM gating (`22000+`), `WDA_EXCLUDEFROMCAPTURE` gating (`19041+`), and per-monitor DPI scaling.
- **`installer/` & `uninstaller/`** — Native self-contained Windows 10 & 11 Setup and Uninstall executables (zero admin required).

---

## Build from Source

Requires the **Rust stable MSVC toolchain** and **Visual Studio Build Tools with the Windows 10/11 SDK**.

```powershell
cargo test --locked
$env:RUSTFLAGS = "-C target-feature=+crt-static"
cargo build --release --locked
New-Item -ItemType Directory -Force dist | Out-Null
Copy-Item target\release\fluxpad.exe dist\FluxPad.exe -Force
cargo build --release --manifest-path uninstaller\Cargo.toml
Copy-Item uninstaller\target\release\fluxpad-uninstall.exe dist\FluxPad-Uninstall-1.1.0.exe -Force
cargo build --release --manifest-path installer\Cargo.toml
Copy-Item installer\target\release\fluxpad-setup.exe dist\FluxPad-Setup-1.1.0.exe -Force
```

---

## Data Locations

- **Settings:** `%LOCALAPPDATA%\FluxPad\settings.json` (auto-migrates legacy `%LOCALAPPDATA%\AltTrackpadRust\settings.json` if present)
- **Screenshots:** `Pictures\FluxPad`
- **Privacy:** Zero telemetry, zero analytics, and zero network connections at runtime.

---

## License & Open Source

FluxPad is **free and open-source software** released under the [**MIT License**](LICENSE).

You are free to:
- **Use** it personally or commercially, at zero cost
- **Edit & fork** the source code to customize it however you want
- **Share & redistribute** original or modified versions (just keep the copyright and license notice)

Contributions, bug reports, and pull requests are welcome!
