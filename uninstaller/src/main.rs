#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! Standalone native Windows 10 & 11 uninstaller for FluxPad.
//! Removes running FluxPad processes, Windows startup entries, Start Menu and
//! Desktop shortcuts, the Add/Remove Programs registry entry, the installed
//! %LOCALAPPDATA%\Programs\FluxPad folder, and optionally saved user settings.

use std::{
    ffi::c_void,
    fs,
    mem::{size_of, zeroed},
    os::windows::process::CommandExt,
    path::PathBuf,
    ptr::null,
    sync::atomic::{AtomicBool, AtomicIsize, Ordering},
};

const VERSION: &str = "1.1.0";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

type Handle = isize;

#[repr(C)]
struct WndClassW {
    style: u32,
    proc: Option<unsafe extern "system" fn(Handle, u32, usize, isize) -> isize>,
    cls_extra: i32,
    wnd_extra: i32,
    instance: Handle,
    icon: Handle,
    cursor: Handle,
    background: Handle,
    menu: *const u16,
    name: *const u16,
}

#[repr(C)]
struct Msg {
    hwnd: Handle,
    msg: u32,
    w: usize,
    l: isize,
    time: u32,
    x: i32,
    y: i32,
    private: u32,
}

#[repr(C)]
struct OsVersionInfoW {
    size: u32,
    major: u32,
    minor: u32,
    build: u32,
    platform_id: u32,
    csd: [u16; 128],
}

#[link(name = "ntdll")]
extern "system" {
    fn RtlGetVersion(info: *mut OsVersionInfoW) -> i32;
}

#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(name: *const u16) -> Handle;
}

#[link(name = "user32")]
extern "system" {
    fn RegisterClassW(c: *const WndClassW) -> u16;
    fn CreateWindowExW(
        ex: u32,
        class: *const u16,
        title: *const u16,
        style: u32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        parent: Handle,
        menu: Handle,
        instance: Handle,
        param: *const c_void,
    ) -> Handle;
    fn DefWindowProcW(hwnd: Handle, msg: u32, w: usize, l: isize) -> isize;
    fn ShowWindow(hwnd: Handle, cmd: i32) -> i32;
    fn UpdateWindow(hwnd: Handle) -> i32;
    fn GetMessageW(msg: *mut Msg, hwnd: Handle, min: u32, max: u32) -> i32;
    fn TranslateMessage(msg: *const Msg) -> i32;
    fn DispatchMessageW(msg: *const Msg) -> isize;
    fn PostQuitMessage(code: i32);
    fn SendMessageW(hwnd: Handle, msg: u32, w: usize, l: isize) -> isize;
    fn SetWindowTextW(hwnd: Handle, text: *const u16) -> i32;
    fn EnableWindow(hwnd: Handle, enable: i32) -> i32;
    fn LoadCursorW(inst: Handle, name: *const u16) -> Handle;
    fn LoadIconW(inst: Handle, name: *const u16) -> Handle;
    fn GetSystemMetrics(index: i32) -> i32;
    fn GetDpiForSystem() -> u32;
    fn DestroyWindow(hwnd: Handle) -> i32;
}

#[link(name = "gdi32")]
extern "system" {
    fn CreateFontW(
        height: i32,
        width: i32,
        escapement: i32,
        orientation: i32,
        weight: i32,
        italic: u32,
        underline: u32,
        strike: u32,
        charset: u32,
        out_precision: u32,
        clip_precision: u32,
        quality: u32,
        pitch: u32,
        face: *const u16,
    ) -> Handle;
    fn CreateSolidBrush(color: u32) -> Handle;
    fn SetBkMode(dc: Handle, mode: i32) -> i32;
    fn SetTextColor(dc: Handle, color: u32) -> u32;
}

#[link(name = "advapi32")]
extern "system" {
    fn RegOpenKeyExW(
        root: isize,
        path: *const u16,
        options: u32,
        access: u32,
        key: *mut isize,
    ) -> i32;
    fn RegDeleteValueW(key: isize, name: *const u16) -> i32;
    fn RegDeleteKeyW(root: isize, path: *const u16) -> i32;
    fn RegCloseKey(key: isize) -> i32;
}

#[link(name = "dwmapi")]
extern "system" {
    fn DwmSetWindowAttribute(hwnd: Handle, attr: u32, val: *const c_void, size: u32) -> i32;
}

const HKEY_CURRENT_USER: isize = 0x8000_0001u32 as i32 as isize;
const WS_OVERLAPPED: u32 = 0x0000_0000;
const WS_CAPTION: u32 = 0x00C0_0000;
const WS_SYSMENU: u32 = 0x0008_0000;
const WS_MINIMIZEBOX: u32 = 0x0002_0000;
const WS_CHILD: u32 = 0x4000_0000;
const WS_VISIBLE: u32 = 0x1000_0000;
const WS_TABSTOP: u32 = 0x0001_0000;
const BS_AUTOCHECKBOX: u32 = 0x0003;
const BS_DEFPUSHBUTTON: u32 = 0x0001;
const BM_GETCHECK: u32 = 0x00F0;
const WM_SETFONT: u32 = 0x0030;
const WM_COMMAND: u32 = 0x0111;
const WM_DESTROY: u32 = 0x0002;
const WM_CTLCOLORSTATIC: u32 = 0x0138;
const WM_CTLCOLORBTN: u32 = 0x0135;
const STM_SETIMAGE: u32 = 0x0172;
const SS_ICON: u32 = 0x0003;

const ID_CHK_SETTINGS: usize = 101;
const ID_BTN_UNINSTALL: usize = 201;
const ID_BTN_CANCEL: usize = 202;

static H_CHK_SETTINGS: AtomicIsize = AtomicIsize::new(0);
static H_BTN_UNINSTALL: AtomicIsize = AtomicIsize::new(0);
static H_BTN_CANCEL: AtomicIsize = AtomicIsize::new(0);
static H_STATUS: AtomicIsize = AtomicIsize::new(0);
static H_BRUSH_BG: AtomicIsize = AtomicIsize::new(0);
static DONE: AtomicBool = AtomicBool::new(false);

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

fn install_dir() -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_else(|| ".".into()))
        .join("Programs")
        .join("FluxPad")
}

fn settings_dir() -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_else(|| ".".into())).join("FluxPad")
}

fn legacy_settings_dir() -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_else(|| ".".into()))
        .join("AltTrackpadRust")
}

fn os_label() -> &'static str {
    unsafe {
        let mut info: OsVersionInfoW = zeroed();
        info.size = size_of::<OsVersionInfoW>() as u32;
        if RtlGetVersion(&mut info) == 0 && info.build >= 22000 {
            "Windows 11"
        } else {
            "Windows 10"
        }
    }
}

fn remove_reg_value(subkey: &str, name: &str) {
    unsafe {
        let mut key: isize = 0;
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            wide(subkey).as_ptr(),
            0,
            0x20006, // KEY_WRITE
            &mut key,
        ) == 0
        {
            RegDeleteValueW(key, wide(name).as_ptr());
            RegCloseKey(key);
        }
    }
}

fn perform_uninstall(remove_settings: bool) -> String {
    // 1. Stop running FluxPad instances cleanly.
    let _ = std::process::Command::new("taskkill.exe")
        .args(["/IM", "fluxpad.exe", "/F"])
        .creation_flags(CREATE_NO_WINDOW)
        .status();
    std::thread::sleep(std::time::Duration::from_millis(250));

    // 2. Remove startup Run entries and Add/Remove Programs registration.
    let run_key = r"Software\Microsoft\Windows\CurrentVersion\Run";
    remove_reg_value(run_key, "FluxPad");
    remove_reg_value(run_key, "ALT Trackpad");
    unsafe {
        RegDeleteKeyW(
            HKEY_CURRENT_USER,
            wide(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\FluxPad").as_ptr(),
        );
    }

    // 3. Remove Start Menu & Desktop shortcuts.
    if let Some(appdata) = std::env::var_os("APPDATA") {
        let lnk = PathBuf::from(appdata)
            .join(r"Microsoft\Windows\Start Menu\Programs\FluxPad.lnk");
        let _ = fs::remove_file(lnk);
    }
    if let Some(profile) = std::env::var_os("USERPROFILE") {
        let lnk = PathBuf::from(profile).join(r"Desktop\FluxPad.lnk");
        let _ = fs::remove_file(lnk);
    }

    // 4. Optionally remove saved settings and custom gestures.
    if remove_settings {
        let _ = fs::remove_dir_all(settings_dir());
        let _ = fs::remove_dir_all(legacy_settings_dir());
    }

    // 5. Remove installed application directory (handle self-delete if running from inside it).
    let dir = install_dir();
    let self_inside = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|par| par == dir))
        .unwrap_or(false);

    if self_inside {
        let cmd = format!(
            "ping 127.0.0.1 -n 3 > nul & rmdir /S /Q \"{}\"",
            dir.to_string_lossy()
        );
        let _ = std::process::Command::new("cmd.exe")
            .args(["/C", &cmd])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
    } else if dir.exists() {
        let _ = fs::remove_dir_all(&dir);
    }

    if remove_settings {
        "FluxPad and all saved settings have been removed.".into()
    } else {
        "FluxPad has been uninstalled. Your saved settings were kept.".into()
    }
}

unsafe fn checked(h: Handle) -> bool {
    SendMessageW(h, BM_GETCHECK, 0, 0) == 1
}

unsafe extern "system" fn wnd_proc(hwnd: Handle, msg: u32, w: usize, l: isize) -> isize {
    match msg {
        WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => {
            let dc = w as Handle;
            SetBkMode(dc, 1);
            SetTextColor(dc, 0x00_1F_1D_1D);
            return H_BRUSH_BG.load(Ordering::Acquire);
        }
        WM_COMMAND => {
            let id = w & 0xFFFF;
            if id == ID_BTN_CANCEL {
                DestroyWindow(hwnd);
                return 0;
            }
            if id == ID_BTN_UNINSTALL {
                if DONE.load(Ordering::Acquire) {
                    DestroyWindow(hwnd);
                    return 0;
                }
                let btn = H_BTN_UNINSTALL.load(Ordering::Acquire);
                let cancel = H_BTN_CANCEL.load(Ordering::Acquire);
                let chk = H_CHK_SETTINGS.load(Ordering::Acquire);
                let st = H_STATUS.load(Ordering::Acquire);
                EnableWindow(btn, 0);
                EnableWindow(cancel, 0);
                EnableWindow(chk, 0);
                SetWindowTextW(st, wide("Removing FluxPad…").as_ptr());
                UpdateWindow(hwnd);

                let summary = perform_uninstall(checked(chk));
                DONE.store(true, Ordering::Release);
                SetWindowTextW(st, wide(&summary).as_ptr());
                SetWindowTextW(btn, wide("Close").as_ptr());
                EnableWindow(btn, 1);
                return 0;
            }
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            return 0;
        }
        _ => (),
    }
    DefWindowProcW(hwnd, msg, w, l)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "/S" || a == "--silent") {
        let remove_settings = args.iter().any(|a| a == "--remove-settings");
        perform_uninstall(remove_settings);
        return;
    }

    unsafe {
        let dpi = GetDpiForSystem().max(96) as f32 / 96.0;
        let s = |v: f32| (v * dpi).round() as i32;

        let brush = CreateSolidBrush(0x00_F7_F2_F2);
        H_BRUSH_BG.store(brush, Ordering::Release);

        let inst = GetModuleHandleW(null());
        let cls_name = wide("FluxPadUninstallWindow");
        let icon = LoadIconW(inst, 1usize as *const u16);
        let cls = WndClassW {
            style: 0,
            proc: Some(wnd_proc),
            cls_extra: 0,
            wnd_extra: 0,
            instance: inst,
            icon,
            cursor: LoadCursorW(0, 32512usize as *const u16),
            background: brush,
            menu: null(),
            name: cls_name.as_ptr(),
        };
        RegisterClassW(&cls);

        let win_w = s(460.0);
        let win_h = s(300.0);
        let sx = (GetSystemMetrics(0) - win_w) / 2;
        let sy = (GetSystemMetrics(1) - win_h) / 2;

        let hwnd = CreateWindowExW(
            0,
            cls_name.as_ptr(),
            wide("Uninstall FluxPad").as_ptr(),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX,
            sx.max(0),
            sy.max(0),
            win_w,
            win_h,
            0,
            0,
            inst,
            null(),
        );

        let mut info: OsVersionInfoW = zeroed();
        info.size = size_of::<OsVersionInfoW>() as u32;
        if RtlGetVersion(&mut info) == 0 && info.build >= 22000 {
            let round: u32 = 2;
            DwmSetWindowAttribute(hwnd, 33, &round as *const u32 as _, 4);
        }

        let face = wide("Segoe UI");
        let font_title = CreateFontW(-s(20.0), 0, 0, 0, 600, 0, 0, 0, 1, 0, 0, 5, 0, face.as_ptr());
        let font_body = CreateFontW(-s(13.0), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, face.as_ptr());
        let font_sub = CreateFontW(-s(12.0), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, face.as_ptr());

        let make = |class: &str, text: &str, style: u32, x: f32, y: f32, w: f32, h: f32, id: usize, font: Handle| -> Handle {
            let ctrl = CreateWindowExW(
                0,
                wide(class).as_ptr(),
                wide(text).as_ptr(),
                WS_CHILD | WS_VISIBLE | style,
                s(x),
                s(y),
                s(w),
                s(h),
                hwnd,
                id as Handle,
                inst,
                null(),
            );
            if font != 0 {
                SendMessageW(ctrl, WM_SETFONT, font as usize, 1);
            }
            ctrl
        };

        let icon_ctrl = make("STATIC", "", SS_ICON, 28.0, 24.0, 48.0, 48.0, 0, 0);
        SendMessageW(icon_ctrl, STM_SETIMAGE, 1, icon);

        make("STATIC", "Uninstall FluxPad", 0, 88.0, 24.0, 340.0, 28.0, 0, font_title);
        let subtitle = format!("Version {VERSION} · Detected {} · No admin required", os_label());
        make("STATIC", &subtitle, 0, 88.0, 53.0, 340.0, 20.0, 0, font_sub);

        let info_line = format!(
            "Removes FluxPad from {}, shortcuts, and startup.",
            install_dir().display()
        );
        make("STATIC", &info_line, 0, 28.0, 92.0, 400.0, 36.0, 0, font_sub);

        let chk_settings = make(
            "BUTTON",
            "Also remove saved settings and custom gestures",
            BS_AUTOCHECKBOX | WS_TABSTOP,
            30.0,
            136.0,
            390.0,
            24.0,
            ID_CHK_SETTINGS,
            font_body,
        );
        H_CHK_SETTINGS.store(chk_settings, Ordering::Release);

        let status = make(
            "STATIC",
            "Ready to uninstall.",
            0,
            28.0,
            178.0,
            400.0,
            28.0,
            0,
            font_sub,
        );
        H_STATUS.store(status, Ordering::Release);

        let btn_cancel = make("BUTTON", "Cancel", WS_TABSTOP, 236.0, 218.0, 90.0, 32.0, ID_BTN_CANCEL, font_body);
        let btn_uninst = make("BUTTON", "Uninstall", BS_DEFPUSHBUTTON | WS_TABSTOP, 336.0, 218.0, 94.0, 32.0, ID_BTN_UNINSTALL, font_body);
        H_BTN_CANCEL.store(btn_cancel, Ordering::Release);
        H_BTN_UNINSTALL.store(btn_uninst, Ordering::Release);

        ShowWindow(hwnd, 5);
        UpdateWindow(hwnd);

        let mut msg: Msg = zeroed();
        while GetMessageW(&mut msg, 0, 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
