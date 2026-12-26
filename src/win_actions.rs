//! Native Win32/COM actions for FluxPad v2.0:
//! - SendInput hotkey macros (DaVinci Resolve, Premiere Pro, VS Code, any app)
//! - Unicode text typing (`KEYEVENTF_UNICODE`)
//! - Mouse wheel zoom & horizontal scroll (`Ctrl+Wheel`, `HWHEEL`)
//! - Global Microphone mute toggle (CoreAudio capture endpoint)
//! - Audio output device switcher (cycles active render devices)
//! - Power/battery state, active foreground window & running app list
//! - Windows Light/Dark mode toggle, Lock PC, Open URL

use std::{
    ffi::c_void,
    mem::{size_of, zeroed},
    ptr::{null, null_mut},
};
use windows::{
    core::{GUID, HRESULT, Interface, PCWSTR},
    Win32::{
        Media::Audio::{
            eCapture, eCommunications, eConsole, eMultimedia, eRender,
            Endpoints::IAudioEndpointVolume, IMMDeviceEnumerator, MMDeviceEnumerator,
            DEVICE_STATE_ACTIVE,
        },
        System::Com::{
            CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED,
        },
    },
};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ForegroundInfo {
    pub exe: String,
    pub title: String,
    pub hwnd: isize,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct KeybdInput {
    w_vk: u16,
    w_scan: u16,
    dw_flags: u32,
    time: u32,
    extra: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct MouseInput {
    dx: i32,
    dy: i32,
    mouse_data: u32,
    dw_flags: u32,
    time: u32,
    extra: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
union InputUnion {
    mi: MouseInput,
    ki: KeybdInput,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Input {
    kind: u32,
    u: InputUnion,
}

#[repr(C)]
struct SystemPowerStatus {
    ac_line_status: u8,
    battery_flag: u8,
    battery_life_percent: u8,
    system_status_flag: u8,
    battery_life_time: u32,
    battery_full_life_time: u32,
}

#[link(name = "user32")]
extern "system" {
    fn SendInput(n: u32, inputs: *const Input, size: i32) -> u32;
    fn MapVirtualKeyW(code: u32, map_type: u32) -> u32;
    fn GetForegroundWindow() -> isize;
    fn GetWindowTextW(hwnd: isize, buf: *mut u16, max: i32) -> i32;
    fn GetWindowThreadProcessId(hwnd: isize, pid: *mut u32) -> u32;
    fn EnumWindows(cb: unsafe extern "system" fn(isize, isize) -> i32, lparam: isize) -> i32;
    fn IsWindowVisible(hwnd: isize) -> i32;
    fn GetWindowTextLengthW(hwnd: isize) -> i32;
    fn LockWorkStation() -> i32;
    fn SendMessageTimeoutW(
        hwnd: isize,
        msg: u32,
        w: usize,
        l: *const u16,
        flags: u32,
        timeout: u32,
        res: *mut usize,
    ) -> isize;
}

#[link(name = "kernel32")]
extern "system" {
    fn OpenProcess(access: u32, inherit: i32, pid: u32) -> isize;
    fn QueryFullProcessImageNameW(
        proc_h: isize,
        flags: u32,
        buf: *mut u16,
        size: *mut u32,
    ) -> i32;
    fn CloseHandle(h: isize) -> i32;
    fn GetSystemPowerStatus(status: *mut SystemPowerStatus) -> i32;
}

#[link(name = "shell32")]
extern "system" {
    fn ShellExecuteW(
        hwnd: isize,
        op: *const u16,
        file: *const u16,
        params: *const u16,
        dir: *const u16,
        show: i32,
    ) -> isize;
}

#[link(name = "advapi32")]
extern "system" {
    fn RegOpenKeyExW(
        root: isize,
        path: *const u16,
        options: u32,
        sam: u32,
        key: *mut isize,
    ) -> i32;
    fn RegQueryValueExW(
        key: isize,
        name: *const u16,
        reserved: *mut u32,
        kind: *mut u32,
        data: *mut u8,
        size: *mut u32,
    ) -> i32;
    fn RegSetValueExW(
        key: isize,
        name: *const u16,
        reserved: u32,
        kind: u32,
        data: *const u8,
        size: u32,
    ) -> i32;
    fn RegCloseKey(key: isize) -> i32;
}

const INPUT_MOUSE: u32 = 0;
const INPUT_KEYBOARD: u32 = 1;
const KEYEVENTF_EXTENDEDKEY: u32 = 0x0001;
const KEYEVENTF_KEYUP: u32 = 0x0002;
const KEYEVENTF_UNICODE: u32 = 0x0004;
const MOUSEEVENTF_WHEEL: u32 = 0x0800;
const MOUSEEVENTF_HWHEEL: u32 = 0x1000;
const HKEY_CURRENT_USER: isize = 0x8000_0001u32 as i32 as isize;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

fn is_extended_vk(vk: u16) -> bool {
    matches!(
        vk,
        0x21..=0x28 | 0x2D | 0x2E | 0x5B | 0x5C | 0x6F | 0xA3 | 0xA5
    )
}

fn key_input(vk: u16, up: bool) -> Input {
    let scan = unsafe { MapVirtualKeyW(vk as u32, 0) as u16 };
    let mut flags = if up { KEYEVENTF_KEYUP } else { 0 };
    if is_extended_vk(vk) {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    Input {
        kind: INPUT_KEYBOARD,
        u: InputUnion {
            ki: KeybdInput {
                w_vk: vk,
                w_scan: scan,
                dw_flags: flags,
                time: 0,
                extra: 0,
            },
        },
    }
}

fn parse_token_to_vk(tok: &str) -> Option<u16> {
    let up = tok.trim().to_ascii_uppercase();
    if up.len() == 1 {
        let ch = up.as_bytes()[0];
        if ch.is_ascii_alphanumeric() {
            return Some(ch as u16);
        }
        return match ch {
            b'=' | b'+' => Some(0xBB), // VK_OEM_PLUS
            b'-' | b'_' => Some(0xBD), // VK_OEM_MINUS
            b',' | b'<' => Some(0xBC),
            b'.' | b'>' => Some(0xBE),
            b'/' | b'?' => Some(0xBF),
            b'\\' | b'|' => Some(0xDC),
            b'[' | b'{' => Some(0xDB),
            b']' | b'}' => Some(0xDD),
            b';' | b':' => Some(0xBA),
            b'\'' | b'"' => Some(0xDE),
            b'`' | b'~' => Some(0xC0),
            _ => None,
        };
    }
    match up.as_str() {
        "CTRL" | "CONTROL" | "LCTRL" => Some(0x11),
        "RCTRL" => Some(0xA3),
        "ALT" | "MENU" | "LALT" => Some(0x12),
        "RALT" => Some(0xA5),
        "SHIFT" | "LSHIFT" => Some(0x10),
        "RSHIFT" => Some(0xA1),
        "WIN" | "SUPER" | "META" | "LWIN" => Some(0x5B),
        "RWIN" => Some(0x5C),
        "SPACE" | "SPACEBAR" => Some(0x20),
        "ENTER" | "RETURN" => Some(0x0D),
        "TAB" => Some(0x09),
        "ESC" | "ESCAPE" => Some(0x1B),
        "BACKSPACE" | "BS" => Some(0x08),
        "DEL" | "DELETE" => Some(0x2E),
        "INS" | "INSERT" => Some(0x2D),
        "HOME" => Some(0x24),
        "END" => Some(0x23),
        "PGUP" | "PAGEUP" => Some(0x21),
        "PGDN" | "PAGEDOWN" => Some(0x22),
        "LEFT" => Some(0x25),
        "UP" => Some(0x26),
        "RIGHT" => Some(0x27),
        "DOWN" => Some(0x28),
        "PLUS" | "EQUAL" | "EQUALS" => Some(0xBB),
        "MINUS" | "DASH" => Some(0xBD),
        "COMMA" => Some(0xBC),
        "PERIOD" | "DOT" => Some(0xBE),
        "SLASH" => Some(0xBF),
        "BACKSLASH" => Some(0xDC),
        "LBRACKET" => Some(0xDB),
        "RBRACKET" => Some(0xDD),
        "F1" => Some(0x70),
        "F2" => Some(0x71),
        "F3" => Some(0x72),
        "F4" => Some(0x73),
        "F5" => Some(0x74),
        "F6" => Some(0x75),
        "F7" => Some(0x76),
        "F8" => Some(0x77),
        "F9" => Some(0x78),
        "F10" => Some(0x79),
        "F11" => Some(0x7A),
        "F12" => Some(0x7B),
        "PLAYPAUSE" => Some(0xB3),
        "NEXT" => Some(0xB0),
        "PREV" => Some(0xB1),
        "MUTE" => Some(0xAD),
        "VOLUP" => Some(0xAF),
        "VOLDN" => Some(0xAE),
        _ => None,
    }
}

/// Sends a keyboard shortcut combo such as `"Ctrl+B"`, `"Shift+Delete"`, `"Win+Shift+S"`, `"Ctrl+="`, `"Left"`.
pub fn send_hotkey(combo: &str) -> Result<String, String> {
    let trimmed = combo.trim();
    if trimmed.is_empty() {
        return Err("Empty hotkey combo.".into());
    }
    // Support trailing "+" cleanly (e.g. "Ctrl++")
    let mut parts: Vec<String> = Vec::new();
    let mut cur = String::new();
    let chars: Vec<char> = trimmed.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '+' {
            if !cur.trim().is_empty() {
                parts.push(cur.trim().to_string());
                cur.clear();
            } else {
                parts.push("+".into());
            }
        } else {
            cur.push(chars[i]);
        }
        i += 1;
    }
    if !cur.trim().is_empty() {
        parts.push(cur.trim().to_string());
    }

    let mut vks = Vec::with_capacity(parts.len());
    for p in &parts {
        let vk = parse_token_to_vk(p).ok_or_else(|| format!("Unknown key \"{p}\""))?;
        vks.push(vk);
    }
    if vks.is_empty() {
        return Err("No valid keys in combo.".into());
    }

    let mut inputs = Vec::with_capacity(vks.len() * 2 + 2);
    // Briefly release Alt if user is still holding physical Alt so macros like Ctrl+B or Shift+6
    // are received cleanly by DaVinci Resolve / Premiere Pro / VS Code without Alt+Ctrl+B!
    let alt_was_down = crate::input::held(0x12);
    if alt_was_down && !vks.contains(&0x12) && !vks.contains(&0xA5) {
        inputs.push(key_input(0x12, true));
    }
    for &vk in &vks {
        inputs.push(key_input(vk, false));
    }
    for &vk in vks.iter().rev() {
        inputs.push(key_input(vk, true));
    }
    // Restore Alt if user is physically holding it? No — avoids phantom menu bar activation;
    // the gesture already completed on release.
    unsafe {
        SendInput(inputs.len() as u32, inputs.as_ptr(), size_of::<Input>() as i32);
    }
    Ok(format!("Sent {trimmed}"))
}

/// Sends arbitrary Unicode text straight into the focused application.
pub fn type_unicode_text(text: &str) -> Result<String, String> {
    if text.is_empty() {
        return Ok("Nothing to type".into());
    }
    let units: Vec<u16> = text.encode_utf16().collect();
    let mut inputs = Vec::with_capacity(units.len() * 2);
    for u in units {
        if u == b'\r' as u16 {
            continue;
        }
        if u == b'\n' as u16 {
            inputs.push(key_input(0x0D, false));
            inputs.push(key_input(0x0D, true));
            continue;
        }
        inputs.push(Input {
            kind: INPUT_KEYBOARD,
            u: InputUnion {
                ki: KeybdInput {
                    w_vk: 0,
                    w_scan: u,
                    dw_flags: KEYEVENTF_UNICODE,
                    time: 0,
                    extra: 0,
                },
            },
        });
        inputs.push(Input {
            kind: INPUT_KEYBOARD,
            u: InputUnion {
                ki: KeybdInput {
                    w_vk: 0,
                    w_scan: u,
                    dw_flags: KEYEVENTF_UNICODE | KEYEVENTF_KEYUP,
                    time: 0,
                    extra: 0,
                },
            },
        });
    }
    if !inputs.is_empty() {
        unsafe {
            SendInput(inputs.len() as u32, inputs.as_ptr(), size_of::<Input>() as i32);
        }
    }
    Ok(format!("Typed \"{}\"", text.chars().take(28).collect::<String>()))
}

/// Sends mouse wheel zoom (`Ctrl+Wheel`) or horizontal scroll (`HWHEEL`).
pub fn scroll_wheel(notches: i32, horizontal: bool, hold_ctrl: bool) -> Result<String, String> {
    let delta = notches.clamp(-10, 10) * 120;
    if delta == 0 {
        return Ok(String::new());
    }
    let mut inputs = Vec::with_capacity(3);
    if hold_ctrl {
        inputs.push(key_input(0x11, false));
    }
    inputs.push(Input {
        kind: INPUT_MOUSE,
        u: InputUnion {
            mi: MouseInput {
                dx: 0,
                dy: 0,
                mouse_data: delta as u32,
                dw_flags: if horizontal {
                    MOUSEEVENTF_HWHEEL
                } else {
                    MOUSEEVENTF_WHEEL
                },
                time: 0,
                extra: 0,
            },
        },
    });
    if hold_ctrl {
        inputs.push(key_input(0x11, true));
    }
    unsafe {
        SendInput(inputs.len() as u32, inputs.as_ptr(), size_of::<Input>() as i32);
    }
    Ok(if hold_ctrl {
        if notches > 0 { "Zoom in".into() } else { "Zoom out".into() }
    } else if horizontal {
        "Scrolled".into()
    } else {
        "Zoomed".into()
    })
}

pub fn toggle_mic_mute() -> Result<(bool, String), String> {
    unsafe {
        let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
        let uninit = hr.0 == 0 || hr.0 == 1;
        let res = (|| -> windows::core::Result<bool> {
            let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let dev = en
                .GetDefaultAudioEndpoint(eCapture, eCommunications)
                .or_else(|_| en.GetDefaultAudioEndpoint(eCapture, eMultimedia))?;
            let vol: IAudioEndpointVolume = dev.Activate(CLSCTX_ALL, None)?;
            let next = !vol.GetMute()?.as_bool();
            vol.SetMute(next, &GUID::zeroed())?;
            Ok(vol.GetMute()?.as_bool())
        })();
        if uninit {
            CoUninitialize();
        }
        match res {
            Ok(m) => Ok((m, if m { "Microphone muted".into() } else { "Microphone live".into() })),
            Err(e) => Err(format!("Mic unavailable: {e}")),
        }
    }
}

pub fn query_mic_muted() -> Option<bool> {
    unsafe {
        let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
        let uninit = hr.0 == 0 || hr.0 == 1;
        let res = (|| -> windows::core::Result<bool> {
            let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let dev = en
                .GetDefaultAudioEndpoint(eCapture, eCommunications)
                .or_else(|_| en.GetDefaultAudioEndpoint(eCapture, eMultimedia))?;
            let vol: IAudioEndpointVolume = dev.Activate(CLSCTX_ALL, None)?;
            Ok(vol.GetMute()?.as_bool())
        })()
        .ok();
        if uninit {
            CoUninitialize();
        }
        res
    }
}

// Undocumented-but-standard Windows PolicyConfig COM vtable (stable across Windows 7/8/10/11)
// used by EarTrumpet, SoundSwitch, and PowerToys to switch the default playback device.
const CLSID_POLICY_CONFIG: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);
const IID_IPOLICY_CONFIG: GUID = GUID::from_u128(0xf8679f50_850a_41cf_9c72_430f290290c8);

#[repr(C)]
struct PolicyConfigVtbl {
    query_interface: usize,
    add_ref: usize,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
    get_mix_format: usize,
    get_device_format: usize,
    reset_device_format: usize,
    set_device_format: usize,
    get_processing_period: usize,
    set_processing_period: usize,
    get_share_mode: usize,
    set_share_mode: usize,
    get_property_value: usize,
    set_property_value: usize,
    set_default_endpoint: unsafe extern "system" fn(*mut c_void, *const u16, i32) -> HRESULT,
}

#[repr(C)]
struct PolicyConfigObj {
    vtbl: *const PolicyConfigVtbl,
}

pub fn switch_audio_output() -> Result<String, String> {
    unsafe {
        let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
        let uninit = hr.0 == 0 || hr.0 == 1;
        let res = (|| -> Result<String, String> {
            let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                .map_err(|e| e.to_string())?;
            let current_id = en
                .GetDefaultAudioEndpoint(eRender, eMultimedia)
                .and_then(|d| d.GetId())
                .map(|p| p.to_string().unwrap_or_default())
                .unwrap_or_default();
            let col = en
                .EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)
                .map_err(|e| e.to_string())?;
            let count = col.GetCount().map_err(|e| e.to_string())?;
            if count < 2 {
                return Err("Only one active audio output device found.".into());
            }
            let mut ids = Vec::with_capacity(count as usize);
            for i in 0..count {
                if let Ok(dev) = col.Item(i) {
                    if let Ok(pw) = dev.GetId() {
                        if let Ok(s) = pw.to_string() {
                            ids.push(s);
                        }
                    }
                }
            }
            if ids.len() < 2 {
                return Err("No alternate output device available.".into());
            }
            let cur_idx = ids.iter().position(|id| *id == current_id).unwrap_or(0);
            let next_id = &ids[(cur_idx + 1) % ids.len()];
            let next_w = wide(next_id);

            let unknown: windows::core::IUnknown =
                CoCreateInstance(&CLSID_POLICY_CONFIG, None, CLSCTX_ALL)
                    .map_err(|e| format!("Audio switch unsupported: {e}"))?;
            let mut raw_pc: *mut c_void = null_mut();
            let qi = unknown.query(&IID_IPOLICY_CONFIG, &mut raw_pc);
            if qi.is_err() || raw_pc.is_null() {
                return Err("Windows audio switcher interface unavailable.".into());
            }
            let obj = raw_pc as *mut PolicyConfigObj;
            let set_fn = (*(*obj).vtbl).set_default_endpoint;
            let _ = set_fn(raw_pc, next_w.as_ptr(), eConsole.0);
            let _ = set_fn(raw_pc, next_w.as_ptr(), eMultimedia.0);
            let _ = set_fn(raw_pc, next_w.as_ptr(), eCommunications.0);
            let rel_fn = (*(*obj).vtbl).release;
            rel_fn(raw_pc);

            let _ = PCWSTR::null();
            Ok(format!("Switched audio output ({}/{})", ((cur_idx + 1) % ids.len()) + 1, ids.len()))
        })();
        if uninit {
            CoUninitialize();
        }
        res
    }
}

/// Returns `(on_battery, percent)`.
pub fn query_power_state() -> Option<(bool, u8)> {
    unsafe {
        let mut s: SystemPowerStatus = zeroed();
        if GetSystemPowerStatus(&mut s) != 0 {
            let on_battery = s.ac_line_status == 0;
            let pct = if s.battery_life_percent <= 100 {
                s.battery_life_percent
            } else {
                100
            };
            Some((on_battery, pct))
        } else {
            None
        }
    }
}

pub fn foreground_info_for_hwnd(hwnd: isize) -> ForegroundInfo {
    if hwnd == 0 {
        return ForegroundInfo::default();
    }
    unsafe {
        let mut tbuf = [0u16; 256];
        let tlen = GetWindowTextW(hwnd, tbuf.as_mut_ptr(), tbuf.len() as i32);
        let title = if tlen > 0 {
            String::from_utf16_lossy(&tbuf[..tlen as usize])
        } else {
            String::new()
        };

        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        let mut exe = String::new();
        if pid != 0 {
            // PROCESS_QUERY_LIMITED_INFORMATION = 0x1000
            let hp = OpenProcess(0x1000, 0, pid);
            if hp != 0 {
                let mut pbuf = [0u16; 520];
                let mut sz = pbuf.len() as u32;
                if QueryFullProcessImageNameW(hp, 0, pbuf.as_mut_ptr(), &mut sz) != 0 && sz > 0 {
                    let full = String::from_utf16_lossy(&pbuf[..sz as usize]);
                    exe = std::path::Path::new(&full)
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or(&full)
                        .to_string();
                }
                CloseHandle(hp);
            }
        }
        ForegroundInfo { exe, title, hwnd }
    }
}

pub fn active_foreground_info() -> ForegroundInfo {
    unsafe { foreground_info_for_hwnd(GetForegroundWindow()) }
}

/// Returns sorted unique `(exe_name, window_title)` pairs of currently visible apps.
pub fn list_running_apps() -> Vec<(String, String)> {
    struct Ctx {
        items: Vec<(String, String)>,
    }
    unsafe extern "system" fn cb(hwnd: isize, lparam: isize) -> i32 {
        if IsWindowVisible(hwnd) != 0 && GetWindowTextLengthW(hwnd) > 0 {
            let info = foreground_info_for_hwnd(hwnd);
            let low = info.exe.to_ascii_lowercase();
            if !info.exe.is_empty() && low != "fluxpad.exe" && low != "explorer.exe" {
                let ctx = &mut *(lparam as *mut Ctx);
                if !ctx.items.iter().any(|(e, _)| e.eq_ignore_ascii_case(&info.exe)) {
                    ctx.items.push((info.exe, info.title));
                }
            }
        }
        1
    }
    let mut ctx = Ctx { items: Vec::new() };
    unsafe {
        EnumWindows(cb, &mut ctx as *mut Ctx as isize);
    }
    ctx.items.sort_by(|a, b| a.0.to_ascii_lowercase().cmp(&b.0.to_ascii_lowercase()));
    ctx.items
}

pub fn lock_workstation() -> Result<String, String> {
    unsafe {
        if LockWorkStation() != 0 {
            Ok("Locked PC".into())
        } else {
            Err("Could not lock PC".into())
        }
    }
}

pub fn open_url(url: &str) -> Result<String, String> {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return Err("Enter a URL first.".into());
    }
    let target = if trimmed.contains("://") {
        trimmed.to_string()
    } else {
        format!("https://{trimmed}")
    };
    unsafe {
        let r = ShellExecuteW(
            0,
            wide("open").as_ptr(),
            wide(&target).as_ptr(),
            null(),
            null(),
            5,
        );
        if r > 32 {
            Ok(format!("Opened {target}"))
        } else {
            Err("Failed to open URL".into())
        }
    }
}

pub fn toggle_windows_dark_mode() -> Result<String, String> {
    let sub = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
    unsafe {
        let mut key: isize = 0;
        if RegOpenKeyExW(HKEY_CURRENT_USER, wide(sub).as_ptr(), 0, 0x2001f, &mut key) != 0 {
            return Err("Could not open Windows theme registry key.".into());
        }
        let mut cur: u32 = 0;
        let mut size: u32 = 4;
        let mut kind: u32 = 0;
        RegQueryValueExW(
            key,
            wide("AppsUseLightTheme").as_ptr(),
            null_mut(),
            &mut kind,
            &mut cur as *mut u32 as *mut u8,
            &mut size,
        );
        let next: u32 = if cur == 0 { 1 } else { 0 };
        RegSetValueExW(key, wide("AppsUseLightTheme").as_ptr(), 0, 4, &next as *const u32 as _, 4);
        RegSetValueExW(key, wide("SystemUsesLightTheme").as_ptr(), 0, 4, &next as *const u32 as _, 4);
        RegCloseKey(key);
        let mut res: usize = 0;
        SendMessageTimeoutW(
            0xFFFF, // HWND_BROADCAST
            0x001A, // WM_SETTINGCHANGE
            0,
            wide("ImmersiveColorSet").as_ptr(),
            2,
            1000,
            &mut res,
        );
        Ok(if next == 1 {
            "Switched to Light Mode".into()
        } else {
            "Switched to Dark Mode".into()
        })
    }
}
