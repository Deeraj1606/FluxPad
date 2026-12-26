#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod actions;
mod automation;
mod brightness;
mod core;
mod engine;
mod handwriting;
mod icon;
mod icons;
mod input;
mod overlay;
mod resolve;
mod signature;
mod startup;
mod ui;
mod win_actions;
mod win_theme;

fn run_uninstall() {
    use std::os::windows::process::CommandExt;
    #[link(name = "user32")]
    extern "system" {
        fn MessageBoxW(hwnd: isize, text: *const u16, caption: *const u16, utype: u32) -> i32;
    }
    let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
    let answer = unsafe {
        MessageBoxW(
            0,
            wide("Uninstall FluxPad from this computer?\n\nYour saved settings in %LOCALAPPDATA%\\FluxPad will be kept.").as_ptr(),
            wide("Uninstall FluxPad").as_ptr(),
            0x0000_0004 | 0x0000_0020, // MB_YESNO | MB_ICONQUESTION
        )
    };
    if answer != 6 {
        // IDYES = 6
        return;
    }

    let _ = startup::set(false);

    // Clean Uninstall registry key & shortcuts.
    let ps = r#"
$ErrorActionPreference = 'SilentlyContinue'
$myPid = [int]$env:FLUXPAD_PID
Get-Process -Name fluxpad | Where-Object { $_.Id -ne $myPid } | Stop-Process -Force
Remove-Item -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\FluxPad' -Recurse -Force
$desktop = [Environment]::GetFolderPath('Desktop')
$startMenu = Join-Path ([Environment]::GetFolderPath('Programs')) 'FluxPad.lnk'
Remove-Item -Path (Join-Path $desktop 'FluxPad.lnk') -Force
Remove-Item -Path $startMenu -Force
"#;
    let _ = std::process::Command::new("powershell.exe")
        .env("FLUXPAD_PID", std::process::id().to_string())
        .args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", ps])
        .creation_flags(0x0800_0000)
        .status();

    // Schedule removal of install directory after this process exits.
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let dir_str = dir.to_string_lossy();
            if dir_str.to_lowercase().contains("fluxpad") {
                let cmd = format!("ping 127.0.0.1 -n 3 > nul & rmdir /S /Q \"{}\"", dir_str);
                let _ = std::process::Command::new("cmd.exe")
                    .args(["/C", &cmd])
                    .creation_flags(0x0800_0000)
                    .spawn();
            }
        }
    }

    unsafe {
        MessageBoxW(
            0,
            wide("FluxPad has been uninstalled.").as_ptr(),
            wide("Uninstall FluxPad").as_ptr(),
            0x0000_0040, // MB_ICONINFORMATION
        );
    }
}

fn main() {
    if std::env::args().any(|a| a == "--probe-devices") {
        let devices = input::enumerate_devices();
        let report = input::format_diagnostics(&devices, true, true);
        // Attach to parent console so output prints cleanly in PowerShell/cmd even in windows subsystem builds.
        #[link(name = "kernel32")]
        extern "system" {
            fn AttachConsole(pid: u32) -> i32;
        }
        unsafe {
            AttachConsole(u32::MAX);
        }
        print!("{report}");
        let out_path = core::settings_dir().join("device-diagnostics.txt");
        let _ = std::fs::create_dir_all(core::settings_dir());
        let _ = std::fs::write(&out_path, &report);
        return;
    }
    if std::env::args().any(|a| a == "--uninstall") {
        run_uninstall();
        return;
    }
    if std::env::args().nth(1).is_some_and(|a| a == "--brightness-probe") {
        for arg in std::env::args().skip(2) {
            if let Ok(percent) = arg.parse::<i32>() {
                println!("Set {percent}%: {:?}", brightness::set(percent));
            }
        }
        return;
    }
    if std::env::args().any(|a| a == "--enable-startup") {
        if let Err(e) = startup::set(true) {
            eprintln!("{e}");
            std::process::exit(1);
        }
        return;
    }
    if input::single_instance() {
        ui::run();
    }
}
