//! Windows 11 theme, transparency, reduced motion, DWM backdrop/rounding, and per-monitor DPI helpers.

use std::ffi::c_void;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SystemPrefs {
    pub dark: bool,
    pub transparency: bool,
    pub animations: bool,
}

impl Default for SystemPrefs {
    fn default() -> Self {
        Self {
            dark: true,
            transparency: true,
            animations: true,
        }
    }
}

type Key = isize;
const HKEY_CURRENT_USER: Key = 0x8000_0001u32 as i32 as isize;
const KEY_READ: u32 = 0x20019;
const SPI_GETCLIENTAREAANIMATION: u32 = 0x1042;

#[link(name = "advapi32")]
extern "system" {
    fn RegOpenKeyExW(
        hkey: Key,
        subkey: *const u16,
        options: u32,
        sam: u32,
        result: *mut Key,
    ) -> i32;
    fn RegQueryValueExW(
        hkey: Key,
        name: *const u16,
        reserved: *mut u32,
        kind: *mut u32,
        data: *mut u8,
        size: *mut u32,
    ) -> i32;
    fn RegCloseKey(hkey: Key) -> i32;
}

#[link(name = "user32")]
extern "system" {
    fn SystemParametersInfoW(
        action: u32,
        param: u32,
        pv_param: *mut c_void,
        win_ini: u32,
    ) -> i32;
    fn MonitorFromRect(rect: *const RectI, flags: u32) -> isize;
    fn GetDpiForSystem() -> u32;
    fn SetWindowDisplayAffinity(hwnd: isize, affinity: u32) -> i32;
}

#[link(name = "dwmapi")]
extern "system" {
    fn DwmSetWindowAttribute(
        hwnd: isize,
        attr: u32,
        value: *const c_void,
        size: u32,
    ) -> i32;
}

#[link(name = "shcore")]
extern "system" {
    fn GetDpiForMonitor(hmonitor: isize, dpi_type: i32, dpi_x: *mut u32, dpi_y: *mut u32) -> i32;
}

#[repr(C)]
struct RectI {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

fn read_hkcu_dword(subkey: &str, name: &str) -> Option<u32> {
    unsafe {
        let mut key: Key = 0;
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            wide(subkey).as_ptr(),
            0,
            KEY_READ,
            &mut key,
        ) != 0
        {
            return None;
        }
        let mut val: u32 = 0;
        let mut size: u32 = 4;
        let mut kind: u32 = 0;
        let ok = RegQueryValueExW(
            key,
            wide(name).as_ptr(),
            std::ptr::null_mut(),
            &mut kind,
            &mut val as *mut u32 as *mut u8,
            &mut size,
        ) == 0
            && kind == 4;
        RegCloseKey(key);
        if ok {
            Some(val)
        } else {
            None
        }
    }
}

pub fn read_system_prefs() -> SystemPrefs {
    let sub = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
    let dark = read_hkcu_dword(sub, "AppsUseLightTheme")
        .map(|v| v == 0)
        .unwrap_or(true);
    let transparency = read_hkcu_dword(sub, "EnableTransparency")
        .map(|v| v != 0)
        .unwrap_or(true);
    let animations = unsafe {
        let mut enabled: i32 = 1;
        if SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            &mut enabled as *mut i32 as *mut c_void,
            0,
        ) != 0
        {
            enabled != 0
        } else {
            true
        }
    };
    SystemPrefs {
        dark,
        transparency,
        animations,
    }
}

#[repr(C)]
struct OsVersionInfoW {
    os_version_info_size: u32,
    major_version: u32,
    minor_version: u32,
    build_number: u32,
    platform_id: u32,
    sz_csd_version: [u16; 128],
}

#[link(name = "ntdll")]
extern "system" {
    fn RtlGetVersion(info: *mut OsVersionInfoW) -> i32;
}

/// Returns the true Windows build number (e.g. 19045 on Win10 22H2, 22000+ on Win11).
pub fn windows_build() -> u32 {
    static BUILD: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *BUILD.get_or_init(|| unsafe {
        let mut info: OsVersionInfoW = std::mem::zeroed();
        info.os_version_info_size = std::mem::size_of::<OsVersionInfoW>() as u32;
        if RtlGetVersion(&mut info) == 0 {
            info.build_number
        } else {
            19041
        }
    })
}

pub fn is_windows_11() -> bool {
    windows_build() >= 22000
}

pub fn supports_exclude_from_capture() -> bool {
    windows_build() >= 19041
}

/// Applies native Windows 10/11 immersive dark mode, and on Windows 11 adds rounded corners,
/// Mica backdrop hint, and matching caption/border colors.
pub fn apply_dwm_main_window(hwnd: isize, dark: bool) {
    if hwnd == 0 {
        return;
    }
    unsafe {
        let dark_val: i32 = if dark { 1 } else { 0 };
        // Windows 10 20H1 (19041+) & Windows 11 use attr 20; Windows 10 1809–1909 use attr 19.
        let hr = DwmSetWindowAttribute(hwnd, 20, &dark_val as *const i32 as *const c_void, 4);
        if hr != 0 {
            DwmSetWindowAttribute(hwnd, 19, &dark_val as *const i32 as *const c_void, 4);
        }
        // Windows 11-only DWM chrome attributes (build 22000+).
        if is_windows_11() {
            // DWMWA_WINDOW_CORNER_PREFERENCE = 33, DWMWCP_ROUND = 2
            let round: u32 = 2;
            DwmSetWindowAttribute(hwnd, 33, &round as *const u32 as *const c_void, 4);
            // DWMWA_SYSTEMBACKDROP_TYPE = 38, DWMSBT_MAINWINDOW (Mica) = 2
            let mica: u32 = 2;
            DwmSetWindowAttribute(hwnd, 38, &mica as *const u32 as *const c_void, 4);
            // DWMWA_CAPTION_COLOR = 35 (COLORREF is 0x00BBGGRR)
            let caption_color: u32 = if dark {
                0x00_18_16_16 // #161618
            } else {
                0x00_F7_F2_F2 // #F2F2F7
            };
            DwmSetWindowAttribute(hwnd, 35, &caption_color as *const u32 as *const c_void, 4);
            // DWMWA_BORDER_COLOR = 34
            let border_color: u32 = if dark {
                0x00_2E_2C_2C // #2C2C2E
            } else {
                0x00_DF_DA_DA // #DADADF
            };
            DwmSetWindowAttribute(hwnd, 34, &border_color as *const u32 as *const c_void, 4);
        }
    }
}

/// Prevents Windows 11 DWM from adding a rounded clip or border around a per-pixel alpha overlay window,
/// and excludes the overlay from its own backdrop capture on Windows 10 2004+ / Windows 11.
/// Returns `true` if live desktop capture is safe (no self-feedback).
pub fn apply_dwm_overlay_window(hwnd: isize) -> bool {
    if hwnd == 0 {
        return false;
    }
    unsafe {
        if is_windows_11() {
            // DWMWCP_DONOTROUND = 1 (we render crisp SDF rounded corners ourselves with full shadow padding)
            let no_round: u32 = 1;
            DwmSetWindowAttribute(hwnd, 33, &no_round as *const u32 as *const c_void, 4);
            // DWMWA_COLOR_NONE = 0xFFFFFFFE
            let no_border: u32 = 0xFFFF_FFFE;
            DwmSetWindowAttribute(hwnd, 34, &no_border as *const u32 as *const c_void, 4);
        }
        // WDA_EXCLUDEFROMCAPTURE = 0x11 requires Windows 10 2004 (build 19041) or later.
        if supports_exclude_from_capture() {
            SetWindowDisplayAffinity(hwnd, 0x11) != 0
        } else {
            false
        }
    }
}

/// Returns DPI scale factor (1.0 ..= 2.5) for the monitor containing the given work rect.
pub fn monitor_scale(mx: i32, my: i32, mw: i32, mh: i32) -> f32 {
    unsafe {
        let rc = RectI {
            left: mx,
            top: my,
            right: mx + mw.max(1),
            bottom: my + mh.max(1),
        };
        let mon = MonitorFromRect(&rc, 2); // MONITOR_DEFAULTTONEAREST
        if mon != 0 {
            let mut dx = 0u32;
            let mut dy = 0u32;
            if GetDpiForMonitor(mon, 0, &mut dx, &mut dy) == 0 && dx > 0 {
                return (dx as f32 / 96.0).clamp(1.0, 2.5);
            }
        }
        let sys = GetDpiForSystem();
        if sys > 0 {
            (sys as f32 / 96.0).clamp(1.0, 2.5)
        } else {
            1.0
        }
    }
}
