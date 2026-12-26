#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! Standalone single-file installer for FluxPad (Windows 10 & Windows 11).
//! Zero admin required: installs per-user to %LOCALAPPDATA%\Programs\FluxPad,
//! creates optional Start Menu / Desktop shortcuts, configures Windows startup,
//! and registers cleanly in Settings -> Apps / Add or Remove Programs.

use std::{
    ffi::c_void,
    fs,
    mem::{size_of, zeroed},
    os::windows::process::CommandExt,
    path::PathBuf,
    ptr::{null, null_mut},
    sync::atomic::{AtomicBool, AtomicIsize, Ordering},
};

const PAYLOAD: &[u8] = include_bytes!("../../dist/FluxPad.exe");
const UNINSTALL_PAYLOAD: &[u8] = include_bytes!("../../dist/FluxPad-Uninstall-1.0.0.exe");
const VERSION: &str = "1.0.0";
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
    fn MessageBoxW(hwnd: Handle, text: *const u16, caption: *const u16, utype: u32) -> i32;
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
    fn RegCreateKeyExW(
        root: isize,
        path: *const u16,
        reserved: u32,
        class: *mut u16,
        options: u32,
        access: u32,
        security: *const u8,
        key: *mut isize,
        disposition: *mut u32,
    ) -> i32;
    fn RegSetValueExW(
        key: isize,
        name: *const u16,
        reserved: u32,
        kind: u32,
        data: *const u8,
        size: u32,
    ) -> i32;
    fn RegDeleteValueW(key: isize, name: *const u16) -> i32;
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
const BM_SETCHECK: u32 = 0x00F1;
const WM_SETFONT: u32 = 0x0030;
const WM_COMMAND: u32 = 0x0111;
const WM_DESTROY: u32 = 0x0002;
const WM_CTLCOLORSTATIC: u32 = 0x0138;
const WM_CTLCOLORBTN: u32 = 0x0135;
const STM_SETIMAGE: u32 = 0x0172;
const SS_ICON: u32 = 0x0003;

const ID_CHK_START_MENU: usize = 101;
const ID_CHK_DESKTOP: usize = 102;
const ID_CHK_STARTUP: usize = 103;
const ID_CHK_LAUNCH: usize = 104;
const ID_BTN_INSTALL: usize = 201;
const ID_BTN_CANCEL: usize = 202;

static H_CHK_START: AtomicIsize = AtomicIsize::new(0);
static H_CHK_DESK: AtomicIsize = AtomicIsize::new(0);
static H_CHK_RUN: AtomicIsize = AtomicIsize::new(0);
static H_CHK_LAUNCH: AtomicIsize = AtomicIsize::new(0);
static H_BTN_INSTALL: AtomicIsize = AtomicIsize::new(0);
static H_BTN_CANCEL: AtomicIsize = AtomicIsize::new(0);
static H_STATUS: AtomicIsize = AtomicIsize::new(0);
static H_BRUSH_BG: AtomicIsize = AtomicIsize::new(0);
static INSTALLED: AtomicBool = AtomicBool::new(false);

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

fn install_dir() -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_else(|| ".".into()))
        .join("Programs")
        .join("FluxPad")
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

fn set_reg_sz(subkey: &str, name: &str, value: &str) {
    unsafe {
        let mut key: isize = 0;
        if RegCreateKeyExW(
            HKEY_CURRENT_USER,
            wide(subkey).as_ptr(),
            0,
            null_mut(),
            0,
            0x2001f,
            null(),
            &mut key,
            null_mut(),
        ) == 0
        {
            let wv = wide(value);
            RegSetValueExW(key, wide(name).as_ptr(), 0, 1, wv.as_ptr() as _, (wv.len() * 2) as u32);
            RegCloseKey(key);
        }
    }
}

fn set_reg_dword(subkey: &str, name: &str, value: u32) {
    unsafe {
        let mut key: isize = 0;
        if RegCreateKeyExW(
            HKEY_CURRENT_USER,
            wide(subkey).as_ptr(),
            0,
            null_mut(),
            0,
            0x2001f,
            null(),
            &mut key,
            null_mut(),
        ) == 0
        {
            RegSetValueExW(key, wide(name).as_ptr(), 0, 4, &value as *const u32 as _, 4);
            RegCloseKey(key);
        }
    }
}

fn remove_reg_value(subkey: &str, name: &str) {
    unsafe {
        let mut key: isize = 0;
        if RegCreateKeyExW(
            HKEY_CURRENT_USER,
            wide(subkey).as_ptr(),
            0,
            null_mut(),
            0,
            0x2001f,
            null(),
            &mut key,
            null_mut(),
        ) == 0
        {
            RegDeleteValueW(key, wide(name).as_ptr());
            RegCloseKey(key);
        }
    }
}

fn create_shortcut_ps(lnk_path: &PathBuf, target: &PathBuf, desc: &str) {
    let script = format!(
        "$ws = New-Object -ComObject WScript.Shell; $s = $ws.CreateShortcut('{}'); $s.TargetPath = '{}'; $s.WorkingDirectory = '{}'; $s.Description = '{}'; $s.IconLocation = '{} ,0'; $s.Save()",
        lnk_path.display().to_string().replace('\'', "''"),
        target.display().to_string().replace('\'', "''"),
        target.parent().unwrap_or(target).display().to_string().replace('\'', "''"),
        desc.replace('\'', "''"),
        target.display().to_string().replace('\'', "''"),
    );
    let _ = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", &script])
        .creation_flags(CREATE_NO_WINDOW)
        .status();
}

fn perform_install(
    create_start_menu: bool,
    create_desktop: bool,
    enable_startup: bool,
    launch_after: bool,
) -> Result<PathBuf, String> {
    // Stop any running FluxPad process cleanly before replacing the binary.
    let _ = std::process::Command::new("taskkill.exe")
        .args(["/IM", "fluxpad.exe", "/F"])
        .creation_flags(CREATE_NO_WINDOW)
        .status();
    std::thread::sleep(std::time::Duration::from_millis(250));

    let dir = install_dir();
    fs::create_dir_all(&dir).map_err(|e| format!("Could not create folder: {e}"))?;
    let exe = dir.join("fluxpad.exe");
    let tmp = dir.join("fluxpad.exe.tmp");
    fs::write(&tmp, PAYLOAD).map_err(|e| format!("Could not write fluxpad.exe: {e}"))?;
    fs::rename(&tmp, &exe).map_err(|e| format!("Could not finalize fluxpad.exe: {e}"))?;

    let uninst_exe = dir.join("FluxPad-Uninstall.exe");
    let uninst_tmp = dir.join("FluxPad-Uninstall.exe.tmp");
    fs::write(&uninst_tmp, UNINSTALL_PAYLOAD)
        .map_err(|e| format!("Could not write FluxPad-Uninstall.exe: {e}"))?;
    fs::rename(&uninst_tmp, &uninst_exe)
        .map_err(|e| format!("Could not finalize FluxPad-Uninstall.exe: {e}"))?;

    if create_start_menu {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            let lnk = PathBuf::from(appdata)
                .join(r"Microsoft\Windows\Start Menu\Programs\FluxPad.lnk");
            create_shortcut_ps(&lnk, &exe, "FluxPad trackpad gesture control");
        }
    }

    if create_desktop {
        if let Some(profile) = std::env::var_os("USERPROFILE") {
            let lnk = PathBuf::from(profile).join(r"Desktop\FluxPad.lnk");
            create_shortcut_ps(&lnk, &exe, "FluxPad trackpad gesture control");
        }
    }

    let run_key = r"Software\Microsoft\Windows\CurrentVersion\Run";
    if enable_startup {
        set_reg_sz(run_key, "FluxPad", &format!("\"{}\" --tray", exe.display()));
    } else {
        remove_reg_value(run_key, "FluxPad");
    }
    remove_reg_value(run_key, "ALT Trackpad");

    // Register in Windows Settings -> Apps / Add or Remove Programs.
    let uninst = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\FluxPad";
    set_reg_sz(uninst, "DisplayName", "FluxPad");
    set_reg_sz(uninst, "DisplayVersion", VERSION);
    set_reg_sz(uninst, "Publisher", "FluxPad");
    set_reg_sz(uninst, "InstallLocation", &dir.to_string_lossy());
    set_reg_sz(uninst, "DisplayIcon", &format!("{},0", exe.display()));
    set_reg_sz(uninst, "UninstallString", &format!("\"{}\"", uninst_exe.display()));
    set_reg_sz(
        uninst,
        "QuietUninstallString",
        &format!("\"{}\" /S", uninst_exe.display()),
    );
    set_reg_dword(uninst, "NoModify", 1);
    set_reg_dword(uninst, "NoRepair", 1);
    let kb = (((PAYLOAD.len() + UNINSTALL_PAYLOAD.len()) / 1024) as u32).max(1);
    set_reg_dword(uninst, "EstimatedSize", kb);

    if launch_after {
        let _ = std::process::Command::new(&exe).spawn();
    }
    Ok(exe)
}

unsafe fn checked(h: Handle) -> bool {
    SendMessageW(h, BM_GETCHECK, 0, 0) == 1
}

unsafe extern "system" fn wnd_proc(hwnd: Handle, msg: u32, w: usize, l: isize) -> isize {
    match msg {
        WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => {
            let dc = w as Handle;
            SetBkMode(dc, 1);
            SetTextColor(dc, 0x00_1F_1D_1D); // #1D1D1F
            return H_BRUSH_BG.load(Ordering::Acquire);
        }
        WM_COMMAND => {
            let id = w & 0xFFFF;
            if id == ID_BTN_CANCEL {
                DestroyWindow(hwnd);
                return 0;
            }
            if id == ID_BTN_INSTALL {
                if INSTALLED.load(Ordering::Acquire) {
                    DestroyWindow(hwnd);
                    return 0;
                }
                let btn = H_BTN_INSTALL.load(Ordering::Acquire);
                let cancel = H_BTN_CANCEL.load(Ordering::Acquire);
                let st = H_STATUS.load(Ordering::Acquire);
                EnableWindow(btn, 0);
                EnableWindow(cancel, 0);
                SetWindowTextW(st, wide("Installing FluxPad…").as_ptr());
                UpdateWindow(hwnd);

                let res = perform_install(
                    checked(H_CHK_START.load(Ordering::Acquire)),
                    checked(H_CHK_DESK.load(Ordering::Acquire)),
                    checked(H_CHK_RUN.load(Ordering::Acquire)),
                    checked(H_CHK_LAUNCH.load(Ordering::Acquire)),
                );
                match res {
                    Ok(_) => {
                        INSTALLED.store(true, Ordering::Release);
                        SetWindowTextW(st, wide("FluxPad is installed and ready.").as_ptr());
                        SetWindowTextW(btn, wide("Finish").as_ptr());
                        EnableWindow(btn, 1);
                    }
                    Err(e) => {
                        SetWindowTextW(st, wide("Installation failed.").as_ptr());
                        MessageBoxW(
                            hwnd,
                            wide(&e).as_ptr(),
                            wide("FluxPad Setup").as_ptr(),
                            0x0000_0010,
                        );
                        EnableWindow(btn, 1);
                        EnableWindow(cancel, 1);
                    }
                }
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
        let _ = perform_install(true, true, true, true);
        return;
    }

    unsafe {
        let dpi = GetDpiForSystem().max(96) as f32 / 96.0;
        let s = |v: f32| (v * dpi).round() as i32;

        let brush = CreateSolidBrush(0x00_F7_F2_F2); // #F2F2F7 calm Apple light ground
        H_BRUSH_BG.store(brush, Ordering::Release);

        let inst = GetModuleHandleW(null());
        let cls_name = wide("FluxPadSetupWindow");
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
        let win_h = s(360.0);
        let sx = (GetSystemMetrics(0) - win_w) / 2;
        let sy = (GetSystemMetrics(1) - win_h) / 2;

        let hwnd = CreateWindowExW(
            0,
            cls_name.as_ptr(),
            wide("FluxPad Setup").as_ptr(),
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
        // Native Windows 11 rounded corners when available.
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

        make("STATIC", "Install FluxPad", 0, 88.0, 24.0, 340.0, 28.0, 0, font_title);
        let subtitle = format!("Version {VERSION} · Detected {} · No admin required", os_label());
        make("STATIC", &subtitle, 0, 88.0, 53.0, 340.0, 20.0, 0, font_sub);

        let dest = format!("Install folder: {}", install_dir().display());
        make("STATIC", &dest, 0, 28.0, 92.0, 396.0, 20.0, 0, font_sub);

        let chk_start = make("BUTTON", "Create Start Menu shortcut", BS_AUTOCHECKBOX | WS_TABSTOP, 30.0, 126.0, 360.0, 24.0, ID_CHK_START_MENU, font_body);
        let chk_desk = make("BUTTON", "Create Desktop shortcut", BS_AUTOCHECKBOX | WS_TABSTOP, 30.0, 154.0, 360.0, 24.0, ID_CHK_DESKTOP, font_body);
        let chk_run = make("BUTTON", "Start FluxPad with Windows", BS_AUTOCHECKBOX | WS_TABSTOP, 30.0, 182.0, 360.0, 24.0, ID_CHK_STARTUP, font_body);
        let chk_launch = make("BUTTON", "Launch FluxPad after installation", BS_AUTOCHECKBOX | WS_TABSTOP, 30.0, 210.0, 360.0, 24.0, ID_CHK_LAUNCH, font_body);
        for c in [chk_start, chk_desk, chk_run, chk_launch] {
            SendMessageW(c, BM_SETCHECK, 1, 0);
        }
        H_CHK_START.store(chk_start, Ordering::Release);
        H_CHK_DESK.store(chk_desk, Ordering::Release);
        H_CHK_RUN.store(chk_run, Ordering::Release);
        H_CHK_LAUNCH.store(chk_launch, Ordering::Release);

        let status = make("STATIC", "Ready to install.", 0, 28.0, 250.0, 396.0, 22.0, 0, font_sub);
        H_STATUS.store(status, Ordering::Release);

        let btn_cancel = make("BUTTON", "Cancel", WS_TABSTOP, 236.0, 280.0, 90.0, 32.0, ID_BTN_CANCEL, font_body);
        let btn_install = make("BUTTON", "Install", BS_DEFPUSHBUTTON | WS_TABSTOP, 336.0, 280.0, 94.0, 32.0, ID_BTN_INSTALL, font_body);
        H_BTN_CANCEL.store(btn_cancel, Ordering::Release);
        H_BTN_INSTALL.store(btn_install, Ordering::Release);

        ShowWindow(hwnd, 5);
        UpdateWindow(hwnd);

        let mut msg: Msg = zeroed();
        while GetMessageW(&mut msg, 0, 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
