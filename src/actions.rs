use crate::{
    core::{screenshots_dir, Action},
    signature, win_actions,
};
use std::{cell::RefCell, ffi::c_void, fs, ptr::null};
use windows::{
    core::GUID,
    Media::Control::GlobalSystemMediaTransportControlsSessionManager,
    Win32::{
        Media::Audio::{
            eMultimedia, eRender, Endpoints::IAudioEndpointVolume, IMMDeviceEnumerator,
            MMDeviceEnumerator,
        },
        System::Com::{
            CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED,
        },
    },
};

#[derive(Clone, Debug)]
pub struct ActionOutcome {
    pub message: String,
    pub ok: bool,
    pub volume: Option<f32>,
    pub muted: Option<bool>,
    pub mic_muted: Option<bool>,
    pub battery: Option<(bool, u8)>,
    pub brightness: Option<f32>,
    pub toast: bool,
}

impl ActionOutcome {
    pub fn ok(message: String, toast: bool) -> Self {
        Self {
            message,
            ok: true,
            volume: None,
            muted: None,
            mic_muted: None,
            battery: None,
            brightness: None,
            toast,
        }
    }
    pub fn err(message: String) -> Self {
        Self {
            message,
            ok: false,
            volume: None,
            muted: None,
            mic_muted: None,
            battery: None,
            brightness: None,
            toast: true,
        }
    }
}

struct ComGuard {
    should_uninit: bool,
}

impl ComGuard {
    fn ensure() -> Result<Self, String> {
        unsafe {
            let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
            if hr.0 == 0 || hr.0 == 1 {
                Ok(Self {
                    should_uninit: true,
                })
            } else if hr.0 == -2147417850 {
                Ok(Self {
                    should_uninit: false,
                })
            } else {
                Err(format!("COM init failed ({:#x})", hr.0))
            }
        }
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.should_uninit {
            unsafe {
                CoUninitialize();
            }
        }
    }
}

thread_local! {
    static COM_INIT: RefCell<Option<ComGuard>> = const { RefCell::new(None) };
    static AUDIO_EP: RefCell<Option<IAudioEndpointVolume>> = const { RefCell::new(None) };
    static SEEK_CACHE: RefCell<Option<(String, i64, std::time::Instant)>> = const { RefCell::new(None) };
}

fn ensure_com() -> Result<(), String> {
    COM_INIT.with(|slot| {
        if slot.borrow().is_none() {
            *slot.borrow_mut() = Some(ComGuard::ensure()?);
        }
        Ok(())
    })
}

fn with_audio_endpoint<T>(
    mut f: impl FnMut(&IAudioEndpointVolume) -> windows::core::Result<T>,
) -> Result<T, String> {
    ensure_com()?;
    AUDIO_EP.with(|slot| {
        if let Some(ep) = slot.borrow().as_ref() {
            if let Ok(v) = f(ep) {
                return Ok(v);
            }
        }
        let ep = unsafe {
            let en: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                    .map_err(|e| e.to_string())?;
            let dev = en
                .GetDefaultAudioEndpoint(eRender, eMultimedia)
                .map_err(|e| e.to_string())?;
            let vol: IAudioEndpointVolume = dev.Activate(CLSCTX_ALL, None).map_err(|e| e.to_string())?;
            vol
        };
        let res = f(&ep).map_err(|e| e.to_string());
        if res.is_ok() {
            *slot.borrow_mut() = Some(ep);
        } else {
            *slot.borrow_mut() = None;
        }
        res
    })
}

pub fn query_audio_state() -> Result<(f32, bool), String> {
    with_audio_endpoint(|vol| unsafe {
        let level = vol.GetMasterVolumeLevelScalar()?.clamp(0.0, 1.0);
        let muted = vol.GetMute()?.as_bool();
        Ok((level, muted))
    })
}

pub fn execute_fast(a: Action) -> ActionOutcome {
    match a {
        Action::Launch { program, args } => {
            if program.trim().is_empty() {
                return ActionOutcome::err("Choose an application path first.".into());
            }
            match std::process::Command::new(&program).args(args).spawn() {
                Ok(_) => {
                    let name = std::path::Path::new(&program)
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or(&program);
                    ActionOutcome::ok(format!("Opened {name}"), true)
                }
                Err(e) => ActionOutcome::err(format!("Launch failed: {e}")),
            }
        }
        Action::Volume(d) => audio_relative(d),
        Action::VolumeSet(v) => audio_set(v),
        Action::ToggleMute => audio_toggle_mute(),
        Action::Pause | Action::Play | Action::TogglePlayback | Action::Seek(_) => media(a),
        Action::Brightness(d) => execute_brightness(Some(d), None),
        Action::BrightnessSet(v) => execute_brightness(None, Some(v)),
        Action::Screenshot => capture_screenshot(),
        Action::Hotkey { combo, name } => match win_actions::send_hotkey(&combo) {
            Ok(_) => {
                let label = if name.trim().is_empty() {
                    format!("Sent {combo}")
                } else {
                    name
                };
                ActionOutcome::ok(label, true)
            }
            Err(e) => ActionOutcome::err(e),
        },
        Action::TypeText { text, .. } => match win_actions::type_unicode_text(&text) {
            Ok(msg) => ActionOutcome::ok(msg, true),
            Err(e) => ActionOutcome::err(e),
        },
        Action::OpenUrl { url, .. } => match win_actions::open_url(&url) {
            Ok(msg) => ActionOutcome::ok(msg, true),
            Err(e) => ActionOutcome::err(e),
        },
        Action::ToggleMicMute => match win_actions::toggle_mic_mute() {
            Ok((muted, msg)) => ActionOutcome {
                message: msg,
                ok: true,
                volume: None,
                muted: None,
                mic_muted: Some(muted),
                battery: None,
                brightness: None,
                toast: true,
            },
            Err(e) => ActionOutcome::err(e),
        },
        Action::MuteActiveApp => match win_actions::toggle_active_app_mute() {
            Ok(msg) => ActionOutcome::ok(msg, true),
            Err(e) => ActionOutcome::err(e),
        },
        Action::SwitchResolvePage(page) => {
            if let Some(hk) = page.hotkey() {
                if let Err(e) = win_actions::send_hotkey(hk) {
                    return ActionOutcome::err(e);
                }
            }
            ActionOutcome::ok(format!("Resolve · {}", page.label()), false)
        }
        Action::OpenResolveItem {
            name,
            folder,
            is_folder,
        } => {
            // In Resolve Project Manager, copy name + trigger search filter (`Ctrl+F`) and type it cleanly!
            crate::input::copy_to_clipboard(&name);
            let _ = win_actions::send_hotkey("Ctrl+F");
            std::thread::sleep(std::time::Duration::from_millis(85));
            let _ = win_actions::send_hotkey("Ctrl+A");
            let _ = win_actions::type_unicode_text(&name);
            let msg = if is_folder {
                format!("Folder: {name}")
            } else if folder.is_empty() {
                format!("Project: {name}")
            } else {
                format!("{folder} / {name}")
            };
            ActionOutcome::ok(msg, true)
        }
        Action::SwitchAudioOutput => match win_actions::switch_audio_output() {
            Ok(msg) => {
                // Invalidate cached endpoint so next volume swipe targets the new device.
                AUDIO_EP.with(|slot| *slot.borrow_mut() = None);
                ActionOutcome::ok(msg, true)
            }
            Err(e) => ActionOutcome::err(e),
        },
        Action::VirtualDesktop(d) => {
            let combo = if d < 0 { "Win+Ctrl+Left" } else { "Win+Ctrl+Right" };
            if let Err(e) = win_actions::send_hotkey(combo) {
                return ActionOutcome::err(e);
            }
            ActionOutcome::ok(
                if d < 0 {
                    "Previous desktop".into()
                } else {
                    "Next desktop".into()
                },
                true,
            )
        }
        Action::ZoomStep(n) => match win_actions::scroll_wheel(n, false, true) {
            Ok(msg) => ActionOutcome::ok(msg, false),
            Err(e) => ActionOutcome::err(e),
        },
        Action::ScrollH(n) => match win_actions::scroll_wheel(n, true, false) {
            Ok(msg) => ActionOutcome::ok(msg, false),
            Err(e) => ActionOutcome::err(e),
        },
        Action::PasteSignature { name, auto_paste } => {
            match signature::paste_signature(&name, auto_paste) {
                Ok(msg) => ActionOutcome::ok(msg, true),
                Err(e) => ActionOutcome::err(e),
            }
        }
        Action::LockPc => match win_actions::lock_workstation() {
            Ok(msg) => ActionOutcome::ok(msg, false),
            Err(e) => ActionOutcome::err(e),
        },
        Action::ShowDesktop => match win_actions::send_hotkey("Win+D") {
            Ok(_) => ActionOutcome::ok("Toggled desktop".into(), false),
            Err(e) => ActionOutcome::err(e),
        },
        Action::TaskView => match win_actions::send_hotkey("Win+Tab") {
            Ok(_) => ActionOutcome::ok("Task View".into(), false),
            Err(e) => ActionOutcome::err(e),
        },
        Action::SnipScreen => match win_actions::send_hotkey("Win+Shift+S") {
            Ok(_) => ActionOutcome::ok("Snip screen".into(), false),
            Err(e) => ActionOutcome::err(e),
        },
        Action::ClipboardHistory => match win_actions::send_hotkey("Win+V") {
            Ok(_) => ActionOutcome::ok("Clipboard history".into(), false),
            Err(e) => ActionOutcome::err(e),
        },
        Action::EmojiPicker => match win_actions::send_hotkey("Win+.") {
            Ok(_) => ActionOutcome::ok("Emoji picker".into(), false),
            Err(e) => ActionOutcome::err(e),
        },
        Action::ToggleDarkMode => match win_actions::toggle_windows_dark_mode() {
            Ok(msg) => ActionOutcome::ok(msg, true),
            Err(e) => ActionOutcome::err(e),
        },
        Action::SnapWindow(dir) => match win_actions::send_hotkey(dir.hotkey()) {
            Ok(_) => ActionOutcome::ok(dir.label().into(), false),
            Err(e) => ActionOutcome::err(e),
        },
        // Engine intercepts these higher-level mode actions directly.
        Action::RunWorkflow { .. }
        | Action::WriteWords
        | Action::OpenRoulette
        | Action::OpenResolvePageSwitcher
        | Action::OpenResolveHome
        | Action::OpenResolveRecentProjects
        | Action::None => ActionOutcome::ok(String::new(), false),
    }
}

pub fn execute_brightness(delta: Option<i32>, absolute: Option<i32>) -> ActionOutcome {
    let is_abs = absolute.is_some();
    let val = absolute.unwrap_or_else(|| delta.unwrap_or(0));
    let wmi = if is_abs {
        crate::brightness::set_value(val)
    } else {
        crate::brightness::change_value(val)
    };
    if let Ok(pct) = wmi {
        return ActionOutcome {
            message: format!("Brightness {pct}%"),
            ok: true,
            volume: None,
            muted: None,
            mic_muted: None,
            battery: None,
            brightness: Some((pct as f32 / 100.0).clamp(0.0, 1.0)),
            toast: false,
        };
    }
    unsafe {
        let mut request = BrightnessRequest {
            delta: val,
            absolute: is_abs,
            percent: None,
        };
        EnumDisplayMonitors(0, null(), monitor, &mut request as *mut _ as isize);
        if let Some(value) = request.percent {
            ActionOutcome {
                message: format!("Brightness {:.0}%", value),
                ok: true,
                volume: None,
                muted: None,
                mic_muted: None,
                battery: None,
                brightness: Some((value / 100.0).clamp(0.0, 1.0)),
                toast: false,
            }
        } else {
            ActionOutcome::err(format!(
                "Brightness unavailable ({})",
                wmi.err().unwrap_or_default()
            ))
        }
    }
}

fn audio_set(value: i32) -> ActionOutcome {
    let target = value.clamp(0, 100);
    match with_audio_endpoint(|vol| unsafe {
        vol.SetMasterVolumeLevelScalar(target as f32 / 100.0, &GUID::zeroed())?;
        if target > 0 && vol.GetMute()?.as_bool() {
            vol.SetMute(false, &GUID::zeroed())?;
        }
        let actual = vol.GetMasterVolumeLevelScalar()?.clamp(0.0, 1.0);
        let muted = vol.GetMute()?.as_bool();
        Ok((actual, muted))
    }) {
        Ok((actual, muted)) => ActionOutcome {
            message: format!(
                "Volume {:.0}%{}",
                actual * 100.0,
                if muted { " (muted)" } else { "" }
            ),
            ok: true,
            volume: Some(actual),
            muted: Some(muted),
            mic_muted: None,
            battery: None,
            brightness: None,
            toast: false,
        },
        Err(e) => ActionOutcome::err(e),
    }
}

fn audio_relative(delta: i32) -> ActionOutcome {
    match with_audio_endpoint(|vol| unsafe {
        let cur = vol.GetMasterVolumeLevelScalar()?;
        let next = (cur + delta as f32 / 100.0).clamp(0.0, 1.0);
        vol.SetMasterVolumeLevelScalar(next, &GUID::zeroed())?;
        if delta > 0 && vol.GetMute()?.as_bool() {
            vol.SetMute(false, &GUID::zeroed())?;
        }
        let actual = vol.GetMasterVolumeLevelScalar()?.clamp(0.0, 1.0);
        let muted = vol.GetMute()?.as_bool();
        Ok((actual, muted))
    }) {
        Ok((actual, muted)) => ActionOutcome {
            message: format!(
                "Volume {:.0}%{}",
                actual * 100.0,
                if muted { " (muted)" } else { "" }
            ),
            ok: true,
            volume: Some(actual),
            muted: Some(muted),
            mic_muted: None,
            battery: None,
            brightness: None,
            toast: false,
        },
        Err(e) => ActionOutcome::err(e),
    }
}

fn audio_toggle_mute() -> ActionOutcome {
    match with_audio_endpoint(|vol| unsafe {
        let next = !vol.GetMute()?.as_bool();
        vol.SetMute(next, &GUID::zeroed())?;
        let actual = vol.GetMute()?.as_bool();
        let level = vol.GetMasterVolumeLevelScalar()?.clamp(0.0, 1.0);
        Ok((level, actual))
    }) {
        Ok((level, muted)) => ActionOutcome {
            message: if muted { "Muted" } else { "Unmuted" }.into(),
            ok: true,
            volume: Some(level),
            muted: Some(muted),
            mic_muted: None,
            battery: None,
            brightness: None,
            toast: true,
        },
        Err(e) => ActionOutcome::err(e),
    }
}

fn media(a: Action) -> ActionOutcome {
    if let Err(e) = ensure_com() {
        return ActionOutcome::err(e);
    }
    let is_seek = matches!(a, Action::Seek(_));
    let label = a.label();
    let result = (|| -> windows::core::Result<bool> {
        let mgr = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()?.get()?;
        let session = mgr.GetCurrentSession()?;
        match a {
            Action::Pause => {
                SEEK_CACHE.with(|c| *c.borrow_mut() = None);
                session.TryPauseAsync()?.get()
            }
            Action::Play => {
                SEEK_CACHE.with(|c| *c.borrow_mut() = None);
                session.TryPlayAsync()?.get()
            }
            Action::TogglePlayback => {
                SEEK_CACHE.with(|c| *c.borrow_mut() = None);
                session.TryTogglePlayPauseAsync()?.get()
            }
            Action::Seek(d) => {
                let info = session.GetPlaybackInfo()?.Controls()?;
                if !info.IsPlaybackPositionEnabled()? {
                    return Ok(false);
                }
                let t = session.GetTimelineProperties()?;
                let min = t.MinSeekTime()?.Duration;
                let max = t.MaxSeekTime()?.Duration;
                if max <= min {
                    return Ok(false);
                }
                let source = session.SourceAppUserModelId()?.to_string();
                let now = std::time::Instant::now();
                let position = SEEK_CACHE.with(|cache| {
                    let c = cache.borrow();
                    match c.as_ref() {
                        Some((id, pos, at))
                            if *id == source && now.duration_since(*at).as_millis() < 950 =>
                        {
                            Ok(*pos)
                        }
                        _ => t.Position().map(|p| p.Duration),
                    }
                })?;
                let target = position
                    .saturating_add(d as i64 * 10_000_000)
                    .clamp(min, max);
                let ok = session.TryChangePlaybackPositionAsync(target)?.get()?;
                if ok {
                    SEEK_CACHE.with(|c| *c.borrow_mut() = Some((source, target, now)));
                }
                Ok(ok)
            }
            _ => Ok(false),
        }
    })();
    match result {
        Ok(true) => ActionOutcome::ok(label, !is_seek),
        Ok(false) => ActionOutcome::err("Media session does not support this action.".into()),
        Err(_) => ActionOutcome::err("No active media session.".into()),
    }
}

#[repr(C)]
struct Physical {
    handle: isize,
    description: [u16; 128],
}
type MonitorCallback = unsafe extern "system" fn(isize, isize, *mut c_void, isize) -> i32;
#[link(name = "user32")]
extern "system" {
    fn EnumDisplayMonitors(dc: isize, clip: *const c_void, cb: MonitorCallback, data: isize)
        -> i32;
    fn GetSystemMetrics(i: i32) -> i32;
    fn GetDC(hwnd: isize) -> isize;
    fn ReleaseDC(hwnd: isize, dc: isize) -> i32;
}
#[link(name = "dxva2")]
extern "system" {
    fn GetNumberOfPhysicalMonitorsFromHMONITOR(m: isize, n: *mut u32) -> i32;
    fn GetPhysicalMonitorsFromHMONITOR(m: isize, n: u32, p: *mut Physical) -> i32;
    fn DestroyPhysicalMonitors(n: u32, p: *mut Physical) -> i32;
    fn GetMonitorBrightness(m: isize, min: *mut u32, cur: *mut u32, max: *mut u32) -> i32;
    fn SetMonitorBrightness(m: isize, v: u32) -> i32;
}
struct BrightnessRequest {
    delta: i32,
    absolute: bool,
    percent: Option<f32>,
}
unsafe extern "system" fn monitor(m: isize, _: isize, _: *mut c_void, data: isize) -> i32 {
    let request = &mut *(data as *mut BrightnessRequest);
    let delta = request.delta;
    let mut n = 0;
    if GetNumberOfPhysicalMonitorsFromHMONITOR(m, &mut n) == 0 || n == 0 || n > 32 {
        return 1;
    }
    let mut p: Vec<Physical> = (0..n)
        .map(|_| Physical {
            handle: 0,
            description: [0; 128],
        })
        .collect();
    if GetPhysicalMonitorsFromHMONITOR(m, n, p.as_mut_ptr()) == 0 {
        return 1;
    }
    for d in &p {
        let (mut lo, mut cur, mut hi) = (0, 0, 0);
        if GetMonitorBrightness(d.handle, &mut lo, &mut cur, &mut hi) != 0 && hi > lo {
            let step = (hi - lo) as f32 * delta as f32 / 100.0;
            let target = (if request.absolute {
                lo as f32 + (hi - lo) as f32 * delta as f32 / 100.0
            } else {
                cur as f32 + step
            })
            .round()
            .clamp(lo as f32, hi as f32) as u32;
            if SetMonitorBrightness(d.handle, target) != 0 {
                let (mut low, mut actual, mut high) = (0, 0, 0);
                if GetMonitorBrightness(d.handle, &mut low, &mut actual, &mut high) != 0
                    && high > low
                    && (actual != cur || target == cur)
                {
                    request.percent =
                        Some((actual.saturating_sub(low)) as f32 / (high - low) as f32 * 100.0);
                    DestroyPhysicalMonitors(n, p.as_mut_ptr());
                    return 0;
                }
            }
        }
    }
    DestroyPhysicalMonitors(n, p.as_mut_ptr());
    1
}

#[repr(C)]
struct BitmapInfo {
    size: u32,
    width: i32,
    height: i32,
    planes: u16,
    bits: u16,
    compression: u32,
    image_size: u32,
    xppm: i32,
    yppm: i32,
    used: u32,
    important: u32,
    colors: [u32; 1],
}
#[repr(C)]
struct SystemTime {
    year: u16,
    month: u16,
    day_of_week: u16,
    day: u16,
    hour: u16,
    minute: u16,
    second: u16,
    milliseconds: u16,
}
#[link(name = "kernel32")]
extern "system" {
    fn GetLocalTime(st: *mut SystemTime);
}
#[link(name = "gdi32")]
extern "system" {
    fn CreateCompatibleDC(dc: isize) -> isize;
    fn CreateCompatibleBitmap(dc: isize, w: i32, h: i32) -> isize;
    fn SelectObject(dc: isize, obj: isize) -> isize;
    fn BitBlt(
        dst: isize,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        src: isize,
        sx: i32,
        sy: i32,
        rop: u32,
    ) -> i32;
    fn GetDIBits(
        dc: isize,
        bmp: isize,
        start: u32,
        lines: u32,
        buf: *mut c_void,
        info: *mut BitmapInfo,
        usage: u32,
    ) -> i32;
    fn DeleteObject(obj: isize) -> i32;
    fn DeleteDC(dc: isize) -> i32;
}

pub fn capture_screenshot() -> ActionOutcome {
    match screenshot_inner() {
        Ok(msg) => ActionOutcome::ok(msg, true),
        Err(e) => ActionOutcome::err(e),
    }
}

fn screenshot_inner() -> Result<String, String> {
    unsafe {
        let (x, y, w, h) = (
            GetSystemMetrics(76),
            GetSystemMetrics(77),
            GetSystemMetrics(78),
            GetSystemMetrics(79),
        );
        if w <= 0 || h <= 0 || w > 32768 || h > 32768 {
            return Err("Invalid display size".into());
        }
        let src = GetDC(0);
        let dst = CreateCompatibleDC(src);
        let bmp = CreateCompatibleBitmap(src, w, h);
        if src == 0 || dst == 0 || bmp == 0 {
            if bmp != 0 {
                DeleteObject(bmp);
            }
            if dst != 0 {
                DeleteDC(dst);
            }
            if src != 0 {
                ReleaseDC(0, src);
            }
            return Err("Could not create capture surface".into());
        }
        let old = SelectObject(dst, bmp);
        let copied = BitBlt(dst, 0, 0, w, h, src, x, y, 0x40CC0020);
        SelectObject(dst, old);
        let mut info = BitmapInfo {
            size: 40,
            width: w,
            height: -h,
            planes: 1,
            bits: 32,
            compression: 0,
            image_size: 0,
            xppm: 0,
            yppm: 0,
            used: 0,
            important: 0,
            colors: [0],
        };
        let mut pixels = vec![0u8; w as usize * h as usize * 4];
        let lines = if copied != 0 {
            GetDIBits(
                dst,
                bmp,
                0,
                h as u32,
                pixels.as_mut_ptr() as _,
                &mut info,
                0,
            )
        } else {
            0
        };
        DeleteObject(bmp);
        DeleteDC(dst);
        ReleaseDC(0, src);
        if lines == 0 {
            return Err("Screen capture failed".into());
        }
        let dir = screenshots_dir()?;
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let mut st = SystemTime {
            year: 0,
            month: 0,
            day_of_week: 0,
            day: 0,
            hour: 0,
            minute: 0,
            second: 0,
            milliseconds: 0,
        };
        GetLocalTime(&mut st);
        let filename = format!(
            "FluxPad-{:04}{:02}{:02}-{:02}{:02}{:02}-{:03}.png",
            st.year, st.month, st.day, st.hour, st.minute, st.second, st.milliseconds
        );
        let path = dir.join(&filename);
        let mut rgb = Vec::with_capacity(w as usize * h as usize * 3);
        for px in pixels.chunks_exact(4) {
            rgb.extend_from_slice(&[px[2], px[1], px[0]]);
        }
        let file = fs::File::create(&path).map_err(|e| e.to_string())?;
        let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), w as u32, h as u32);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::Fast);
        let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
        writer.write_image_data(&rgb).map_err(|e| e.to_string())?;
        writer.finish().map_err(|e| e.to_string())?;
        Ok(format!("Screenshot saved: {filename}"))
    }
}

pub fn local_hms() -> String {
    unsafe {
        let mut st = SystemTime {
            year: 0,
            month: 0,
            day_of_week: 0,
            day: 0,
            hour: 0,
            minute: 0,
            second: 0,
            milliseconds: 0,
        };
        GetLocalTime(&mut st);
        format!("{:02}:{:02}:{:02}", st.hour, st.minute, st.second)
    }
}

pub fn open_exe_dialog(owner: isize) -> Option<String> {
    #[repr(C)]
    struct OpenFileNameW {
        struct_size: u32,
        hwnd_owner: isize,
        instance: isize,
        filter: *const u16,
        custom_filter: *mut u16,
        max_cust_filter: u32,
        filter_index: u32,
        file: *mut u16,
        max_file: u32,
        file_title: *mut u16,
        max_file_title: u32,
        initial_dir: *const u16,
        title: *const u16,
        flags: u32,
        file_offset: u16,
        file_extension: u16,
        def_ext: *const u16,
        cust_data: isize,
        hook: usize,
        template_name: *const u16,
        pv_reserved: *mut c_void,
        dw_reserved: u32,
        flags_ex: u32,
    }
    #[link(name = "comdlg32")]
    extern "system" {
        fn GetOpenFileNameW(ofn: *mut OpenFileNameW) -> i32;
    }
    let filter: Vec<u16> = "Applications (*.exe)\0*.exe\0All Files (*.*)\0*.*\0\0"
        .encode_utf16()
        .collect();
    let title: Vec<u16> = "Select application\0".encode_utf16().collect();
    let mut buf = vec![0u16; 1024];
    let mut ofn = OpenFileNameW {
        struct_size: std::mem::size_of::<OpenFileNameW>() as u32,
        hwnd_owner: owner,
        instance: 0,
        filter: filter.as_ptr(),
        custom_filter: std::ptr::null_mut(),
        max_cust_filter: 0,
        filter_index: 1,
        file: buf.as_mut_ptr(),
        max_file: buf.len() as u32,
        file_title: std::ptr::null_mut(),
        max_file_title: 0,
        initial_dir: std::ptr::null(),
        title: title.as_ptr(),
        flags: 0x0008_0000 | 0x0000_1000 | 0x0000_0800,
        file_offset: 0,
        file_extension: 0,
        def_ext: std::ptr::null(),
        cust_data: 0,
        hook: 0,
        template_name: std::ptr::null(),
        pv_reserved: std::ptr::null_mut(),
        dw_reserved: 0,
        flags_ex: 0,
    };
    unsafe {
        if GetOpenFileNameW(&mut ofn) != 0 {
            let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            let s = String::from_utf16_lossy(&buf[..end]);
            if !s.is_empty() {
                return Some(s);
            }
        }
    }
    None
}

pub fn open_path_in_explorer(path: &std::path::Path) {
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
    let _ = fs::create_dir_all(path);
    let op: Vec<u16> = "open\0".encode_utf16().collect();
    let p: Vec<u16> = path
        .to_string_lossy()
        .encode_utf16()
        .chain(Some(0))
        .collect();
    unsafe {
        ShellExecuteW(0, op.as_ptr(), p.as_ptr(), null(), null(), 5);
    }
}

pub fn open_file_dialog(owner: isize, filter: &str, title: &str) -> Option<String> {
    #[repr(C)]
    struct OpenFileNameW {
        struct_size: u32,
        hwnd_owner: isize,
        instance: isize,
        filter: *const u16,
        custom_filter: *mut u16,
        max_cust_filter: u32,
        filter_index: u32,
        file: *mut u16,
        max_file: u32,
        file_title: *mut u16,
        max_file_title: u32,
        initial_dir: *const u16,
        title: *const u16,
        flags: u32,
        file_offset: u16,
        file_extension: u16,
        def_ext: *const u16,
        cust_data: isize,
        hook: usize,
        template_name: *const u16,
        pv_reserved: *mut c_void,
        dw_reserved: u32,
        flags_ex: u32,
    }
    #[link(name = "comdlg32")]
    extern "system" {
        fn GetOpenFileNameW(ofn: *mut OpenFileNameW) -> i32;
    }
    let f: Vec<u16> = filter.encode_utf16().collect();
    let t: Vec<u16> = title.encode_utf16().chain(Some(0)).collect();
    let mut buf = vec![0u16; 1024];
    let mut ofn = OpenFileNameW {
        struct_size: std::mem::size_of::<OpenFileNameW>() as u32,
        hwnd_owner: owner,
        instance: 0,
        filter: f.as_ptr(),
        custom_filter: std::ptr::null_mut(),
        max_cust_filter: 0,
        filter_index: 1,
        file: buf.as_mut_ptr(),
        max_file: buf.len() as u32,
        file_title: std::ptr::null_mut(),
        max_file_title: 0,
        initial_dir: std::ptr::null(),
        title: t.as_ptr(),
        flags: 0x0008_0000 | 0x0000_1000 | 0x0000_0800,
        file_offset: 0,
        file_extension: 0,
        def_ext: std::ptr::null(),
        cust_data: 0,
        hook: 0,
        template_name: std::ptr::null(),
        pv_reserved: std::ptr::null_mut(),
        dw_reserved: 0,
        flags_ex: 0,
    };
    unsafe {
        if GetOpenFileNameW(&mut ofn) != 0 {
            let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            let s = String::from_utf16_lossy(&buf[..end]);
            if !s.is_empty() {
                return Some(s);
            }
        }
    }
    None
}

pub fn save_file_dialog(owner: isize, filter: &str, default_name: &str, title: &str) -> Option<String> {
    #[repr(C)]
    struct OpenFileNameW {
        struct_size: u32,
        hwnd_owner: isize,
        instance: isize,
        filter: *const u16,
        custom_filter: *mut u16,
        max_cust_filter: u32,
        filter_index: u32,
        file: *mut u16,
        max_file: u32,
        file_title: *mut u16,
        max_file_title: u32,
        initial_dir: *const u16,
        title: *const u16,
        flags: u32,
        file_offset: u16,
        file_extension: u16,
        def_ext: *const u16,
        cust_data: isize,
        hook: usize,
        template_name: *const u16,
        pv_reserved: *mut c_void,
        dw_reserved: u32,
        flags_ex: u32,
    }
    #[link(name = "comdlg32")]
    extern "system" {
        fn GetSaveFileNameW(ofn: *mut OpenFileNameW) -> i32;
    }
    let f: Vec<u16> = filter.encode_utf16().collect();
    let t: Vec<u16> = title.encode_utf16().chain(Some(0)).collect();
    let mut buf = vec![0u16; 1024];
    for (i, u) in default_name.encode_utf16().take(buf.len() - 1).enumerate() {
        buf[i] = u;
    }
    let mut ofn = OpenFileNameW {
        struct_size: std::mem::size_of::<OpenFileNameW>() as u32,
        hwnd_owner: owner,
        instance: 0,
        filter: f.as_ptr(),
        custom_filter: std::ptr::null_mut(),
        max_cust_filter: 0,
        filter_index: 1,
        file: buf.as_mut_ptr(),
        max_file: buf.len() as u32,
        file_title: std::ptr::null_mut(),
        max_file_title: 0,
        initial_dir: std::ptr::null(),
        title: t.as_ptr(),
        flags: 0x0008_0000 | 0x0000_0002, // EXPLORER | OVERWRITEPROMPT
        file_offset: 0,
        file_extension: 0,
        def_ext: std::ptr::null(),
        cust_data: 0,
        hook: 0,
        template_name: std::ptr::null(),
        pv_reserved: std::ptr::null_mut(),
        dw_reserved: 0,
        flags_ex: 0,
    };
    unsafe {
        if GetSaveFileNameW(&mut ofn) != 0 {
            let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            let s = String::from_utf16_lossy(&buf[..end]);
            if !s.is_empty() {
                return Some(s);
            }
        }
    }
    None
}
