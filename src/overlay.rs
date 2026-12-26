//! Native Win32 UpdateLayeredWindow Apple Liquid Glass overlay.
//! - Zero clipped box outlines: generous shadow padding + dual-layer Gaussian SDF shadow + DWMWCP_DONOTROUND.
//! - Authentic Liquid Glass: optional live blurred backdrop (WDA_EXCLUDEFROMCAPTURE + 2-pass half-res blur),
//!   analytic SDF-normal directional specular rim, concentric inner radii, and Light/Dark Windows 11 adaptivity.
//! - Real damped spring physics for enter/exit, stretching Liquid Lens, viscous level fill, seek bump,
//!   gesture match bloom / fail shake, and toast checkmark pop.
//! - Sleeps at 0% CPU on a Condvar when hidden or fully settled.

use crate::{
    core::{Action, GlassStyle, Point, RouletteSlot},
    icons::{self, IconDraw, IconId},
    win_theme::{self, SystemPrefs},
};
use std::{
    ffi::c_void,
    mem::{size_of, zeroed},
    ptr::{null, null_mut},
    sync::{Arc, Condvar, Mutex, OnceLock},
    thread,
    time::{Duration, Instant},
};

#[derive(Clone, Debug)]
pub enum OverlayContent {
    Hidden,
    TopDock {
        selected: usize,
        shortcuts: [Action; 4],
        muted: Option<bool>,
    },
    Roulette {
        slots: Vec<RouletteSlot>,
        selected: Option<usize>,
        pointer_angle: Option<f32>,
        radius: f32,
        show_labels: bool,
        anchor: (i32, i32),
        title: String,
    },
    Level {
        brightness: bool,
        value: f32,
        muted: bool,
        custom_label: Option<String>,
    },
    Seek {
        direction: i32,
        total_seconds: i32,
        custom_text: Option<String>,
    },
    Gesture {
        points: Vec<Point>,
        matched: Option<String>,
        failed: bool,
    },
    Handwriting {
        strokes: Vec<Vec<Point>>,
        active: Vec<Point>,
        recognized: String,
        progress: f32,
    },
    ProfileBadge {
        name: String,
    },
    Toast {
        text: String,
        is_error: bool,
    },
}

#[derive(Clone, Copy, Debug)]
pub struct OverlayStyleConfig {
    pub accent_rgb: [u8; 3],
    pub style: GlassStyle,
}

impl Default for OverlayStyleConfig {
    fn default() -> Self {
        Self {
            accent_rgb: [56, 152, 255],
            style: GlassStyle::Regular,
        }
    }
}

#[derive(Clone, Debug)]
struct ToastRequest {
    text: String,
    is_error: bool,
    expires_at: Instant,
    seq: u64,
}

#[derive(Clone, Debug)]
struct OverlayRequest {
    content: OverlayContent,
    opacity: f32,
    enabled: bool,
    expires_at: Option<Instant>,
    seq: u64,
    style: OverlayStyleConfig,
}

struct Shared {
    req: OverlayRequest,
    toast: Option<ToastRequest>,
    instant_hide: bool,
}

static STATE: OnceLock<Arc<(Mutex<Shared>, Condvar)>> = OnceLock::new();

fn state() -> &'static Arc<(Mutex<Shared>, Condvar)> {
    STATE.get_or_init(|| {
        let pair = Arc::new((
            Mutex::new(Shared {
                req: OverlayRequest {
                    content: OverlayContent::Hidden,
                    opacity: 0.88,
                    enabled: true,
                    expires_at: None,
                    seq: 0,
                    style: OverlayStyleConfig::default(),
                },
                toast: None,
                instant_hide: false,
            }),
            Condvar::new(),
        ));
        let worker_pair = pair.clone();
        thread::Builder::new()
            .name("fluxpad-overlay".into())
            .spawn(move || run_overlay_thread(worker_pair))
            .ok();
        pair
    })
}

pub fn init() {
    let _ = state();
}

pub fn set_style(accent_rgb: [u8; 3], style: GlassStyle) {
    let pair = state();
    let mut guard = pair.0.lock().unwrap();
    guard.req.style = OverlayStyleConfig { accent_rgb, style };
    guard.req.seq = guard.req.seq.wrapping_add(1);
    pair.1.notify_all();
}

pub fn show(content: OverlayContent, opacity: f32, enabled: bool, duration: Option<Duration>) {
    let pair = state();
    let mut guard = pair.0.lock().unwrap();
    if let OverlayContent::Toast { text, is_error } = content {
        let exp = Instant::now() + duration.unwrap_or(Duration::from_millis(1500));
        let next_seq = guard.toast.as_ref().map(|t| t.seq).unwrap_or(0).wrapping_add(1);
        guard.toast = Some(ToastRequest {
            text,
            is_error,
            expires_at: exp,
            seq: next_seq,
        });
        pair.1.notify_all();
        return;
    }
    guard.req.content = content;
    guard.req.opacity = opacity.clamp(0.45, 1.0);
    guard.req.enabled = enabled;
    guard.req.expires_at = duration.map(|d| Instant::now() + d);
    guard.req.seq = guard.req.seq.wrapping_add(1);
    pair.1.notify_all();
}

pub fn show_toast(text: String, is_error: bool, opacity: f32, duration: Duration) {
    show(
        OverlayContent::Toast { text, is_error },
        opacity,
        true,
        Some(duration),
    );
}

pub fn hide() {
    let pair = state();
    let mut guard = pair.0.lock().unwrap();
    if !matches!(guard.req.content, OverlayContent::Hidden) {
        guard.req.content = OverlayContent::Hidden;
        guard.req.expires_at = None;
        guard.req.seq = guard.req.seq.wrapping_add(1);
        pair.1.notify_all();
    }
}

/// Immediately hides both the main overlay and any active toast with zero fade-out.
/// Used before Windows Shell popups (Clipboard History, Emoji Picker, Snip, Task View)
/// so layered-window hide events never race with or dismiss `TextInputHost.exe`.
pub fn hide_instant() {
    let pair = state();
    let mut guard = pair.0.lock().unwrap();
    guard.req.content = OverlayContent::Hidden;
    guard.req.expires_at = None;
    guard.req.seq = guard.req.seq.wrapping_add(1);
    guard.toast = None;
    guard.instant_hide = true;
    pair.1.notify_all();
}

// ---------- Spring Physics ----------
#[derive(Clone, Copy)]
struct Spring {
    pos: f32,
    vel: f32,
}

impl Spring {
    const fn new(pos: f32) -> Self {
        Self { pos, vel: 0.0 }
    }
    fn step(&mut self, target: f32, stiffness: f32, damping: f32, dt: f32) {
        let mut rem = dt.clamp(0.0, 0.05);
        while rem > 0.0 {
            let h = rem.min(0.008);
            let acc = (target - self.pos) * stiffness - self.vel * damping;
            self.vel += acc * h;
            self.pos += self.vel * h;
            rem -= h;
        }
    }
    fn settled(&self, target: f32) -> bool {
        (self.pos - target).abs() < 0.001 && self.vel.abs() < 0.005
    }
}

// ---------- Win32 FFI ----------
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
struct PointI {
    x: i32,
    y: i32,
}

#[repr(C)]
struct SizeI {
    cx: i32,
    cy: i32,
}

#[repr(C)]
struct RectI {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[repr(C)]
struct BlendFunction {
    blend_op: u8,
    blend_flags: u8,
    source_constant_alpha: u8,
    alpha_format: u8,
}

#[repr(C)]
struct BitmapInfoHeader {
    bi_size: u32,
    bi_width: i32,
    bi_height: i32,
    bi_planes: u16,
    bi_bit_count: u16,
    bi_compression: u32,
    bi_size_image: u32,
    bi_xpels: i32,
    bi_ypels: i32,
    bi_clr_used: u32,
    bi_clr_important: u32,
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
    fn UpdateLayeredWindow(
        hwnd: Handle,
        hdc_dst: Handle,
        ppt_dst: *const PointI,
        psize: *const SizeI,
        hdc_src: Handle,
        ppt_src: *const PointI,
        cr_key: u32,
        pblend: *const BlendFunction,
        flags: u32,
    ) -> i32;
    fn GetDC(hwnd: Handle) -> Handle;
    fn ReleaseDC(hwnd: Handle, dc: Handle) -> i32;
    fn PeekMessageW(msg: *mut Msg, hwnd: Handle, min: u32, max: u32, remove: u32) -> i32;
    fn TranslateMessage(msg: *const Msg) -> i32;
    fn DispatchMessageW(msg: *const Msg) -> isize;
    fn DrawTextW(hdc: Handle, text: *const u16, len: i32, rect: *mut RectI, fmt: u32) -> i32;
    fn SetWindowPos(
        hwnd: Handle,
        after: Handle,
        x: i32,
        y: i32,
        cx: i32,
        cy: i32,
        flags: u32,
    ) -> i32;
}

#[link(name = "gdi32")]
extern "system" {
    fn CreateCompatibleDC(dc: Handle) -> Handle;
    fn DeleteDC(dc: Handle) -> i32;
    fn CreateDIBSection(
        dc: Handle,
        bmi: *const BitmapInfoHeader,
        usage: u32,
        bits: *mut *mut u8,
        sec: Handle,
        off: u32,
    ) -> Handle;
    fn SelectObject(dc: Handle, obj: Handle) -> Handle;
    fn DeleteObject(obj: Handle) -> i32;
    fn BitBlt(
        dst: Handle,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        src: Handle,
        sx: i32,
        sy: i32,
        rop: u32,
    ) -> i32;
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
    fn SetTextColor(dc: Handle, color: u32) -> u32;
    fn SetBkMode(dc: Handle, mode: i32) -> i32;
    fn SetBkColor(dc: Handle, color: u32) -> u32;
}

#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(name: *const u16) -> Handle;
}

const WS_POPUP: u32 = 0x8000_0000;
const WS_EX_LAYERED: u32 = 0x0008_0000;
const WS_EX_TRANSPARENT: u32 = 0x0000_0020;
const WS_EX_TOPMOST: u32 = 0x0000_0008;
const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
const WS_EX_NOACTIVATE: u32 = 0x0800_0000;
const HWND_TOPMOST: Handle = -1;
const SWP_NOACTIVATE: u32 = 0x0010;
const SWP_NOMOVE: u32 = 0x0002;
const SWP_NOSIZE: u32 = 0x0001;
const ULW_ALPHA: u32 = 0x0000_0002;
const SW_HIDE: i32 = 0;
const SW_SHOWNOACTIVATE: i32 = 4;
const SRCCOPY: u32 = 0x00CC_0020;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

unsafe extern "system" fn overlay_wnd_proc(hwnd: Handle, msg: u32, w: usize, l: isize) -> isize {
    DefWindowProcW(hwnd, msg, w, l)
}

unsafe fn create_overlay_window() -> (Handle, bool) {
    let name = wide("FluxPadLiquidGlass");
    let inst = GetModuleHandleW(null());
    let cls = WndClassW {
        style: 0,
        proc: Some(overlay_wnd_proc),
        cls_extra: 0,
        wnd_extra: 0,
        instance: inst,
        icon: 0,
        cursor: 0,
        background: 0,
        menu: null(),
        name: name.as_ptr(),
    };
    RegisterClassW(&cls);
    let hwnd = CreateWindowExW(
        WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
        name.as_ptr(),
        name.as_ptr(),
        WS_POPUP,
        0,
        0,
        10,
        10,
        0,
        0,
        inst,
        null(),
    );
    let can_capture_backdrop = win_theme::apply_dwm_overlay_window(hwnd);
    (hwnd, can_capture_backdrop)
}

unsafe fn pump_messages() {
    let mut msg: Msg = zeroed();
    while PeekMessageW(&mut msg, 0, 0, 0, 1) != 0 {
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
}

// ---------- Cached GDI DIB Surface (zero per-frame DIB churn) ----------
struct CachedSurface {
    dc: Handle,
    dib: Handle,
    old: Handle,
    bits: *mut u8,
    w: usize,
    h: usize,
}

impl CachedSurface {
    fn new() -> Self {
        Self {
            dc: 0,
            dib: 0,
            old: 0,
            bits: null_mut(),
            w: 0,
            h: 0,
        }
    }

    unsafe fn ensure(&mut self, w: usize, h: usize) -> bool {
        if self.w == w && self.h == h && self.dib != 0 && !self.bits.is_null() {
            return true;
        }
        self.destroy();
        let screen = GetDC(0);
        let dc = CreateCompatibleDC(screen);
        let bih = BitmapInfoHeader {
            bi_size: size_of::<BitmapInfoHeader>() as u32,
            bi_width: w as i32,
            bi_height: -(h as i32),
            bi_planes: 1,
            bi_bit_count: 32,
            bi_compression: 0,
            bi_size_image: 0,
            bi_xpels: 0,
            bi_ypels: 0,
            bi_clr_used: 0,
            bi_clr_important: 0,
        };
        let mut bits: *mut u8 = null_mut();
        let dib = CreateDIBSection(dc, &bih, 0, &mut bits, 0, 0);
        ReleaseDC(0, screen);
        if dib == 0 || bits.is_null() || dc == 0 {
            if dib != 0 {
                DeleteObject(dib);
            }
            if dc != 0 {
                DeleteDC(dc);
            }
            return false;
        }
        self.old = SelectObject(dc, dib);
        self.dc = dc;
        self.dib = dib;
        self.bits = bits;
        self.w = w;
        self.h = h;
        true
    }

    unsafe fn destroy(&mut self) {
        if self.dc != 0 {
            if self.old != 0 {
                SelectObject(self.dc, self.old);
            }
            if self.dib != 0 {
                DeleteObject(self.dib);
            }
            DeleteDC(self.dc);
        }
        self.dc = 0;
        self.dib = 0;
        self.old = 0;
        self.bits = null_mut();
        self.w = 0;
        self.h = 0;
    }
}

impl Drop for CachedSurface {
    fn drop(&mut self) {
        unsafe { self.destroy() };
    }
}

// ---------- Blurred Desktop Backdrop Cache ----------
struct BackdropCache {
    x: i32,
    y: i32,
    w: usize,
    h: usize,
    /// Full-res RGB blurred backdrop bytes (w * h * 3)
    rgb: Vec<u8>,
    surface: CachedSurface,
}

impl BackdropCache {
    fn new() -> Self {
        Self {
            x: i32::MIN,
            y: i32::MIN,
            w: 0,
            h: 0,
            rgb: Vec::new(),
            surface: CachedSurface::new(),
        }
    }

    fn invalidate(&mut self) {
        self.w = 0;
        self.h = 0;
        self.rgb.clear();
    }

    unsafe fn capture_and_blur(&mut self, sx: i32, sy: i32, w: usize, h: usize) {
        if w == 0 || h == 0 {
            return;
        }
        if self.w == w && self.h == h && self.x == sx && self.y == sy && !self.rgb.is_empty() {
            return;
        }
        if !self.surface.ensure(w, h) {
            return;
        }
        let screen = GetDC(0);
        let ok = BitBlt(
            self.surface.dc,
            0,
            0,
            w as i32,
            h as i32,
            screen,
            sx,
            sy,
            SRCCOPY,
        );
        ReleaseDC(0, screen);
        if ok == 0 {
            return;
        }
        let raw = std::slice::from_raw_parts(self.surface.bits, w * h * 4);
        // Downsample 2x for ultra-fast optical frosted blur (~0.25ms).
        let dw = (w / 2).max(1);
        let dh = (h / 2).max(1);
        let mut buf = vec![0.0f32; dw * dh * 3];
        for y in 0..dh {
            let sy0 = (y * 2).min(h - 1);
            for x in 0..dw {
                let sx0 = (x * 2).min(w - 1);
                let si = (sy0 * w + sx0) * 4;
                let di = (y * dw + x) * 3;
                buf[di] = raw[si + 2] as f32;
                buf[di + 1] = raw[si + 1] as f32;
                buf[di + 2] = raw[si] as f32;
            }
        }
        // Two separable box-blur passes (approximates a lush Gaussian blur).
        let mut tmp = vec![0.0f32; dw * dh * 3];
        let radius = 7isize;
        for _ in 0..2 {
            // Horizontal
            for y in 0..dh {
                for x in 0..dw {
                    let (mut sr, mut sg, mut sb, mut cnt) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
                    let x0 = (x as isize - radius).max(0) as usize;
                    let x1 = (x as isize + radius).min(dw as isize - 1) as usize;
                    for ix in x0..=x1 {
                        let idx = (y * dw + ix) * 3;
                        sr += buf[idx];
                        sg += buf[idx + 1];
                        sb += buf[idx + 2];
                        cnt += 1.0;
                    }
                    let di = (y * dw + x) * 3;
                    tmp[di] = sr / cnt;
                    tmp[di + 1] = sg / cnt;
                    tmp[di + 2] = sb / cnt;
                }
            }
            // Vertical
            for y in 0..dh {
                let y0 = (y as isize - radius).max(0) as usize;
                let y1 = (y as isize + radius).min(dh as isize - 1) as usize;
                for x in 0..dw {
                    let (mut sr, mut sg, mut sb, mut cnt) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
                    for iy in y0..=y1 {
                        let idx = (iy * dw + x) * 3;
                        sr += tmp[idx];
                        sg += tmp[idx + 1];
                        sb += tmp[idx + 2];
                        cnt += 1.0;
                    }
                    let di = (y * dw + x) * 3;
                    buf[di] = sr / cnt;
                    buf[di + 1] = sg / cnt;
                    buf[di + 2] = sb / cnt;
                }
            }
        }
        // Upsample with mild 1.25x vibrancy saturation boost.
        self.rgb.resize(w * h * 3, 0);
        for y in 0..h {
            let fy = ((y as f32 + 0.5) * dh as f32 / h as f32 - 0.5).clamp(0.0, (dh - 1) as f32);
            let y0 = fy.floor() as usize;
            let y1 = (y0 + 1).min(dh - 1);
            let wy = fy - y0 as f32;
            for x in 0..w {
                let fx =
                    ((x as f32 + 0.5) * dw as f32 / w as f32 - 0.5).clamp(0.0, (dw - 1) as f32);
                let x0 = fx.floor() as usize;
                let x1 = (x0 + 1).min(dw - 1);
                let wx = fx - x0 as f32;

                let sample = |ix: usize, iy: usize, ch: usize| buf[(iy * dw + ix) * 3 + ch];
                let bilerp = |ch: usize| {
                    let top = sample(x0, y0, ch) * (1.0 - wx) + sample(x1, y0, ch) * wx;
                    let bot = sample(x0, y1, ch) * (1.0 - wx) + sample(x1, y1, ch) * wx;
                    top * (1.0 - wy) + bot * wy
                };
                let mut r = bilerp(0);
                let mut g = bilerp(1);
                let mut b = bilerp(2);
                let lum = 0.2126 * r + 0.7152 * g + 0.0722 * b;
                let sat = 1.25;
                r = (lum + (r - lum) * sat).clamp(0.0, 255.0);
                g = (lum + (g - lum) * sat).clamp(0.0, 255.0);
                b = (lum + (b - lum) * sat).clamp(0.0, 255.0);
                let oi = (y * w + x) * 3;
                self.rgb[oi] = r.round() as u8;
                self.rgb[oi + 1] = g.round() as u8;
                self.rgb[oi + 2] = b.round() as u8;
            }
        }
        self.x = sx;
        self.y = sy;
        self.w = w;
        self.h = h;
    }
}

// ---------- Liquid Glass Palette ----------
#[derive(Clone, Copy)]
struct Color {
    r: f32,
    g: f32,
    b: f32,
    a: f32,
}

impl Color {
    const fn rgba(r: u8, g: u8, b: u8, a: f32) -> Self {
        Self {
            r: r as f32 / 255.0,
            g: g as f32 / 255.0,
            b: b as f32 / 255.0,
            a,
        }
    }
    fn with_alpha(self, a: f32) -> Self {
        Self {
            a: (self.a * a).clamp(0.0, 1.0),
            ..self
        }
    }
}

#[derive(Clone, Copy)]
struct GlassTheme {
    dark: bool,
    glass_top: (f32, f32, f32),
    glass_bot: (f32, f32, f32),
    min_alpha: f32,
    label_primary: Color,
    label_secondary: Color,
    accent: Color,
    accent_light: Color,
    bright_top: Color,
    bright_bot: Color,
    seek: Color,
    success: Color,
    danger: Color,
    lens_fill: Color,
    lens_rim: Color,
    track_well: Color,
}

impl GlassTheme {
    fn from_style(dark: bool, style_cfg: OverlayStyleConfig, has_blur: bool) -> Self {
        let [ar, ag, ab] = style_cfg.accent_rgb;
        let accent = Color::rgba(ar, ag, ab, 1.0);
        let accent_light = if dark {
            Color::rgba(
                ar.saturating_add(48),
                ag.saturating_add(44),
                ab.saturating_add(40),
                1.0,
            )
        } else {
            accent
        };
        let (mut gt, mut gb, mut min_a) = if dark {
            (
                (32.0 / 255.0, 32.0 / 255.0, 36.0 / 255.0),
                (20.0 / 255.0, 20.0 / 255.0, 24.0 / 255.0),
                0.78f32,
            )
        } else {
            (
                (252.0 / 255.0, 252.0 / 255.0, 255.0 / 255.0),
                (238.0 / 255.0, 238.0 / 255.0, 244.0 / 255.0),
                0.80f32,
            )
        };
        match style_cfg.style {
            GlassStyle::Regular => {}
            GlassStyle::Clear => {
                if has_blur {
                    min_a = if dark { 0.64 } else { 0.68 };
                }
            }
            GlassStyle::Frosted => {
                min_a = if dark { 0.90 } else { 0.92 };
            }
            GlassStyle::Tinted => {
                let mix = if dark { 0.14 } else { 0.10 };
                let arf = ar as f32 / 255.0;
                let agf = ag as f32 / 255.0;
                let abf = ab as f32 / 255.0;
                gt = (
                    gt.0 * (1.0 - mix) + arf * mix,
                    gt.1 * (1.0 - mix) + agf * mix,
                    gt.2 * (1.0 - mix) + abf * mix,
                );
                gb = (
                    gb.0 * (1.0 - mix) + arf * mix,
                    gb.1 * (1.0 - mix) + agf * mix,
                    gb.2 * (1.0 - mix) + abf * mix,
                );
            }
        }
        if dark {
            Self {
                dark: true,
                glass_top: gt,
                glass_bot: gb,
                min_alpha: min_a,
                label_primary: Color::rgba(245, 245, 247, 1.0),
                label_secondary: Color::rgba(202, 204, 212, 0.94),
                accent,
                accent_light,
                bright_top: Color::rgba(255, 214, 10, 1.0),
                bright_bot: Color::rgba(245, 166, 35, 1.0),
                seek: accent_light,
                success: Color::rgba(48, 209, 88, 1.0),
                danger: Color::rgba(255, 105, 97, 1.0),
                lens_fill: Color::rgba(255, 255, 255, 0.14),
                lens_rim: Color::rgba(255, 255, 255, 0.28),
                track_well: Color::rgba(255, 255, 255, 0.14),
            }
        } else {
            Self {
                dark: false,
                glass_top: gt,
                glass_bot: gb,
                min_alpha: min_a,
                label_primary: Color::rgba(29, 29, 31, 1.0),
                label_secondary: Color::rgba(74, 74, 82, 0.95),
                accent,
                accent_light,
                bright_top: Color::rgba(255, 198, 35, 1.0),
                bright_bot: Color::rgba(245, 158, 11, 1.0),
                seek: accent,
                success: Color::rgba(27, 122, 55, 1.0),
                danger: Color::rgba(196, 36, 28, 1.0),
                lens_fill: Color::rgba(255, 255, 255, 0.72),
                lens_rim: Color::rgba(0, 0, 0, 0.09),
                track_well: Color::rgba(0, 0, 0, 0.09),
            }
        }
    }
}

// ---------- SDF Anti-Aliased Canvas ----------
struct Canvas {
    w: usize,
    h: usize,
    px: Vec<u8>,
}

impl Canvas {
    fn new(w: usize, h: usize) -> Self {
        Self {
            w,
            h,
            px: vec![0u8; w * h * 4],
        }
    }

    #[inline]
    fn blend_px(&mut self, x: usize, y: usize, sr: f32, sg: f32, sb: f32, sa: f32) {
        if sa <= 0.001 || x >= self.w || y >= self.h {
            return;
        }
        let i = (y * self.w + x) * 4;
        let da = self.px[i + 3] as f32 / 255.0;
        let out_a = sa + da * (1.0 - sa);
        if out_a <= 1e-5 {
            return;
        }
        let dr = self.px[i] as f32 / 255.0;
        let dg = self.px[i + 1] as f32 / 255.0;
        let db = self.px[i + 2] as f32 / 255.0;
        let r = (sr * sa + dr * da * (1.0 - sa)) / out_a;
        let g = (sg * sa + dg * da * (1.0 - sa)) / out_a;
        let b = (sb * sa + db * da * (1.0 - sa)) / out_a;
        self.px[i] = (r.clamp(0.0, 1.0) * 255.0).round() as u8;
        self.px[i + 1] = (g.clamp(0.0, 1.0) * 255.0).round() as u8;
        self.px[i + 2] = (b.clamp(0.0, 1.0) * 255.0).round() as u8;
        self.px[i + 3] = (out_a.clamp(0.0, 1.0) * 255.0).round() as u8;
    }

    #[inline]
    fn rr_sdf(px: f32, py: f32, x0: f32, y0: f32, x1: f32, y1: f32, r: f32) -> f32 {
        let cx = (x0 + x1) * 0.5;
        let cy = (y0 + y1) * 0.5;
        let hw = ((x1 - x0) * 0.5).max(0.0);
        let hh = ((y1 - y0) * 0.5).max(0.0);
        let r = r.min(hw).min(hh);
        let qx = (px - cx).abs() - hw + r;
        let qy = (py - cy).abs() - hh + r;
        qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r
    }

    #[inline]
    fn smooth_cov(sd: f32) -> f32 {
        // Silky ~1.4px anti-aliased edge ramp using smoothstep (eliminates visible pixel stair-steps).
        let t = ((0.7 - sd) / 1.4).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    }

    /// 4x rotated-grid supersampled rounded-rect coverage on edge pixels.
    #[inline]
    fn rr_cov(px: f32, py: f32, x0: f32, y0: f32, x1: f32, y1: f32, r: f32) -> (f32, f32) {
        let sd = Self::rr_sdf(px, py, x0, y0, x1, y1, r);
        if sd < -1.5 {
            return (sd, 1.0);
        }
        if sd > 1.5 {
            return (sd, 0.0);
        }
        const RGSS: [(f32, f32); 4] = [
            (-0.375, -0.125),
            (0.125, -0.375),
            (0.375, 0.125),
            (-0.125, 0.375),
        ];
        let mut sum = 0.0f32;
        for (ox, oy) in RGSS {
            let d = Self::rr_sdf(px + ox, py + oy, x0, y0, x1, y1, r);
            sum += Self::smooth_cov(d);
        }
        (sd, sum * 0.25)
    }

    /// Analytic outward normal of the rounded rectangle SDF at `(px, py)`.
    #[inline]
    fn rr_normal(px: f32, py: f32, x0: f32, y0: f32, x1: f32, y1: f32, r: f32) -> (f32, f32) {
        let eps = 0.75;
        let dx = Self::rr_sdf(px + eps, py, x0, y0, x1, y1, r)
            - Self::rr_sdf(px - eps, py, x0, y0, x1, y1, r);
        let dy = Self::rr_sdf(px, py + eps, x0, y0, x1, y1, r)
            - Self::rr_sdf(px, py - eps, x0, y0, x1, y1, r);
        let len = dx.hypot(dy).max(1e-5);
        (dx / len, dy / len)
    }

    /// Renders a genuine Apple Liquid Glass panel with:
    /// 1. Dual-layer Gaussian soft shadow (never clips the bitmap edge)
    /// 2. Optional blurred live desktop backdrop strictly masked inside the rounded SDF
    /// 3. Smooth translucent tinted gradient body + subtle radial top sheen
    /// 4. Analytic SDF-normal directional specular rim (top-left light + bottom-right bounce)
    fn liquid_glass(
        &mut self,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        r: f32,
        user_opacity: f32,
        theme: GlassTheme,
        backdrop: Option<&BackdropCache>,
        scale: f32,
    ) {
        let span_y = (y1 - y0).max(1.0);
        let cx = (x0 + x1) * 0.5;
        let body_w = (x1 - x0).max(1.0);
        // Map user opacity slider [0.45..1.0] safely into [min_alpha..0.97] for guaranteed AA legibility.
        let t_op = ((user_opacity - 0.45) / 0.55).clamp(0.0, 1.0);
        let fill_alpha = if backdrop.is_some() {
            theme.min_alpha + (0.94 - theme.min_alpha) * t_op
        } else {
            (theme.min_alpha + 0.08 + (0.98 - (theme.min_alpha + 0.08)) * t_op).min(0.98)
        };

        let amb_spread = 20.0 * scale;
        let amb_off_y = 6.0 * scale;
        let amb_alpha = if theme.dark { 0.40 } else { 0.14 };

        let cnt_spread = 6.0 * scale;
        let cnt_off_y = 2.0 * scale;
        let cnt_alpha = if theme.dark { 0.28 } else { 0.09 };

        // Light direction normalized: top-left overhead key light
        let lx = -0.35f32;
        let ly = -0.936f32;

        for y in 0..self.h {
            let py = y as f32 + 0.5;
            let ty = ((py - y0) / span_y).clamp(0.0, 1.0);
            let gr = theme.glass_top.0 + (theme.glass_bot.0 - theme.glass_top.0) * ty;
            let gg = theme.glass_top.1 + (theme.glass_bot.1 - theme.glass_top.1) * ty;
            let gb = theme.glass_top.2 + (theme.glass_bot.2 - theme.glass_top.2) * ty;

            for x in 0..self.w {
                let px = x as f32 + 0.5;

                // 1) Wide ambient Gaussian shadow (strictly reaches < 0.002 before window edge)
                let sd_amb = Self::rr_sdf(px, py - amb_off_y, x0, y0, x1, y1, r);
                if sd_amb > 0.0 && sd_amb < amb_spread {
                    let u = sd_amb / amb_spread;
                    // Smooth falloff to strictly 0 at u=1
                    let g = ((-3.4 * u * u).exp() * (1.0 - u * u)).max(0.0);
                    let a = g * amb_alpha;
                    if a > 0.002 {
                        self.blend_px(x, y, 0.0, 0.0, 0.0, a);
                    }
                }

                // 2) Tight contact shadow
                let sd_cnt = Self::rr_sdf(px, py - cnt_off_y, x0, y0, x1, y1, r);
                if sd_cnt > 0.0 && sd_cnt < cnt_spread {
                    let u = sd_cnt / cnt_spread;
                    let g = ((-3.2 * u * u).exp() * (1.0 - u)).max(0.0);
                    let a = g * cnt_alpha;
                    if a > 0.002 {
                        self.blend_px(x, y, 0.0, 0.0, 0.0, a);
                    }
                }

                // 3) 4x rotated-grid supersampled glass body mask (zero visible pixels on rounded corners)
                let (sd, mask) = Self::rr_cov(px, py, x0, y0, x1, y1, r);
                if mask <= 0.002 {
                    // Subtle dark outer hairline on Light Mode so glass reads cleanly on white wallpapers
                    if !theme.dark && sd >= 0.0 && sd < 1.2 * scale {
                        let ha = (1.0 - sd / (1.2 * scale)) * 0.07;
                        self.blend_px(x, y, 0.0, 0.0, 0.0, ha);
                    }
                    continue;
                }

                // Live blurred desktop backdrop refracted behind glass
                if let Some(bd) = backdrop {
                    if x < bd.w && y < bd.h {
                        let bi = (y * bd.w + x) * 3;
                        let br = bd.rgb[bi] as f32 / 255.0;
                        let bg = bd.rgb[bi + 1] as f32 / 255.0;
                        let bb = bd.rgb[bi + 2] as f32 / 255.0;
                        self.blend_px(x, y, br, bg, bb, mask);
                    }
                }

                // Tinted glass fill
                self.blend_px(x, y, gr, gg, gb, mask * fill_alpha);

                // Subtle radial inner top sheen (curved light pooled inside glass)
                let dist_sheen = ((px - cx) / (body_w * 0.85)).hypot((py - y0) / (span_y * 0.95));
                if dist_sheen < 1.0 {
                    let s = (1.0 - dist_sheen).powf(2.0);
                    let sa = s * if theme.dark { 0.075 } else { 0.16 };
                    self.blend_px(x, y, 1.0, 1.0, 1.0, sa * mask);
                }

                // 4) Smooth analytic SDF-normal directional specular rim (curved, never straight bars!)
                let rim_width = 1.35 * scale;
                let rim_dist = (sd + 0.65 * scale).abs();
                if rim_dist < rim_width {
                    let rt = (1.0 - rim_dist / rim_width).clamp(0.0, 1.0);
                    let band = rt * rt * (3.0 - 2.0 * rt);
                    let (nx, ny) = Self::rr_normal(px, py, x0, y0, x1, y1, r);
                    let ndotl = (nx * lx + ny * ly).max(0.0);
                    let bounce = (nx * -lx + ny * -ly).max(0.0);
                    if theme.dark {
                        let top_a = (0.07 + ndotl * 0.28) * band * mask;
                        self.blend_px(x, y, 1.0, 0.985, 0.96, top_a);
                        if bounce > 0.01 {
                            let bot_a = bounce * 0.14 * band * mask;
                            self.blend_px(x, y, 0.72, 0.88, 1.0, bot_a);
                        }
                    } else {
                        let top_a = (0.28 + ndotl * 0.56) * band * mask;
                        self.blend_px(x, y, 1.0, 1.0, 1.0, top_a);
                        if bounce > 0.01 {
                            let bot_a = bounce * 0.22 * band * mask;
                            self.blend_px(x, y, 1.0, 1.0, 1.0, bot_a);
                        }
                    }
                }
            }
        }
    }

    fn fill_rr(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, r: f32, c: Color) {
        let ix0 = (x0.floor() as isize - 2).max(0) as usize;
        let iy0 = (y0.floor() as isize - 2).max(0) as usize;
        let ix1 = (x1.ceil() as usize + 2).min(self.w);
        let iy1 = (y1.ceil() as usize + 2).min(self.h);
        for y in iy0..iy1 {
            let py = y as f32 + 0.5;
            for x in ix0..ix1 {
                let (_, cov) = Self::rr_cov(x as f32 + 0.5, py, x0, y0, x1, y1, r);
                let a = cov * c.a;
                if a > 0.002 {
                    self.blend_px(x, y, c.r, c.g, c.b, a);
                }
            }
        }
    }

    fn fill_rr_grad_v(
        &mut self,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        r: f32,
        top: Color,
        bot: Color,
    ) {
        let ix0 = (x0.floor() as isize - 2).max(0) as usize;
        let iy0 = (y0.floor() as isize - 2).max(0) as usize;
        let ix1 = (x1.ceil() as usize + 2).min(self.w);
        let iy1 = (y1.ceil() as usize + 2).min(self.h);
        let span = (y1 - y0).max(1.0);
        for y in iy0..iy1 {
            let py = y as f32 + 0.5;
            let t = ((py - y0) / span).clamp(0.0, 1.0);
            let cr = top.r + (bot.r - top.r) * t;
            let cg = top.g + (bot.g - top.g) * t;
            let cb = top.b + (bot.b - top.b) * t;
            let ca = top.a + (bot.a - top.a) * t;
            for x in ix0..ix1 {
                let (_, cov) = Self::rr_cov(x as f32 + 0.5, py, x0, y0, x1, y1, r);
                let a = cov * ca;
                if a > 0.002 {
                    self.blend_px(x, y, cr, cg, cb, a);
                }
            }
        }
    }

    fn stroke_rr(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, r: f32, width: f32, c: Color) {
        let pad = width.ceil() as isize + 2;
        let ix0 = (x0.floor() as isize - pad).max(0) as usize;
        let iy0 = (y0.floor() as isize - pad).max(0) as usize;
        let ix1 = (x1.ceil() as usize + pad as usize).min(self.w);
        let iy1 = (y1.ceil() as usize + pad as usize).min(self.h);
        let hw = width * 0.5;
        for y in iy0..iy1 {
            let py = y as f32 + 0.5;
            for x in ix0..ix1 {
                let d = Self::rr_sdf(x as f32 + 0.5, py, x0, y0, x1, y1, r).abs() - hw;
                let a = Self::smooth_cov(d) * c.a;
                if a > 0.002 {
                    self.blend_px(x, y, c.r, c.g, c.b, a);
                }
            }
        }
    }

    fn circle(&mut self, cx: f32, cy: f32, radius: f32, c: Color) {
        let pad = radius.ceil() as isize + 2;
        let ix0 = (cx.floor() as isize - pad).max(0) as usize;
        let iy0 = (cy.floor() as isize - pad).max(0) as usize;
        let ix1 = (cx.ceil() as usize + pad as usize).min(self.w);
        let iy1 = (cy.ceil() as usize + pad as usize).min(self.h);
        for y in iy0..iy1 {
            let py = y as f32 + 0.5;
            for x in ix0..ix1 {
                let d = (x as f32 + 0.5 - cx).hypot(py - cy) - radius;
                let a = Self::smooth_cov(d) * c.a;
                if a > 0.002 {
                    self.blend_px(x, y, c.r, c.g, c.b, a);
                }
            }
        }
    }

    fn circle_stroke(&mut self, cx: f32, cy: f32, radius: f32, width: f32, c: Color) {
        let pad = (radius + width).ceil() as isize + 2;
        let ix0 = (cx.floor() as isize - pad).max(0) as usize;
        let iy0 = (cy.floor() as isize - pad).max(0) as usize;
        let ix1 = (cx.ceil() as usize + pad as usize).min(self.w);
        let iy1 = (cy.ceil() as usize + pad as usize).min(self.h);
        let hw = width * 0.5;
        for y in iy0..iy1 {
            let py = y as f32 + 0.5;
            for x in ix0..ix1 {
                let d = ((x as f32 + 0.5 - cx).hypot(py - cy) - radius).abs() - hw;
                let a = Self::smooth_cov(d) * c.a;
                if a > 0.002 {
                    self.blend_px(x, y, c.r, c.g, c.b, a);
                }
            }
        }
    }

    fn line(&mut self, ax: f32, ay: f32, bx: f32, by: f32, width: f32, c: Color) {
        let pad = width.ceil() as isize + 2;
        let ix0 = (ax.min(bx).floor() as isize - pad).max(0) as usize;
        let iy0 = (ay.min(by).floor() as isize - pad).max(0) as usize;
        let ix1 = (ax.max(bx).ceil() as usize + pad as usize).min(self.w);
        let iy1 = (ay.max(by).ceil() as usize + pad as usize).min(self.h);
        let bax = bx - ax;
        let bay = by - ay;
        let denom = (bax * bax + bay * bay).max(1e-6);
        let hw = width * 0.5;
        for y in iy0..iy1 {
            let py = y as f32 + 0.5;
            for x in ix0..ix1 {
                let pax = x as f32 + 0.5 - ax;
                let pay = py - ay;
                let h = ((pax * bax + pay * bay) / denom).clamp(0.0, 1.0);
                let d = (pax - bax * h).hypot(pay - bay * h) - hw;
                let a = Self::smooth_cov(d) * c.a;
                if a > 0.002 {
                    self.blend_px(x, y, c.r, c.g, c.b, a);
                }
            }
        }
    }

    fn triangle(&mut self, ax: f32, ay: f32, bx: f32, by: f32, cx: f32, cy: f32, c: Color) {
        let ix0 = (ax.min(bx).min(cx).floor() as isize - 2).max(0) as usize;
        let iy0 = (ay.min(by).min(cy).floor() as isize - 2).max(0) as usize;
        let ix1 = (ax.max(bx).max(cx).ceil() as usize + 2).min(self.w);
        let iy1 = (ay.max(by).max(cy).ceil() as usize + 2).min(self.h);
        let sign = |px: f32, py: f32, x1: f32, y1: f32, x2: f32, y2: f32| {
            (px - x2) * (y1 - y2) - (x1 - x2) * (py - y2)
        };
        let edge_dist = |px: f32, py: f32, x1: f32, y1: f32, x2: f32, y2: f32| {
            let dx = x2 - x1;
            let dy = y2 - y1;
            let denom = (dx * dx + dy * dy).max(1e-6);
            let h = (((px - x1) * dx + (py - y1) * dy) / denom).clamp(0.0, 1.0);
            (px - (x1 + dx * h)).hypot(py - (y1 + dy * h))
        };
        for y in iy0..iy1 {
            let py = y as f32 + 0.5;
            for x in ix0..ix1 {
                let px = x as f32 + 0.5;
                let d1 = sign(px, py, ax, ay, bx, by);
                let d2 = sign(px, py, bx, by, cx, cy);
                let d3 = sign(px, py, cx, cy, ax, ay);
                let inside = !((d1 < 0.0 || d2 < 0.0 || d3 < 0.0)
                    && (d1 > 0.0 || d2 > 0.0 || d3 > 0.0));
                let ed = edge_dist(px, py, ax, ay, bx, by)
                    .min(edge_dist(px, py, bx, by, cx, cy))
                    .min(edge_dist(px, py, cx, cy, ax, ay));
                let sd = if inside { -ed } else { ed };
                let a = Self::smooth_cov(sd) * c.a;
                if a > 0.002 {
                    self.blend_px(x, y, c.r, c.g, c.b, a);
                }
            }
        }
    }

    fn draw_icon_id(&mut self, cx: f32, cy: f32, sz: f32, icon: IconId, c: Color) {
        struct CanvasIconAdapter<'a> {
            canvas: &'a mut Canvas,
            color: Color,
        }
        impl IconDraw for CanvasIconAdapter<'_> {
            fn line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, width: f32, alpha: f32) {
                self.canvas.line(x0, y0, x1, y1, width, self.color.with_alpha(self.color.a * alpha));
            }
            fn fill_rr(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, r: f32, alpha: f32) {
                self.canvas.fill_rr(x0, y0, x1, y1, r, self.color.with_alpha(self.color.a * alpha));
            }
            fn stroke_rr(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, r: f32, width: f32, alpha: f32) {
                self.canvas.stroke_rr(x0, y0, x1, y1, r, width, self.color.with_alpha(self.color.a * alpha));
            }
            fn fill_circle(&mut self, cx: f32, cy: f32, r: f32, alpha: f32) {
                self.canvas.circle(cx, cy, r, self.color.with_alpha(self.color.a * alpha));
            }
            fn stroke_circle(&mut self, cx: f32, cy: f32, r: f32, width: f32, alpha: f32) {
                self.canvas.circle_stroke(cx, cy, r, width, self.color.with_alpha(self.color.a * alpha));
            }
            fn fill_tri(&mut self, ax: f32, ay: f32, bx: f32, by: f32, cx: f32, cy: f32, alpha: f32) {
                self.canvas.triangle(ax, ay, bx, by, cx, cy, self.color.with_alpha(self.color.a * alpha));
            }
        }
        let mut ad = CanvasIconAdapter {
            canvas: self,
            color: c,
        };
        icons::draw_icon(&mut ad, icon, cx, cy, sz);
    }

    fn draw_icon(&mut self, cx: f32, cy: f32, sz: f32, a: &Action, muted: bool, c: Color) {
        self.draw_icon_id(cx, cy, sz, IconId::for_action(a, muted), c);
    }

    fn draw_speaker(&mut self, cx: f32, cy: f32, sz: f32, muted: bool, c: Color) {
        self.draw_icon_id(cx, cy, sz, if muted { IconId::VolumeOff } else { IconId::VolumeOn }, c);
    }

    fn draw_sun(&mut self, cx: f32, cy: f32, sz: f32, c: Color) {
        self.draw_icon_id(cx, cy, sz, IconId::Sun, c);
    }

    fn draw_seek_arrows(
        &mut self,
        cx: f32,
        cy: f32,
        sz: f32,
        dir: f32,
        a1: f32,
        a2: f32,
        c: Color,
    ) {
        let off = sz * 0.21;
        let alphas = if dir > 0.0 { [a1, a2] } else { [a2, a1] };
        for (idx, s) in [-1.0f32, 1.0f32].iter().enumerate() {
            let ox = cx + *s * off * 0.85;
            let tip_x = ox + dir * sz * 0.21;
            let back_x = ox - dir * sz * 0.15;
            self.triangle(
                back_x,
                cy - sz * 0.24,
                back_x,
                cy + sz * 0.24,
                tip_x,
                cy,
                c.with_alpha(alphas[idx]),
            );
        }
    }

    unsafe fn draw_text(
        &mut self,
        text: &str,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        font_px: i32,
        weight: i32,
        c: Color,
        center: bool,
        scratch: &mut CachedSurface,
    ) {
        if w <= 2 || h <= 2 || text.is_empty() || c.a <= 0.01 {
            return;
        }
        let uw = w as usize;
        let uh = h as usize;
        if !scratch.ensure(uw, uh) {
            return;
        }
        // Clear scratch DIB strictly to black before drawing luminance mask.
        std::ptr::write_bytes(scratch.bits, 0, uw * uh * 4);
        static HAS_SEGOE_VAR: OnceLock<bool> = OnceLock::new();
        let has_var = *HAS_SEGOE_VAR.get_or_init(|| {
            std::path::Path::new(r"C:\Windows\Fonts\SegUIVar.ttf").exists()
        });
        let face_name = if has_var {
            "Segoe UI Variable Display"
        } else {
            "Segoe UI"
        };
        thread_local! {
            static FONT_CACHE: std::cell::RefCell<std::collections::HashMap<(i32, i32), Handle>> =
                std::cell::RefCell::new(std::collections::HashMap::new());
        }
        let font = FONT_CACHE.with(|fc| {
            let mut map = fc.borrow_mut();
            if let Some(&h) = map.get(&(font_px, weight)) {
                return h;
            }
            let face = wide(face_name);
            let mut f = CreateFontW(
                -font_px, 0, 0, 0, weight, 0, 0, 0, 1, 0, 0, 4, 0, face.as_ptr(),
            );
            if f == 0 {
                let fb = wide("Segoe UI");
                f = CreateFontW(-font_px, 0, 0, 0, weight, 0, 0, 0, 1, 0, 0, 4, 0, fb.as_ptr());
            }
            map.insert((font_px, weight), f);
            f
        });
        let old_font = SelectObject(scratch.dc, font);
        SetBkMode(scratch.dc, 1); // TRANSPARENT
        SetBkColor(scratch.dc, 0x000000);
        SetTextColor(scratch.dc, 0xFFFFFF);
        let mut rc = RectI {
            left: 1,
            top: 0,
            right: w - 1,
            bottom: h,
        };
        let wt = wide(text);
        let flags = (if center { 1 } else { 0 }) | 0x04 | 0x20 | 0x8000;
        DrawTextW(scratch.dc, wt.as_ptr(), (wt.len() - 1) as i32, &mut rc, flags);

        let src = std::slice::from_raw_parts(scratch.bits, uw * uh * 4);
        for ty in 0..h {
            let dy = y + ty;
            if dy < 0 || dy >= self.h as i32 {
                continue;
            }
            for tx in 0..w {
                let dx = x + tx;
                if dx < 0 || dx >= self.w as i32 {
                    continue;
                }
                let si = (ty as usize * uw + tx as usize) * 4;
                let lum = (src[si] as f32 + src[si + 1] as f32 + src[si + 2] as f32) / 765.0;
                if lum > 0.015 {
                    self.blend_px(dx as usize, dy as usize, c.r, c.g, c.b, lum * c.a);
                }
            }
        }
        SelectObject(scratch.dc, old_font);
    }

    unsafe fn present(
        &self,
        hwnd: Handle,
        px: i32,
        py: i32,
        global_alpha: f32,
        out_surface: &mut CachedSurface,
    ) {
        if !out_surface.ensure(self.w, self.h) {
            return;
        }
        let dst = std::slice::from_raw_parts_mut(out_surface.bits, self.w * self.h * 4);
        for (d, s) in dst.chunks_exact_mut(4).zip(self.px.chunks_exact(4)) {
            let a = s[3] as f32 / 255.0;
            d[0] = (s[2] as f32 * a).round() as u8;
            d[1] = (s[1] as f32 * a).round() as u8;
            d[2] = (s[0] as f32 * a).round() as u8;
            d[3] = s[3];
        }
        let screen = GetDC(0);
        let dst_pt = PointI { x: px, y: py };
        let size = SizeI {
            cx: self.w as i32,
            cy: self.h as i32,
        };
        let src_pt = PointI { x: 0, y: 0 };
        let blend = BlendFunction {
            blend_op: 0,
            blend_flags: 0,
            source_constant_alpha: (global_alpha.clamp(0.0, 1.0) * 255.0).round() as u8,
            alpha_format: 1, // AC_SRC_ALPHA
        };
        UpdateLayeredWindow(
            hwnd,
            screen,
            &dst_pt,
            &size,
            out_surface.dc,
            &src_pt,
            0,
            &blend,
            ULW_ALPHA,
        );
        ReleaseDC(0, screen);
    }
}

struct RenderAnim {
    enter: f32,
    lens_pos: f32,
    lens_vel: f32,
    level_pos: f32,
    level_vel: f32,
    seek_bump: f32,
    gesture_bloom: f32,
    gesture_shake: f32,
    roulette_weights: [f32; 12],
    pointer_angle: Option<f32>,
}

fn circular_angle_diff(from: f32, to: f32) -> f32 {
    let mut d = (to - from) % std::f32::consts::TAU;
    if d > std::f32::consts::PI {
        d -= std::f32::consts::TAU;
    } else if d < -std::f32::consts::PI {
        d += std::f32::consts::TAU;
    }
    d
}

fn truncate_chars(s: &str, max: usize) -> String {
    let count = s.chars().count();
    if count <= max {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

unsafe fn render_toast_frame(
    toast_hwnd: Handle,
    toast: &ToastRequest,
    opacity: f32,
    prefs: SystemPrefs,
    style_cfg: OverlayStyleConfig,
    enter: f32,
    pop: f32,
    scale: f32,
    can_capture_backdrop: bool,
    out_surface: &mut CachedSurface,
    text_scratch: &mut CachedSurface,
    backdrop: &mut BackdropCache,
) {
    let use_blur =
        prefs.transparency && can_capture_backdrop && !matches!(style_cfg.style, GlassStyle::Frosted);
    let theme = GlassTheme::from_style(prefs.dark, style_cfg, use_blur);
    let (mx, my, mw, mh) = crate::input::active_monitor_rect();
    let s = |v: f32| v * scale;
    let slide = if prefs.animations {
        (1.0 - enter.clamp(0.0, 1.0)) * s(10.0)
    } else {
        0.0
    };
    let est_text_w = (toast.text.chars().count() as f32 * 7.6 + 56.0).clamp(156.0, 420.0);
    let body_w = s(est_text_w);
    let body_h = s(46.0);
    let pad = s(28.0);
    let cw = (body_w + pad * 2.0).round() as usize;
    let ch = (body_h + pad * 2.0).round() as usize;
    let px = mx + (mw - cw as i32) / 2;
    let py = my + mh - s(36.0) as i32 - body_h as i32 - pad as i32 + slide as i32;

    if use_blur {
        backdrop.capture_and_blur(px, py, cw, ch);
    }
    let bd = if use_blur && !backdrop.rgb.is_empty() {
        Some(&*backdrop)
    } else {
        None
    };

    let mut c = Canvas::new(cw, ch);
    let bx0 = pad;
    let by0 = pad;
    let bx1 = bx0 + body_w;
    let by1 = by0 + body_h;
    c.liquid_glass(bx0, by0, bx1, by1, body_h * 0.5, opacity, theme, bd, scale);

    let badge_col = if toast.is_error {
        theme.danger
    } else {
        theme.success
    };
    let p = pop.clamp(0.35, 1.15);
    let icx = bx0 + s(24.0);
    let icy = by0 + body_h * 0.5;
    c.circle(icx, icy, s(10.5) * p, badge_col.with_alpha(0.18));
    if toast.is_error {
        c.line(icx, icy - s(4.5) * p, icx, icy + s(1.0) * p, s(1.9), badge_col);
        c.circle(icx, icy + s(4.2) * p, s(1.2), badge_col);
    } else {
        c.line(
            icx - s(4.2) * p,
            icy + s(0.2) * p,
            icx - s(1.2) * p,
            icy + s(3.4) * p,
            s(1.9),
            badge_col,
        );
        c.line(
            icx - s(1.2) * p,
            icy + s(3.4) * p,
            icx + s(4.6) * p,
            icy - s(3.2) * p,
            s(1.9),
            badge_col,
        );
    }
    c.draw_text(
        &toast.text,
        (bx0 + s(42.0)) as i32,
        by0 as i32,
        (body_w - s(56.0)) as i32,
        body_h as i32,
        s(13.0).round() as i32,
        500,
        theme.label_primary,
        false,
        text_scratch,
    );
    c.present(toast_hwnd, px, py, enter.clamp(0.0, 1.0), out_surface);
}

#[derive(Default)]
struct RouletteStaticCache {
    key: u64,
    w: usize,
    h: usize,
    px: Vec<u8>,
    wedge_masks: Vec<Vec<(u32, u8)>>,
    wedge_rim_masks: Vec<Vec<(u32, u8)>>,
}

#[derive(Default)]
struct HandwritingStaticCache {
    key: u64,
    w: usize,
    h: usize,
    px: Vec<u8>,
}

fn roulette_cache_key(
    slots: &[RouletteSlot],
    radius: f32,
    show_labels: bool,
    px: i32,
    py: i32,
    dark: bool,
    opacity: f32,
    style: OverlayStyleConfig,
) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    slots.len().hash(&mut h);
    for s in slots {
        s.display_label().hash(&mut h);
        IconId::for_slot(s.icon.as_deref(), &s.action, false).key().hash(&mut h);
    }
    (radius.round() as i32).hash(&mut h);
    show_labels.hash(&mut h);
    px.hash(&mut h);
    py.hash(&mut h);
    dark.hash(&mut h);
    ((opacity * 100.0).round() as i32).hash(&mut h);
    style.accent_rgb.hash(&mut h);
    (style.style as u8).hash(&mut h);
    h.finish()
}

unsafe fn render_frame(
    hwnd: Handle,
    content: &OverlayContent,
    opacity: f32,
    prefs: SystemPrefs,
    style_cfg: OverlayStyleConfig,
    anim: &RenderAnim,
    scale: f32,
    can_capture_backdrop: bool,
    out_surface: &mut CachedSurface,
    text_scratch: &mut CachedSurface,
    backdrop: &mut BackdropCache,
    roulette_cache: &mut RouletteStaticCache,
    hw_cache: &mut HandwritingStaticCache,
) {
    let use_blur =
        prefs.transparency && can_capture_backdrop && !matches!(style_cfg.style, GlassStyle::Frosted);
    let theme = GlassTheme::from_style(prefs.dark, style_cfg, use_blur);
    let (mx, my, mw, mh) = crate::input::active_monitor_rect();
    let s = |v: f32| v * scale;
    let enter = anim.enter.clamp(0.0, 1.0);
    let alpha = enter;
    // Gentle spring slide offset (0 when reduced motion)
    let slide = if prefs.animations {
        (1.0 - enter) * s(10.0)
    } else {
        0.0
    };

    match content {
        OverlayContent::Hidden => {}
        OverlayContent::TopDock {
            selected,
            shortcuts,
            muted,
        } => {
            let body_w = s(544.0);
            let body_h = s(80.0);
            let pad = s(28.0);
            let cw = (body_w + pad * 2.0).round() as usize;
            let ch = (body_h + pad * 2.0).round() as usize;
            let px = mx + (mw - cw as i32) / 2;
            let py = my + s(16.0) as i32 - pad as i32 - slide as i32;

            if use_blur {
                backdrop.capture_and_blur(px, py, cw, ch);
            }
            let bd = if use_blur && !backdrop.rgb.is_empty() {
                Some(&*backdrop)
            } else {
                None
            };

            let mut c = Canvas::new(cw, ch);
            let bx0 = pad;
            let by0 = pad;
            let bx1 = bx0 + body_w;
            let by1 = by0 + body_h;
            c.liquid_glass(bx0, by0, bx1, by1, s(24.0), opacity, theme, bd, scale);

            let inner_pad = s(6.0);
            let inner_x0 = bx0 + inner_pad;
            let inner_w = body_w - inner_pad * 2.0;
            let slot_w = inner_w / 4.0;

            // Concentric Liquid Lens pill (outer r=24 - inset 6 = inner r=18) that stretches mid-flight!
            let stretch = if prefs.animations {
                (anim.lens_vel.abs() * 2.4).min(18.0) * scale
            } else {
                0.0
            };
            let lens_cx = inner_x0 + (anim.lens_pos + 0.5) * slot_w;
            let lens_hw = (slot_w - s(2.0)) * 0.5 + stretch * 0.5;
            let lx0 = (lens_cx - lens_hw).max(inner_x0);
            let lx1 = (lens_cx + lens_hw).min(inner_x0 + inner_w);
            let ly0 = by0 + inner_pad;
            let ly1 = by1 - inner_pad;
            c.fill_rr(lx0, ly0, lx1, ly1, s(18.0), theme.lens_fill);
            c.stroke_rr(lx0, ly0, lx1, ly1, s(18.0), s(1.0), theme.lens_rim);

            for (i, act) in shortcuts.iter().enumerate() {
                let sx0 = inner_x0 + i as f32 * slot_w;
                let scx = sx0 + slot_w * 0.5;
                let is_sel = i == *selected;
                let icon_col = if is_sel {
                    if theme.dark {
                        theme.accent_light
                    } else {
                        theme.accent
                    }
                } else {
                    theme.label_secondary
                };
                let text_col = if is_sel {
                    theme.label_primary
                } else {
                    theme.label_secondary
                };
                let icon_sz = if is_sel { s(24.0) } else { s(21.0) };
                if is_sel {
                    c.circle(scx, by0 + s(27.0), s(16.0), icon_col.with_alpha(0.14));
                }
                c.draw_icon(
                    scx,
                    by0 + s(27.0),
                    icon_sz,
                    act,
                    *muted == Some(true),
                    icon_col,
                );
                let label = act.short_label(*muted);
                c.draw_text(
                    &label,
                    (sx0 + s(4.0)) as i32,
                    (by0 + s(45.0)) as i32,
                    (slot_w - s(8.0)) as i32,
                    s(22.0) as i32,
                    s(12.0).round() as i32,
                    if is_sel { 600 } else { 500 },
                    text_col,
                    true,
                    text_scratch,
                );
            }

            c.present(hwnd, px, py, alpha, out_surface);
        }
        OverlayContent::Roulette {
            slots,
            selected,
            radius,
            show_labels,
            anchor,
            title,
            ..
        } => {
            let n = slots.len().max(1);
            let outer_r = s(radius.clamp(100.0, 185.0));
            let inner_r = outer_r * 0.37;
            let pad = s(28.0);
            let diam = outer_r * 2.0;
            let cw = (diam + pad * 2.0).round() as usize;
            let ch = cw;

            let min_x = mx + s(8.0) as i32;
            let max_x = mx + mw - cw as i32 - s(8.0) as i32;
            let min_y = my + s(8.0) as i32;
            let max_y = my + mh - ch as i32 - s(8.0) as i32;
            let px = (anchor.0 - cw as i32 / 2).clamp(min_x.min(max_x), max_x.max(min_x));
            let py = (anchor.1 - ch as i32 / 2).clamp(min_y.min(max_y), max_y.max(min_y));

            let cx = cw as f32 * 0.5;
            let cy = ch as f32 * 0.5;
            let sector = std::f32::consts::TAU / n as f32;
            let half_sector = sector * 0.5;

            // Build static glass disc + backdrop + dividers + base icons + precomputed wedge masks ONCE!
            let key = roulette_cache_key(slots, *radius, *show_labels, px, py, prefs.dark, opacity, style_cfg);
            if roulette_cache.key != key || roulette_cache.w != cw || roulette_cache.h != ch {
                if use_blur {
                    backdrop.capture_and_blur(px, py, cw, ch);
                }
                let bd = if use_blur && !backdrop.rgb.is_empty() {
                    Some(&*backdrop)
                } else {
                    None
                };
                let mut base = Canvas::new(cw, ch);
                base.liquid_glass(
                    cx - outer_r,
                    cy - outer_r,
                    cx + outer_r,
                    cy + outer_r,
                    outer_r,
                    opacity,
                    theme,
                    bd,
                    scale,
                );
                if n >= 2 {
                    let div_col = if theme.dark {
                        Color::rgba(255, 255, 255, 0.11)
                    } else {
                        Color::rgba(0, 0, 0, 0.08)
                    };
                    for i in 0..n {
                        let a = -std::f32::consts::FRAC_PI_2 - half_sector + i as f32 * sector;
                        let r0 = inner_r + s(4.0);
                        let r1 = outer_r - s(6.0);
                        base.line(
                            cx + a.cos() * r0,
                            cy + a.sin() * r0,
                            cx + a.cos() * r1,
                            cy + a.sin() * r1,
                            s(0.9),
                            div_col,
                        );
                    }
                }
                let r_mid = (inner_r + outer_r) * 0.50;
                for (i, slot) in slots.iter().enumerate() {
                    let ang = if n == 1 {
                        -std::f32::consts::FRAC_PI_2
                    } else {
                        -std::f32::consts::FRAC_PI_2 + i as f32 * sector
                    };
                    let sx = cx + ang.cos() * r_mid;
                    let sy = cy + ang.sin() * r_mid;
                    let icon = IconId::for_slot(slot.icon.as_deref(), &slot.action, false);
                    if *show_labels {
                        base.draw_icon_id(sx, sy - s(9.0), s(17.5), icon, theme.label_secondary);
                        let lbl = truncate_chars(&slot.display_label(), 11);
                        base.draw_text(
                            &lbl,
                            (sx - s(36.0)) as i32,
                            (sy + s(2.5)) as i32,
                            s(72.0) as i32,
                            s(18.0) as i32,
                            s(10.5).round().max(10.0) as i32,
                            500,
                            theme.label_secondary,
                            true,
                            text_scratch,
                        );
                    } else {
                        base.draw_icon_id(sx, sy, s(22.0), icon, theme.label_secondary);
                    }
                }

                // Precompute compact `(pixel_index, coverage_u8)` masks for EVERY wedge ONCE.
                // Spin/hover frames do ZERO `hypot`/`atan2`/`smooth_cov` -> ~0.3 ms/frame!
                let mut wedge_masks = vec![Vec::<(u32, u8)>::new(); n];
                let mut wedge_rim_masks = vec![Vec::<(u32, u8)>::new(); n];
                let r_in_hi = inner_r + s(4.0);
                let r_out_hi = outer_r - s(6.0);
                let ix0 = (cx - outer_r - 2.0).max(0.0) as usize;
                let iy0 = (cy - outer_r - 2.0).max(0.0) as usize;
                let ix1 = (cx + outer_r + 2.0).ceil().min(cw as f32) as usize;
                let iy1 = (cy + outer_r + 2.0).ceil().min(ch as f32) as usize;
                for y in iy0..iy1 {
                    let dy = y as f32 + 0.5 - cy;
                    for x in ix0..ix1 {
                        let dx = x as f32 + 0.5 - cx;
                        let rad = dx.hypot(dy);
                        if rad < r_in_hi - 2.0 || rad > r_out_hi + 2.0 {
                            continue;
                        }
                        let (wi, da) = if n == 1 {
                            (0usize, 0.0f32)
                        } else {
                            let mut a = dy.atan2(dx) + std::f32::consts::FRAC_PI_2;
                            if a < 0.0 {
                                a += std::f32::consts::TAU;
                            }
                            let wi = (((a + half_sector) / sector).floor() as usize) % n;
                            let wc = wi as f32 * sector;
                            let da = circular_angle_diff(wc, a).abs();
                            (wi, da)
                        };
                        let sd = if n == 1 {
                            (r_in_hi - rad).max(rad - r_out_hi)
                        } else {
                            (r_in_hi - rad).max(rad - r_out_hi).max((da - half_sector) * rad)
                        };
                        let cov = Canvas::smooth_cov(sd);
                        if cov > 0.01 {
                            let pidx = (y * cw + x) as u32;
                            wedge_masks[wi].push((pidx, (cov * 255.0).round() as u8));
                            let rim_d = (rad - r_out_hi + s(1.4)).abs() - s(1.4);
                            let rim_cov = Canvas::smooth_cov(rim_d) * cov;
                            if rim_cov > 0.02 {
                                wedge_rim_masks[wi].push((pidx, (rim_cov * 255.0).round() as u8));
                            }
                        }
                    }
                }

                // Draw static central hub disc into cache too!
                let hub_fill = if theme.dark {
                    Color::rgba(22, 22, 26, 0.90)
                } else {
                    Color::rgba(255, 255, 255, 0.92)
                };
                let hub_rim = if theme.dark {
                    Color::rgba(255, 255, 255, 0.20)
                } else {
                    Color::rgba(0, 0, 0, 0.11)
                };
                base.circle(cx, cy, inner_r, hub_fill);
                base.circle_stroke(cx, cy, inner_r, s(1.0), hub_rim);

                roulette_cache.key = key;
                roulette_cache.w = cw;
                roulette_cache.h = ch;
                roulette_cache.px = base.px;
                roulette_cache.wedge_masks = wedge_masks;
                roulette_cache.wedge_rim_masks = wedge_rim_masks;
            }

            let mut c = Canvas {
                w: cw,
                h: ch,
                px: roulette_cache.px.clone(),
            };

            // Silky cross-faded wedge highlights using precomputed masks (ZERO trig!).
            let hi_rgb = theme.accent;
            let rim_rgb = if theme.dark { theme.accent_light } else { theme.accent };
            let hi_base_a = if theme.dark { 0.30 } else { 0.19 };
            let rim_base_a = if theme.dark { 0.80 } else { 0.70 };
            let r_mid = (inner_r + outer_r) * 0.50;
            for i in 0..n.min(12) {
                let wgt = anim.roulette_weights[i].clamp(0.0, 1.0);
                if wgt <= 0.01 {
                    continue;
                }
                if let Some(mask) = roulette_cache.wedge_masks.get(i) {
                    let fa = hi_base_a * wgt;
                    for &(pidx, cov_u8) in mask {
                        let y = pidx as usize / cw;
                        let x = pidx as usize % cw;
                        c.blend_px(x, y, hi_rgb.r, hi_rgb.g, hi_rgb.b, (cov_u8 as f32 / 255.0) * fa);
                    }
                }
                if let Some(rmask) = roulette_cache.wedge_rim_masks.get(i) {
                    let ra = rim_base_a * wgt;
                    for &(pidx, cov_u8) in rmask {
                        let y = pidx as usize / cw;
                        let x = pidx as usize % cw;
                        c.blend_px(x, y, rim_rgb.r, rim_rgb.g, rim_rgb.b, (cov_u8 as f32 / 255.0) * ra);
                    }
                }
                if wgt > 0.35 {
                    if let Some(slot) = slots.get(i) {
                        let ang = if n == 1 {
                            -std::f32::consts::FRAC_PI_2
                        } else {
                            -std::f32::consts::FRAC_PI_2 + i as f32 * sector
                        };
                        let sx = cx + ang.cos() * r_mid;
                        let sy = cy + ang.sin() * r_mid;
                        let active_col = if theme.dark {
                            theme.label_primary
                        } else {
                            theme.accent
                        }
                        .with_alpha(wgt);
                        let icon = IconId::for_slot(slot.icon.as_deref(), &slot.action, false);
                        if *show_labels {
                            c.draw_icon_id(sx, sy - s(9.0), s(17.5 + 1.8 * wgt), icon, active_col);
                            let lbl = truncate_chars(&slot.display_label(), 11);
                            c.draw_text(
                                &lbl,
                                (sx - s(36.0)) as i32,
                                (sy + s(2.5)) as i32,
                                s(72.0) as i32,
                                s(18.0) as i32,
                                s(10.5).round().max(10.0) as i32,
                                600,
                                active_col,
                                true,
                                text_scratch,
                            );
                        } else {
                            c.draw_icon_id(sx, sy, s(22.0 + 2.2 * wgt), icon, active_col);
                        }
                    }
                }
            }

            // Continuous live polar dial dot orbiting the hub rim at exact finger angle!
            if let Some(pa) = anim.pointer_angle {
                let dr = inner_r + s(1.0);
                let dx = cx + pa.cos() * dr;
                let dy = cy + pa.sin() * dr;
                c.circle(dx, dy, s(6.5), rim_rgb.with_alpha(0.28));
                c.circle(dx, dy, s(3.4), rim_rgb);
            }

            if let Some(idx) = selected.filter(|i| *i < slots.len()) {
                let slot = &slots[idx];
                let lbl = truncate_chars(&slot.display_label(), 12);
                c.draw_text(
                    &lbl,
                    (cx - inner_r + s(6.0)) as i32,
                    (cy - s(16.0)) as i32,
                    (inner_r * 2.0 - s(12.0)) as i32,
                    s(20.0) as i32,
                    s(12.5).round() as i32,
                    600,
                    theme.label_primary,
                    true,
                    text_scratch,
                );
                let sub = format!("{}/{}", idx + 1, n);
                c.draw_text(
                    &sub,
                    (cx - inner_r + s(6.0)) as i32,
                    (cy + s(4.0)) as i32,
                    (inner_r * 2.0 - s(12.0)) as i32,
                    s(16.0) as i32,
                    s(10.5).round().max(10.0) as i32,
                    500,
                    rim_rgb,
                    true,
                    text_scratch,
                );
            } else {
                let hd = truncate_chars(title, 13);
                c.draw_text(
                    &hd,
                    (cx - inner_r + s(6.0)) as i32,
                    (cy - s(14.0)) as i32,
                    (inner_r * 2.0 - s(12.0)) as i32,
                    s(18.0) as i32,
                    s(11.5).round() as i32,
                    600,
                    theme.label_primary,
                    true,
                    text_scratch,
                );
                c.draw_text(
                    "Cancel",
                    (cx - inner_r + s(6.0)) as i32,
                    (cy + s(4.0)) as i32,
                    (inner_r * 2.0 - s(12.0)) as i32,
                    s(16.0) as i32,
                    s(10.5).round().max(10.0) as i32,
                    500,
                    theme.label_secondary,
                    true,
                    text_scratch,
                );
            }

            c.present(hwnd, px, py, alpha, out_surface);
        }
        OverlayContent::Level {
            brightness,
            value,
            muted,
            custom_label,
        } => {
            let body_w = s(68.0);
            let body_h = s(228.0);
            let pad = s(28.0);
            let cw = (body_w + pad * 2.0).round() as usize;
            let ch = (body_h + pad * 2.0).round() as usize;
            let px = if *brightness {
                mx + s(20.0) as i32 - pad as i32 - slide as i32
            } else {
                mx + mw - s(20.0) as i32 - body_w as i32 - pad as i32 + slide as i32
            };
            let py = my + (mh - ch as i32) / 2;

            if use_blur {
                backdrop.capture_and_blur(px, py, cw, ch);
            }
            let bd = if use_blur && !backdrop.rgb.is_empty() {
                Some(&*backdrop)
            } else {
                None
            };

            let mut c = Canvas::new(cw, ch);
            let bx0 = pad;
            let by0 = pad;
            let bx1 = bx0 + body_w;
            let by1 = by0 + body_h;
            c.liquid_glass(bx0, by0, bx1, by1, s(34.0), opacity, theme, bd, scale);

            let cx = bx0 + body_w * 0.5;
            let (fill_top, fill_bot, icon_col) = if *brightness {
                (theme.bright_top, theme.bright_bot, theme.bright_top)
            } else if *muted {
                (theme.danger, theme.danger.with_alpha(0.75), theme.danger)
            } else {
                (theme.accent_light, theme.accent, theme.label_primary)
            };

            if *brightness {
                c.draw_sun(cx, by0 + s(28.0), s(22.0), icon_col);
            } else {
                c.draw_speaker(cx, by0 + s(28.0), s(22.0), *muted, icon_col);
            }

            // Sleek slim Control Center liquid track.
            let bar_w = s(10.0);
            let bar_x0 = cx - bar_w * 0.5;
            let bar_x1 = cx + bar_w * 0.5;
            let bar_y0 = by0 + s(54.0);
            let bar_y1 = by0 + s(180.0);
            c.fill_rr(bar_x0, bar_y0, bar_x1, bar_y1, bar_w * 0.5, theme.track_well);

            let fv = anim.level_pos.clamp(0.0, 1.0);
            let fh = (bar_y1 - bar_y0) * fv;
            if fh > s(2.0) {
                let fy0 = bar_y1 - fh;
                c.fill_rr_grad_v(bar_x0, fy0, bar_x1, bar_y1, bar_w * 0.5, fill_top, fill_bot);
                // Transient meniscus highlight while actively moving.
                let motion_sheen = (anim.level_vel.abs() * 0.6).clamp(0.0, 0.55);
                if motion_sheen > 0.05 && fv > 0.06 {
                    c.circle(
                        cx,
                        fy0 + bar_w * 0.5,
                        s(3.2),
                        Color::rgba(255, 255, 255, motion_sheen),
                    );
                }
            }

            let pct = format!("{:.0}%", (value.clamp(0.0, 1.0) * 100.0).round());
            c.draw_text(
                &pct,
                bx0 as i32,
                (by1 - s(42.0)) as i32,
                body_w as i32,
                s(20.0) as i32,
                s(14.5).round() as i32,
                600,
                theme.label_primary,
                true,
                text_scratch,
            );
            let tag = if let Some(lbl) = custom_label {
                lbl.as_str()
            } else if *brightness {
                "Bright"
            } else if *muted {
                "Muted"
            } else {
                "Vol"
            };
            // Always >= 10.5px per Apple HIG desktop minimum.
            c.draw_text(
                tag,
                bx0 as i32,
                (by1 - s(23.0)) as i32,
                body_w as i32,
                s(16.0) as i32,
                s(11.0).round() as i32,
                500,
                theme.label_secondary,
                true,
                text_scratch,
            );

            c.present(hwnd, px, py, alpha, out_surface);
        }
        OverlayContent::Seek {
            direction,
            total_seconds,
            custom_text,
        } => {
            let bump = if prefs.animations {
                anim.seek_bump.clamp(-0.02, 0.08)
            } else {
                0.0
            };
            let body_w = s(184.0) * (1.0 + bump);
            let body_h = s(56.0) * (1.0 + bump * 0.7);
            let pad = s(28.0);
            let cw = (body_w + pad * 2.0).round() as usize;
            let ch = (body_h + pad * 2.0).round() as usize;
            let px = mx + (mw - cw as i32) / 2;
            let py = my + mh - s(36.0) as i32 - body_h as i32 - pad as i32 + slide as i32;

            if use_blur {
                backdrop.capture_and_blur(px, py, cw, ch);
            }
            let bd = if use_blur && !backdrop.rgb.is_empty() {
                Some(&*backdrop)
            } else {
                None
            };

            let mut c = Canvas::new(cw, ch);
            let bx0 = pad;
            let by0 = pad;
            let bx1 = bx0 + body_w;
            let by1 = by0 + body_h;
            c.liquid_glass(bx0, by0, bx1, by1, body_h * 0.5, opacity, theme, bd, scale);

            let dir = if *direction < 0 { -1.0 } else { 1.0 };
            let arrow_x = if *direction < 0 {
                bx0 + s(32.0)
            } else {
                bx1 - s(32.0)
            };
            let lead = 0.55 + (anim.seek_bump * 5.0).clamp(0.0, 0.45);
            c.draw_seek_arrows(arrow_x, by0 + body_h * 0.5, s(20.0), dir, 0.65, lead, theme.seek);

            let text = if let Some(ct) = custom_text {
                ct.clone()
            } else if *total_seconds >= 0 {
                format!("+{total_seconds}s")
            } else {
                format!("{total_seconds}s")
            };
            c.draw_text(
                &text,
                (bx0 + s(36.0)) as i32,
                by0 as i32,
                (body_w - s(72.0)) as i32,
                body_h as i32,
                s(18.0).round() as i32,
                600,
                theme.label_primary,
                true,
                text_scratch,
            );

            c.present(hwnd, px, py, alpha, out_surface);
        }
        OverlayContent::Gesture {
            points,
            matched,
            failed,
        } => {
            let body_w = s(216.0);
            let body_h = s(228.0);
            let pad = s(30.0);
            let cw = (body_w + pad * 2.0).round() as usize;
            let ch = (body_h + pad * 2.0).round() as usize;
            let shake_x = if prefs.animations {
                anim.gesture_shake * scale
            } else {
                0.0
            };
            let px = mx + (mw - cw as i32) / 2 + shake_x as i32;
            let py = my + (mh - ch as i32) / 2 - slide as i32;

            if use_blur {
                backdrop.capture_and_blur(px, py, cw, ch);
            }
            let bd = if use_blur && !backdrop.rgb.is_empty() {
                Some(&*backdrop)
            } else {
                None
            };

            let mut c = Canvas::new(cw, ch);
            let bx0 = pad;
            let by0 = pad;
            let bx1 = bx0 + body_w;
            let by1 = by0 + body_h;
            c.liquid_glass(bx0, by0, bx1, by1, s(28.0), opacity, theme, bd, scale);

            // Subtle 3x3 spatial dots directly on the glass (NO boxy inner rectangle!).
            let gx0 = bx0 + s(28.0);
            let gy0 = by0 + s(28.0);
            let gw = body_w - s(56.0);
            let gh = body_h - s(80.0);
            let dot_col = if theme.dark {
                Color::rgba(255, 255, 255, 0.16)
            } else {
                Color::rgba(0, 0, 0, 0.14)
            };
            for r_i in 0..3 {
                for c_i in 0..3 {
                    let dx = gx0 + gw * (c_i as f32 / 2.0);
                    let dy = gy0 + gh * (r_i as f32 / 2.0);
                    c.circle(dx, dy, s(1.8), dot_col);
                }
            }

            // Match bloom ring.
            if matched.is_some() && anim.gesture_bloom > 0.02 {
                let rad = s(18.0 + anim.gesture_bloom * 34.0);
                let ba = (1.0 - anim.gesture_bloom).clamp(0.0, 1.0) * 0.55;
                c.circle_stroke(
                    bx0 + body_w * 0.5,
                    gy0 + gh * 0.5,
                    rad,
                    s(2.5),
                    theme.success.with_alpha(ba),
                );
            }

            let stroke_col = if *failed {
                theme.danger
            } else if matched.is_some() {
                theme.success
            } else {
                theme.accent_light
            };

            if points.len() >= 2 {
                let step = (points.len() / 64).max(1);
                let mut prev = points[0];
                for p in points.iter().step_by(step).skip(1) {
                    c.line(
                        gx0 + prev.x * gw,
                        gy0 + prev.y * gh,
                        gx0 + p.x * gw,
                        gy0 + p.y * gh,
                        s(3.4),
                        stroke_col,
                    );
                    prev = *p;
                }
                let hx = gx0 + prev.x * gw;
                let hy = gy0 + prev.y * gh;
                c.circle(hx, hy, s(8.0), stroke_col.with_alpha(0.24));
                c.circle(hx, hy, s(4.2), stroke_col);
            }

            let caption = if let Some(name) = matched {
                name.as_str()
            } else if *failed {
                "No match"
            } else {
                "Draw gesture"
            };
            let tcol = if *failed {
                theme.danger
            } else if matched.is_some() {
                theme.success
            } else {
                theme.label_primary
            };
            c.draw_text(
                caption,
                (bx0 + s(12.0)) as i32,
                (by1 - s(38.0)) as i32,
                (body_w - s(24.0)) as i32,
                s(24.0) as i32,
                s(13.0).round() as i32,
                600,
                tcol,
                true,
                text_scratch,
            );

            c.present(hwnd, px, py, alpha, out_surface);
        }
        OverlayContent::Handwriting {
            strokes,
            active,
            recognized,
            progress,
        } => {
            let body_w = s(512.0);
            let body_h = s(178.0);
            let pad = s(28.0);
            let cw = (body_w + pad * 2.0).round() as usize;
            let ch = (body_h + pad * 2.0).round() as usize;
            let px = mx + (mw - cw as i32) / 2;
            let py = my + mh - s(48.0) as i32 - body_h as i32 - pad as i32 + slide as i32;

            let bx0 = pad;
            let by0 = pad;
            let bx1 = bx0 + body_w;
            let by1 = by0 + body_h;
            let gx0 = bx0 + s(22.0);
            let gy0 = by0 + s(34.0);
            let gw = body_w - s(44.0);
            let gh = s(96.0);

            // Cache static frosted writing pad background -> live ink renders in < 0.3 ms!
            let hw_key = {
                use std::hash::{Hash, Hasher};
                let mut h = std::collections::hash_map::DefaultHasher::new();
                cw.hash(&mut h);
                ch.hash(&mut h);
                px.hash(&mut h);
                py.hash(&mut h);
                prefs.dark.hash(&mut h);
                ((opacity * 100.0).round() as i32).hash(&mut h);
                style_cfg.accent_rgb.hash(&mut h);
                (style_cfg.style as u8).hash(&mut h);
                h.finish()
            };
            if hw_cache.key != hw_key || hw_cache.w != cw || hw_cache.h != ch {
                if use_blur {
                    backdrop.capture_and_blur(px, py, cw, ch);
                }
                let bd = if use_blur && !backdrop.rgb.is_empty() {
                    Some(&*backdrop)
                } else {
                    None
                };
                let mut base = Canvas::new(cw, ch);
                base.liquid_glass(bx0, by0, bx1, by1, s(26.0), opacity, theme, bd, scale);
                base.draw_text(
                    "Write words · Alt+drag to write · Esc to exit",
                    (bx0 + s(20.0)) as i32,
                    (by0 + s(12.0)) as i32,
                    (body_w - s(40.0)) as i32,
                    s(18.0) as i32,
                    s(11.0).round() as i32,
                    500,
                    theme.label_secondary,
                    false,
                    text_scratch,
                );
                let base_y = gy0 + gh * 0.78;
                let dot_col = if theme.dark {
                    Color::rgba(255, 255, 255, 0.16)
                } else {
                    Color::rgba(0, 0, 0, 0.14)
                };
                let mut dx = gx0;
                while dx < gx0 + gw {
                    base.circle(dx, base_y, s(1.1), dot_col);
                    dx += s(10.0);
                }
                hw_cache.key = hw_key;
                hw_cache.w = cw;
                hw_cache.h = ch;
                hw_cache.px = base.px;
            }

            let mut c = Canvas {
                w: cw,
                h: ch,
                px: hw_cache.px.clone(),
            };

            let ink_col = if theme.dark {
                theme.accent_light
            } else {
                theme.accent
            };
            let draw_stroke = |canvas: &mut Canvas, pts: &[Point]| {
                if pts.is_empty() {
                    return;
                }
                if pts.len() == 1 {
                    canvas.circle(
                        gx0 + pts[0].x.clamp(0.0, 1.0) * gw,
                        gy0 + pts[0].y.clamp(0.0, 1.0) * gh,
                        s(2.4),
                        ink_col,
                    );
                    return;
                }
                let mut prev = pts[0];
                for p in pts.iter().skip(1) {
                    canvas.line(
                        gx0 + prev.x.clamp(0.0, 1.0) * gw,
                        gy0 + prev.y.clamp(0.0, 1.0) * gh,
                        gx0 + p.x.clamp(0.0, 1.0) * gw,
                        gy0 + p.y.clamp(0.0, 1.0) * gh,
                        s(2.8),
                        ink_col,
                    );
                    prev = *p;
                }
            };
            for st in strokes {
                draw_stroke(&mut c, st);
            }
            draw_stroke(&mut c, active);

            let pb_y = by1 - s(38.0);
            c.fill_rr(gx0, pb_y, gx0 + gw, pb_y + s(3.0), s(1.5), theme.track_well);
            let pf = progress.clamp(0.0, 1.0);
            if pf > 0.01 {
                c.fill_rr(gx0, pb_y, gx0 + gw * pf, pb_y + s(3.0), s(1.5), ink_col);
            }

            let preview = if recognized.trim().is_empty() {
                "Waiting for handwriting…"
            } else {
                recognized.trim()
            };
            c.draw_text(
                preview,
                (bx0 + s(20.0)) as i32,
                (by1 - s(32.0)) as i32,
                (body_w - s(40.0)) as i32,
                s(24.0) as i32,
                s(14.0).round() as i32,
                if recognized.trim().is_empty() { 400 } else { 600 },
                if recognized.trim().is_empty() {
                    theme.label_secondary
                } else {
                    theme.label_primary
                },
                true,
                text_scratch,
            );
            c.present(hwnd, px, py, alpha, out_surface);
        }
        OverlayContent::ProfileBadge { name } => {
            let est_w = (name.chars().count() as f32 * 7.8 + 56.0).clamp(132.0, 290.0);
            let body_w = s(est_w);
            let body_h = s(38.0);
            let pad = s(24.0);
            let cw = (body_w + pad * 2.0).round() as usize;
            let ch = (body_h + pad * 2.0).round() as usize;
            let px = mx + (mw - cw as i32) / 2;
            let py = my + s(16.0) as i32 - pad as i32 - slide as i32;

            if use_blur {
                backdrop.capture_and_blur(px, py, cw, ch);
            }
            let bd = if use_blur && !backdrop.rgb.is_empty() {
                Some(&*backdrop)
            } else {
                None
            };

            let mut c = Canvas::new(cw, ch);
            let bx0 = pad;
            let by0 = pad;
            let bx1 = bx0 + body_w;
            let by1 = by0 + body_h;
            c.liquid_glass(bx0, by0, bx1, by1, body_h * 0.5, opacity, theme, bd, scale);
            c.circle(
                bx0 + s(20.0),
                by0 + body_h * 0.5,
                s(4.0),
                if theme.dark {
                    theme.accent_light
                } else {
                    theme.accent
                },
            );
            c.draw_text(
                name,
                (bx0 + s(32.0)) as i32,
                by0 as i32,
                (body_w - s(46.0)) as i32,
                body_h as i32,
                s(12.5).round() as i32,
                600,
                theme.label_primary,
                false,
                text_scratch,
            );
            c.present(hwnd, px, py, alpha, out_surface);
        }
        OverlayContent::Toast { .. } => {}
    }
}

fn run_overlay_thread(pair: Arc<(Mutex<Shared>, Condvar)>) {
    let (hwnd, can_capture_backdrop) = unsafe { create_overlay_window() };
    let (toast_hwnd, toast_can_blur) = unsafe { create_overlay_window() };
    if hwnd == 0 {
        return;
    }

    let mut out_surface = CachedSurface::new();
    let mut text_scratch = CachedSurface::new();
    let mut backdrop = BackdropCache::new();
    let mut toast_surface = CachedSurface::new();
    let mut toast_backdrop = BackdropCache::new();
    let mut roulette_cache = RouletteStaticCache::default();
    let mut hw_cache = HandwritingStaticCache::default();
    let mut prefs = win_theme::read_system_prefs();
    let mut last_prefs_check = Instant::now();

    let mut last_rendered: OverlayContent = OverlayContent::Hidden;
    let mut visible = false;
    let mut last_seq = u64::MAX;
    let mut last_toast_seq = u64::MAX;
    let mut toast_visible = false;
    let mut active_toast: Option<ToastRequest> = None;
    let mut last_tick = Instant::now();
    let mut last_seek_total: Option<i32> = None;

    let mut enter_sp = Spring::new(0.0);
    let mut lens_sp = Spring::new(0.0);
    let mut level_sp = Spring::new(0.5);
    let mut seek_bump_sp = Spring::new(0.0);
    let mut bloom_sp = Spring::new(0.0);
    let mut shake_sp = Spring::new(0.0);
    let mut toast_enter_sp = Spring::new(0.0);
    let mut toast_pop_sp = Spring::new(0.4);
    let mut roulette_weights = [0.0f32; 12];
    let mut smooth_ptr_angle: Option<f32> = None;

    loop {
        let (req, toast_req) = {
            let mut guard = pair.0.lock().unwrap();
            let now = Instant::now();
            if let Some(exp) = guard.req.expires_at {
                if now >= exp {
                    guard.req.content = OverlayContent::Hidden;
                    guard.req.expires_at = None;
                    guard.req.seq = guard.req.seq.wrapping_add(1);
                }
            }
            if guard.toast.as_ref().is_some_and(|t| now >= t.expires_at) {
                guard.toast = None;
            }
            if guard.instant_hide {
                guard.instant_hide = false;
                enter_sp = Spring::new(0.0);
                toast_enter_sp = Spring::new(0.0);
            }
            let target_hidden =
                !guard.req.enabled || matches!(guard.req.content, OverlayContent::Hidden);
            let toast_target_hidden = guard.toast.is_none();
            let can_sleep = target_hidden
                && enter_sp.pos <= 0.005
                && toast_target_hidden
                && toast_enter_sp.pos <= 0.005;
            if can_sleep {
                if visible {
                    unsafe { ShowWindow(hwnd, SW_HIDE) };
                    visible = false;
                    last_rendered = OverlayContent::Hidden;
                    last_seek_total = None;
                    backdrop.invalidate();
                }
                if toast_visible && toast_hwnd != 0 {
                    unsafe { ShowWindow(toast_hwnd, SW_HIDE) };
                    toast_visible = false;
                    active_toast = None;
                    toast_backdrop.invalidate();
                }
                guard = pair
                    .1
                    .wait_while(guard, |s| {
                        (!s.req.enabled || matches!(s.req.content, OverlayContent::Hidden))
                            && s.toast.is_none()
                    })
                    .unwrap();
                last_tick = Instant::now();
            }
            (guard.req.clone(), guard.toast.clone())
        };

        let frame_start = Instant::now();
        if last_prefs_check.elapsed() > Duration::from_millis(1200) {
            prefs = win_theme::read_system_prefs();
            last_prefs_check = frame_start;
        }
        unsafe { pump_messages() };

        let dt = frame_start
            .duration_since(last_tick)
            .as_secs_f32()
            .clamp(0.001, 0.05);
        last_tick = frame_start;

        let seq_changed = req.seq != last_seq;
        last_seq = req.seq;

        let target_visible = req.enabled && !matches!(req.content, OverlayContent::Hidden);
        if target_visible {
            let first_show = matches!(last_rendered, OverlayContent::Hidden);
            let kind_changed = !same_kind(&last_rendered, &req.content);
            if first_show || kind_changed {
                backdrop.invalidate();
                prefs = win_theme::read_system_prefs();
                match &req.content {
                    OverlayContent::TopDock { selected, .. } => {
                        lens_sp = Spring::new(*selected as f32);
                    }
                    OverlayContent::Roulette { selected, pointer_angle, .. } => {
                        roulette_weights = [0.0; 12];
                        if let Some(idx) = selected.filter(|i| *i < 12) {
                            roulette_weights[idx] = 1.0;
                        }
                        smooth_ptr_angle = *pointer_angle;
                    }
                    OverlayContent::Level { value, .. } => {
                        level_sp = Spring::new(*value);
                    }
                    OverlayContent::Seek { total_seconds, .. } => {
                        seek_bump_sp = Spring::new(0.0);
                        seek_bump_sp.vel = 1.6;
                        last_seek_total = Some(*total_seconds);
                    }
                    OverlayContent::Gesture {
                        matched, failed, ..
                    } => {
                        bloom_sp = Spring::new(0.0);
                        shake_sp = Spring::new(0.0);
                        if matched.is_some() {
                            bloom_sp.vel = 4.2;
                        } else if *failed {
                            shake_sp.vel = 220.0;
                        }
                    }
                    _ => {}
                }
            } else {
                match &req.content {
                    OverlayContent::Seek { total_seconds, .. } => {
                        if last_seek_total != Some(*total_seconds) {
                            seek_bump_sp.vel += 1.8;
                            last_seek_total = Some(*total_seconds);
                        }
                    }
                    OverlayContent::Gesture {
                        matched, failed, ..
                    } => {
                        let was_matched = matches!(
                            &last_rendered,
                            OverlayContent::Gesture {
                                matched: Some(_),
                                ..
                            }
                        );
                        let was_failed = matches!(
                            &last_rendered,
                            OverlayContent::Gesture { failed: true, .. }
                        );
                        if matched.is_some() && !was_matched {
                            bloom_sp = Spring::new(0.0);
                            bloom_sp.vel = 4.2;
                        } else if *failed && !was_failed {
                            shake_sp = Spring::new(0.0);
                            shake_sp.vel = 220.0;
                        }
                    }
                    _ => {}
                }
            }
            last_rendered = req.content.clone();
            if prefs.animations {
                enter_sp.step(1.0, 680.0, 44.0, dt);
            } else {
                enter_sp.pos = (enter_sp.pos + dt / 0.08).min(1.0);
                enter_sp.vel = 0.0;
            }
        } else if prefs.animations {
            enter_sp.step(0.0, 760.0, 48.0, dt);
        } else {
            enter_sp.pos = (enter_sp.pos - dt / 0.08).max(0.0);
            enter_sp.vel = 0.0;
        }

        let mut animating = !enter_sp.settled(if target_visible { 1.0 } else { 0.0 });
        match &last_rendered {
            OverlayContent::TopDock { selected, .. } => {
                if prefs.animations {
                    lens_sp.step(*selected as f32, 380.0, 28.0, dt);
                    animating |= !lens_sp.settled(*selected as f32);
                } else {
                    lens_sp = Spring::new(*selected as f32);
                }
            }
            OverlayContent::Roulette { selected, pointer_angle, .. } => {
                // Silky fast cross-fade between adjacent wedges (~50ms fade)
                let fade = 1.0 - (-28.0 * dt).exp();
                for i in 0..12 {
                    let target = if *selected == Some(i) { 1.0 } else { 0.0 };
                    let diff = target - roulette_weights[i];
                    if diff.abs() > 0.008 {
                        roulette_weights[i] += diff * fade;
                        animating = true;
                    } else {
                        roulette_weights[i] = target;
                    }
                }
                match (smooth_ptr_angle, *pointer_angle) {
                    (Some(cur), Some(tgt)) => {
                        let diff = circular_angle_diff(cur, tgt);
                        if diff.abs() > 0.004 {
                            smooth_ptr_angle = Some(cur + diff * (1.0 - (-42.0 * dt).exp()));
                            animating = true;
                        } else {
                            smooth_ptr_angle = Some(tgt);
                        }
                    }
                    (_, tgt) => {
                        smooth_ptr_angle = tgt;
                    }
                }
            }
            OverlayContent::Level { value, .. } => {
                if prefs.animations {
                    level_sp.step(*value, 340.0, 32.0, dt);
                    animating |= !level_sp.settled(*value);
                } else {
                    level_sp = Spring::new(*value);
                }
            }
            OverlayContent::Seek { .. } => {
                if prefs.animations {
                    seek_bump_sp.step(0.0, 500.0, 24.0, dt);
                    animating |= !seek_bump_sp.settled(0.0);
                }
            }
            OverlayContent::Gesture { matched, .. } => {
                if prefs.animations {
                    let bt = if matched.is_some() { 1.0 } else { 0.0 };
                    bloom_sp.step(bt, 360.0, 24.0, dt);
                    shake_sp.step(0.0, 680.0, 18.0, dt);
                    animating |= !bloom_sp.settled(bt) || !shake_sp.settled(0.0);
                }
            }
            _ => {}
        }

        // Independent Toast animation state.
        let mut toast_seq_changed = false;
        if let Some(tr) = &toast_req {
            if tr.seq != last_toast_seq {
                last_toast_seq = tr.seq;
                toast_seq_changed = true;
                toast_backdrop.invalidate();
                toast_pop_sp = Spring::new(0.4);
                active_toast = Some(tr.clone());
            }
            if prefs.animations {
                toast_enter_sp.step(1.0, 420.0, 31.0, dt);
                toast_pop_sp.step(1.0, 460.0, 26.0, dt);
            } else {
                toast_enter_sp.pos = (toast_enter_sp.pos + dt / 0.10).min(1.0);
                toast_pop_sp = Spring::new(1.0);
            }
        } else if prefs.animations {
            toast_enter_sp.step(0.0, 520.0, 42.0, dt);
        } else {
            toast_enter_sp.pos = (toast_enter_sp.pos - dt / 0.10).max(0.0);
        }
        let toast_animating = !toast_enter_sp.settled(if toast_req.is_some() { 1.0 } else { 0.0 })
            || (toast_req.is_some() && !toast_pop_sp.settled(1.0));

        let (mx, my, mw, mh) = crate::input::active_monitor_rect();
        let scale = win_theme::monitor_scale(mx, my, mw, mh);

        let mut did_work = false;
        if enter_sp.pos > 0.005 && !matches!(last_rendered, OverlayContent::Hidden) {
            if seq_changed || animating || !visible {
                did_work = true;
                let anim = RenderAnim {
                    enter: enter_sp.pos,
                    lens_pos: lens_sp.pos,
                    lens_vel: lens_sp.vel,
                    level_pos: level_sp.pos,
                    level_vel: level_sp.vel,
                    seek_bump: seek_bump_sp.pos,
                    gesture_bloom: bloom_sp.pos,
                    gesture_shake: shake_sp.pos,
                    roulette_weights,
                    pointer_angle: smooth_ptr_angle,
                };
                unsafe {
                    render_frame(
                        hwnd,
                        &last_rendered,
                        req.opacity,
                        prefs,
                        req.style,
                        &anim,
                        scale,
                        can_capture_backdrop,
                        &mut out_surface,
                        &mut text_scratch,
                        &mut backdrop,
                        &mut roulette_cache,
                        &mut hw_cache,
                    );
                    if !visible {
                        ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                        SetWindowPos(
                            hwnd,
                            HWND_TOPMOST,
                            0,
                            0,
                            0,
                            0,
                            SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
                        );
                        visible = true;
                    }
                }
            }
        } else if visible {
            unsafe { ShowWindow(hwnd, SW_HIDE) };
            visible = false;
            last_rendered = OverlayContent::Hidden;
            backdrop.invalidate();
        }

        if toast_hwnd != 0 && toast_enter_sp.pos > 0.005 {
            if let Some(tr) = &active_toast {
                if toast_seq_changed || toast_animating || !toast_visible {
                    did_work = true;
                    unsafe {
                        render_toast_frame(
                            toast_hwnd,
                            tr,
                            req.opacity,
                            prefs,
                            req.style,
                            toast_enter_sp.pos,
                            toast_pop_sp.pos,
                            scale,
                            toast_can_blur,
                            &mut toast_surface,
                            &mut text_scratch,
                            &mut toast_backdrop,
                        );
                        if !toast_visible {
                            ShowWindow(toast_hwnd, SW_SHOWNOACTIVATE);
                            SetWindowPos(
                                toast_hwnd,
                                HWND_TOPMOST,
                                0,
                                0,
                                0,
                                0,
                                SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
                            );
                            toast_visible = true;
                        }
                    }
                }
            }
        } else if toast_visible && toast_hwnd != 0 {
            unsafe { ShowWindow(toast_hwnd, SW_HIDE) };
            toast_visible = false;
            active_toast = None;
            toast_backdrop.invalidate();
        }

        if !did_work && !animating && !toast_animating {
            let guard = pair.0.lock().unwrap();
            if guard.req.seq == last_seq
                && guard.toast.as_ref().map(|t| t.seq).unwrap_or(u64::MAX) == last_toast_seq
            {
                let mut wait_opt = guard.req.expires_at;
                if let Some(t) = &guard.toast {
                    wait_opt = Some(match wait_opt {
                        Some(a) => a.min(t.expires_at),
                        None => t.expires_at,
                    });
                }
                if let Some(exp) = wait_opt {
                    let wait = exp.saturating_duration_since(Instant::now());
                    if !wait.is_zero() {
                        let _ = pair.1.wait_timeout(guard, wait);
                    }
                } else {
                    drop(pair.1.wait(guard));
                }
                last_tick = Instant::now();
            }
            continue;
        }

        let elapsed = frame_start.elapsed();
        let budget = if matches!(last_rendered, OverlayContent::Roulette { .. }) {
            Duration::from_micros(8_333)
        } else {
            Duration::from_micros(16_666)
        };
        if elapsed < budget {
            thread::sleep((budget - elapsed).max(Duration::from_millis(1)));
        }
    }
}

fn same_kind(a: &OverlayContent, b: &OverlayContent) -> bool {
    matches!(
        (a, b),
        (OverlayContent::Hidden, OverlayContent::Hidden)
            | (OverlayContent::TopDock { .. }, OverlayContent::TopDock { .. })
            | (OverlayContent::Roulette { .. }, OverlayContent::Roulette { .. })
            | (
                OverlayContent::Level {
                    brightness: true, ..
                },
                OverlayContent::Level {
                    brightness: true, ..
                }
            )
            | (
                OverlayContent::Level {
                    brightness: false, ..
                },
                OverlayContent::Level {
                    brightness: false, ..
                }
            )
            | (OverlayContent::Seek { .. }, OverlayContent::Seek { .. })
            | (OverlayContent::Gesture { .. }, OverlayContent::Gesture { .. })
            | (OverlayContent::Handwriting { .. }, OverlayContent::Handwriting { .. })
            | (OverlayContent::ProfileBadge { .. }, OverlayContent::ProfileBadge { .. })
            | (OverlayContent::Toast { .. }, OverlayContent::Toast { .. })
    )
}
