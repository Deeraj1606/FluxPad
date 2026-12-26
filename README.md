# FluxPad

Native Rust desktop application for **Windows 10 (1809+) and Windows 11** that turns your laptop touchpad into an Alt-activated control surface with an Apple Liquid Glass floating overlay.

## Download & Install (Windows 10 & 11)

Grab the latest binaries from the [Releases](https://github.com/Deeraj1606/FluxPad/releases) page:

- **`FluxPad-Setup-1.0.0.exe`** — Recommended per-user installer (**no admin rights required**). Installs to `%LOCALAPPDATA%\Programs\FluxPad`, installs the companion uninstaller, creates optional Start Menu / Desktop shortcuts, configures optional Windows startup, and registers in **Settings → Apps**. Supports silent install with `/S` or `--silent`.
- **`FluxPad.exe`** — Standalone portable executable (statically linked CRT; runs on fresh Windows 10/11 PCs without extra runtimes).
- **`FluxPad-Uninstall-1.0.0.exe`** — Standalone uninstaller. Removes FluxPad, shortcuts, startup entries, and Add/Remove Programs registration, with an option to also delete saved settings and custom gestures. Supports silent uninstall with `/S` (add `--remove-settings` to also clear saved settings).

Verify downloads against **`SHA256SUMS.txt`**.

## Controls

Hold **Alt** and touch your trackpad with one finger:

- **Top zone:** slide horizontally across 4 shortcut slots and lift to trigger (default: Antigravity, Pause, Mute / Unmute, Screenshot).
- **Left zone:** swipe vertically for screen brightness (pre-warmed WMI bridge with DDC/CI fallback).
- **Right zone:** swipe vertically for master system volume (cached COM audio endpoint).
- **Bottom zone:** push left or right to seek media (configurable initial jump, repeat step, and repeat interval while holding).
- **Centre:** safe area (normal cursor movement).
- **Escape** or releasing **Alt** cancels an active gesture immediately.

Clicking **×** minimizes FluxPad to the system tray so the always-awake backend keeps running at ~0% CPU. Right-click the tray icon and choose **Exit FluxPad** to quit completely.

## Custom Gestures

Open **Custom gestures**, enter a name, pick an action, and click **Record 8 samples**. Hold **Alt + Shift** and draw each sample on the trackpad, lifting between strokes. Open strokes preserve drawing direction; closed shapes align cyclically.

## Features & Architecture

- **Always-awake backend (`src/input.rs`, `src/engine.rs`):** high-priority Raw Input HID decoder with zero-allocation buffer reuse, sleep/wake recovery, non-blocking `WH_KEYBOARD_LL` modifier watcher, and a dedicated gesture engine thread with exact dwell and repeat-seek timers.
- **Native Win32 Liquid Glass overlay (`src/overlay.rs`):** `UpdateLayeredWindow` per-pixel alpha glassmorphism with 4× rotated-grid supersampling, damped spring physics, live blurred desktop backdrop (when Transparency Effects are enabled and `WDA_EXCLUDEFROMCAPTURE` is supported), analytic specular rims, and Condvar sleep at ~0% CPU when hidden or settled.
- **Multi-lane actions (`src/actions.rs`, `src/brightness.rs`):** persistent COM audio endpoint cache, pre-warmed coalesced brightness bridge, and async PNG screenshot capture (`Pictures\FluxPad`).
- **Apple-inspired control panel (`src/ui.rs`, `src/icon.rs`):** 4× MSAA, native Segoe UI typography, adaptive Light/Dark mode matching Windows, custom smooth sliders, 2×2 shortcut grid, live trackpad visualizer, and interactive zone calibration.
- **Windows 10 & 11 compatibility (`src/win_theme.rs`):** exact OS build detection via `RtlGetVersion`, dark-mode attr `20`→`19` fallback, Win11-only DWM gating (`22000+`), `WDA_EXCLUDEFROMCAPTURE` gating (`19041+`), `Segoe UI Variable Display`→`Segoe UI` fallback, and embedded `PerMonitorV2` manifest, icon, and `VERSIONINFO`.

## Data Locations

- **Settings:** `%LOCALAPPDATA%\FluxPad\settings.json` (auto-migrates legacy `%LOCALAPPDATA%\AltTrackpadRust\settings.json` if present)
- **Screenshots:** `Pictures\FluxPad`

## Build from Source

Requires Rust stable MSVC toolchain and Visual Studio Build Tools with the Windows 10/11 SDK.

```powershell
cargo test --locked
$env:RUSTFLAGS = "-C target-feature=+crt-static"
cargo build --release --locked
New-Item -ItemType Directory -Force dist | Out-Null
Copy-Item target\release\fluxpad.exe dist\FluxPad.exe -Force
cargo build --release --manifest-path uninstaller\Cargo.toml
Copy-Item uninstaller\target\release\fluxpad-uninstall.exe dist\FluxPad-Uninstall-1.0.0.exe -Force
cargo build --release --manifest-path installer\Cargo.toml
Copy-Item installer\target\release\fluxpad-setup.exe dist\FluxPad-Setup-1.0.0.exe -Force
```

## License

MIT — see [LICENSE](LICENSE).
