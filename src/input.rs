use std::{
    cell::RefCell,
    collections::HashMap,
    ffi::c_void,
    mem::{size_of, zeroed},
    ptr::{null, null_mut},
    sync::{
        atomic::{AtomicBool, AtomicIsize, Ordering},
        mpsc, OnceLock,
    },
    thread,
    time::Instant,
};

type Handle = isize;

#[repr(C)]
struct Header {
    kind: u32,
    size: u32,
    device: Handle,
    wparam: usize,
}
#[repr(C)]
struct Registration {
    page: u16,
    usage: u16,
    flags: u32,
    target: Handle,
}
#[repr(C)]
struct WndClass {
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
struct KbdLlHookStruct {
    vk_code: u32,
    scan_code: u32,
    flags: u32,
    time: u32,
    extra_info: usize,
}
#[repr(C)]
pub struct PointI {
    pub x: i32,
    pub y: i32,
}
#[repr(C)]
pub struct RectI {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}
#[repr(C)]
struct MonitorInfo {
    cb_size: u32,
    rc_monitor: RectI,
    rc_work: RectI,
    dw_flags: u32,
}

#[link(name = "user32")]
extern "system" {
    fn RegisterClassW(c: *const WndClass) -> u16;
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
    fn GetMessageW(msg: *mut Msg, hwnd: Handle, min: u32, max: u32) -> i32;
    fn TranslateMessage(msg: *const Msg) -> i32;
    fn DispatchMessageW(msg: *const Msg) -> isize;
    fn RegisterRawInputDevices(dev: *const Registration, n: u32, size: u32) -> i32;
    fn GetRawInputData(
        input: Handle,
        cmd: u32,
        data: *mut c_void,
        size: *mut u32,
        header: u32,
    ) -> u32;
    fn GetRawInputDeviceInfoW(dev: Handle, cmd: u32, data: *mut c_void, size: *mut u32) -> u32;
    fn GetAsyncKeyState(key: i32) -> i16;
    fn SetWindowsHookExW(
        id_hook: i32,
        lpfn: unsafe extern "system" fn(i32, usize, isize) -> isize,
        hmod: Handle,
        dw_thread_id: u32,
    ) -> Handle;
    fn CallNextHookEx(hhk: Handle, n_code: i32, w: usize, l: isize) -> isize;
    fn UnhookWindowsHookEx(hhk: Handle) -> i32;
    fn CreatePopupMenu() -> Handle;
    fn AppendMenuW(menu: Handle, flags: u32, id: usize, text: *const u16) -> i32;
    fn GetCursorPos(point: *mut PointI) -> i32;
    fn SetForegroundWindow(hwnd: Handle) -> i32;
    fn TrackPopupMenu(
        menu: Handle,
        flags: u32,
        x: i32,
        y: i32,
        reserved: i32,
        hwnd: Handle,
        rect: *const c_void,
    ) -> i32;
    fn DestroyMenu(menu: Handle) -> i32;
    fn FindWindowW(class: *const u16, title: *const u16) -> Handle;
    fn ShowWindow(hwnd: Handle, command: i32) -> i32;
    fn LoadIconW(instance: Handle, name: *const u16) -> Handle;
    fn MonitorFromPoint(pt: PointI, flags: u32) -> Handle;
    fn GetMonitorInfoW(hmonitor: Handle, lpmi: *mut MonitorInfo) -> i32;
    fn GetSystemMetrics(i: i32) -> i32;
    fn PostMessageW(hwnd: Handle, msg: u32, w: usize, l: isize) -> i32;
}
#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(name: *const u16) -> Handle;
    fn GetCurrentThread() -> Handle;
    fn SetThreadPriority(thread: Handle, priority: i32) -> i32;
}
#[link(name = "hid")]
extern "system" {
    fn HidP_GetCaps(data: *const c_void, caps: *mut c_void) -> i32;
    fn HidP_GetValueCaps(kind: i32, caps: *mut c_void, n: *mut u16, data: *const c_void) -> i32;
    fn HidP_GetUsageValue(
        kind: i32,
        page: u16,
        link: u16,
        usage: u16,
        value: *mut u32,
        data: *const c_void,
        report: *const u8,
        len: u32,
    ) -> i32;
    fn HidP_GetUsages(
        kind: i32,
        page: u16,
        link: u16,
        usages: *mut u16,
        n: *mut u32,
        data: *const c_void,
        report: *const u8,
        len: u32,
    ) -> i32;
}

const WM_INPUT: u32 = 0x00FF;
const WM_POWERBROADCAST: u32 = 0x0218;
const WM_DEVICECHANGE: u32 = 0x0219;
const WM_TRAY: u32 = 0x8001;
const WM_REREGISTER: u32 = 0x8002;
const WH_KEYBOARD_LL: i32 = 13;
const WM_KEYDOWN: usize = 0x0100;
const WM_KEYUP: usize = 0x0101;
const WM_SYSKEYDOWN: usize = 0x0104;
const WM_SYSKEYUP: usize = 0x0105;
const VK_SHIFT: u32 = 0x10;
const VK_MENU: u32 = 0x12;
const VK_ESCAPE: u32 = 0x1B;
const VK_LSHIFT: u32 = 0xA0;
const VK_RSHIFT: u32 = 0xA1;
const VK_LMENU: u32 = 0xA4;
const VK_RMENU: u32 = 0xA5;
const OK: i32 = 0x110000;
const THREAD_PRIORITY_ABOVE_NORMAL: i32 = 1;

#[derive(Clone, Copy, Debug)]
pub struct DeviceBounds {
    pub x_min: i32,
    pub x_max: i32,
    pub y_min: i32,
    pub y_max: i32,
}

#[derive(Clone, Copy, Debug)]
pub struct Contact {
    pub x: i32,
    pub y: i32,
    pub id: u32,
    pub count: u32,
    pub down: bool,
    pub time: Instant,
    pub alt: bool,
    pub shift: bool,
}

#[derive(Clone, Copy, Debug)]
pub enum RawEvent {
    Touch(Contact),
    Modifier {
        alt: bool,
        shift: bool,
        esc: bool,
    },
    DeviceBounds(DeviceBounds),
    Reset,
}

struct Device {
    data: Vec<u64>,
    link: u16,
    report: u8,
}

unsafe fn word(p: *const u8, offset: usize) -> u16 {
    std::ptr::read_unaligned(p.add(offset) as *const u16)
}

unsafe fn dword(p: *const u8, offset: usize) -> i32 {
    std::ptr::read_unaligned(p.add(offset) as *const i32)
}

impl Device {
    unsafe fn open(h: Handle) -> Option<(Self, Option<DeviceBounds>)> {
        let mut n = 0u32;
        if GetRawInputDeviceInfoW(h, 0x2000_0005, null_mut(), &mut n) == u32::MAX || n == 0 {
            return None;
        }
        let mut data = vec![0u64; (n as usize + 7) / 8];
        if GetRawInputDeviceInfoW(h, 0x2000_0005, data.as_mut_ptr() as _, &mut n) == u32::MAX {
            return None;
        }
        let d = data.as_ptr() as *const c_void;
        let mut caps = [0u16; 32];
        // Usage = 5 (Touch Pad), UsagePage = 13 (Digitizer)
        if HidP_GetCaps(d, caps.as_mut_ptr() as _) != OK || caps[0] != 5 || caps[1] != 13 {
            return None;
        }
        let mut count = caps[24];
        if count == 0 {
            return None;
        }
        let mut vals = vec![[0u64; 9]; count as usize];
        if HidP_GetValueCaps(0, vals.as_mut_ptr() as _, &mut count, d) != OK {
            return None;
        }
        let mut xy = None;
        let mut y = None;
        let mut id = None;
        let mut contacts = false;
        let mut x_bounds: Option<(i32, i32)> = None;
        let mut y_bounds: Option<(i32, i32)> = None;

        for v in vals.iter().take(count as usize) {
            let p = v.as_ptr() as *const u8;
            if *p.add(12) != 0 {
                continue;
            }
            let page = word(p, 0);
            let usage = word(p, 56);
            let link = word(p, 6);
            let report = *p.add(2);
            // HIDP_VALUE_CAPS offsets on x64 Windows: LogicalMin = 36, LogicalMax = 40
            let lmin = dword(p, 36);
            let lmax = dword(p, 40);
            match (page, usage) {
                (1, 0x30) => {
                    xy = Some((link, report));
                    if lmax > lmin && lmax <= 65535 {
                        x_bounds = Some((lmin, lmax));
                    }
                }
                (1, 0x31) => {
                    y = Some((link, report));
                    if lmax > lmin && lmax <= 65535 {
                        y_bounds = Some((lmin, lmax));
                    }
                }
                (13, 0x51) => id = Some((link, report)),
                (13, 0x54) => contacts = true,
                _ => (),
            }
        }
        let (link, report) = xy?;
        if y? != (link, report) || id? != (link, report) || !contacts {
            return None;
        }
        let bounds = match (x_bounds, y_bounds) {
            (Some((x_min, x_max)), Some((y_min, y_max))) => Some(DeviceBounds {
                x_min,
                x_max,
                y_min,
                y_max,
            }),
            _ => None,
        };
        Some((Self { data, link, report }, bounds))
    }

    unsafe fn decode(&self, r: *const u8, len: u32) -> Option<Contact> {
        if len == 0 || *r != self.report {
            return None;
        }
        let d = self.data.as_ptr() as *const c_void;
        let read = |page, link, usage| {
            let mut v = 0u32;
            if HidP_GetUsageValue(0, page, link, usage, &mut v, d, r, len) == OK {
                Some(v)
            } else {
                None
            }
        };
        let x = read(1, self.link, 0x30)?;
        let y = read(1, self.link, 0x31)?;
        let id = read(13, self.link, 0x51)?;
        let count = read(13, 0, 0x54)?;
        let mut usages = [0u16; 32];
        let mut n = 32u32;
        if HidP_GetUsages(0, 13, self.link, usages.as_mut_ptr(), &mut n, d, r, len) != OK {
            return None;
        }
        Some(Contact {
            x: x as i32,
            y: y as i32,
            id,
            count,
            down: usages[..n as usize].contains(&0x42),
            time: Instant::now(),
            alt: GetAsyncKeyState(0x12) < 0,
            shift: GetAsyncKeyState(0x10) < 0,
        })
    }
}

static SEND: OnceLock<mpsc::SyncSender<RawEvent>> = OnceLock::new();
static WAKE: OnceLock<eframe::egui::Context> = OnceLock::new();
static TRAY: OnceLock<Handle> = OnceLock::new();
static INPUT_HWND: AtomicIsize = AtomicIsize::new(0);
static ROOT_WINDOW: AtomicIsize = AtomicIsize::new(0);
static SHOW: AtomicBool = AtomicBool::new(false);
static EXIT: AtomicBool = AtomicBool::new(false);
static LAST_ALT: AtomicBool = AtomicBool::new(false);
static LAST_SHIFT: AtomicBool = AtomicBool::new(false);
static MUTEX_HOLD: AtomicIsize = AtomicIsize::new(0);
static HOOK_OK: AtomicBool = AtomicBool::new(false);
static RAW_OK: AtomicBool = AtomicBool::new(false);

pub fn set_root_window(hwnd: isize) {
    ROOT_WINDOW.store(hwnd, Ordering::Release);
}
pub fn take_exit() -> bool {
    EXIT.swap(false, Ordering::AcqRel)
}
pub fn take_show() -> bool {
    SHOW.swap(false, Ordering::AcqRel)
}
pub fn set_context(ctx: eframe::egui::Context) {
    let _ = WAKE.set(ctx);
}
pub fn wake_ui() {
    if let Some(ctx) = WAKE.get() {
        ctx.request_repaint();
    }
}
pub fn hook_active() -> bool {
    HOOK_OK.load(Ordering::Acquire)
}
pub fn raw_active() -> bool {
    RAW_OK.load(Ordering::Acquire)
}
pub fn request_reregister() {
    let hwnd = INPUT_HWND.load(Ordering::Acquire);
    if hwnd != 0 {
        unsafe {
            PostMessageW(hwnd, WM_REREGISTER, 0, 0);
        }
    }
}

thread_local! {
    static DEVICES: RefCell<HashMap<Handle, Device>> = RefCell::new(HashMap::new());
    static RAW_BUF: RefCell<Vec<u64>> = RefCell::new(Vec::with_capacity(64));
}

unsafe fn register_raw(hwnd: Handle) -> bool {
    let r = Registration {
        page: 13,
        usage: 5,
        flags: 0x100, // RIDEV_INPUTSINK — always receive even when unfocused/in tray
        target: hwnd,
    };
    let ok = RegisterRawInputDevices(&r, 1, size_of::<Registration>() as u32) != 0;
    RAW_OK.store(ok, Ordering::Release);
    ok
}

// Ultra-fast (<1 us) non-blocking keyboard hook that only observes Alt, Shift, and Esc
// so the engine wakes the instant Alt is pressed/released (zero polling, 0% idle CPU).
unsafe extern "system" fn kb_hook(code: i32, wparam: usize, lparam: isize) -> isize {
    if code >= 0 && lparam != 0 {
        let info = &*(lparam as *const KbdLlHookStruct);
        let vk = info.vk_code;
        if matches!(
            vk,
            VK_MENU | VK_LMENU | VK_RMENU | VK_SHIFT | VK_LSHIFT | VK_RSHIFT | VK_ESCAPE
        ) {
            let is_down = matches!(wparam, WM_KEYDOWN | WM_SYSKEYDOWN);
            let is_up = matches!(wparam, WM_KEYUP | WM_SYSKEYUP);
            if is_down || is_up {
                let is_alt_key = matches!(vk, VK_MENU | VK_LMENU | VK_RMENU);
                let is_shift_key = matches!(vk, VK_SHIFT | VK_LSHIFT | VK_RSHIFT);
                let esc = vk == VK_ESCAPE && is_down;

                let alt = if is_alt_key {
                    is_down || (GetAsyncKeyState(0x12) < 0 && !is_up)
                } else {
                    GetAsyncKeyState(0x12) < 0
                };
                let shift = if is_shift_key {
                    is_down || (GetAsyncKeyState(0x10) < 0 && !is_up)
                } else {
                    GetAsyncKeyState(0x10) < 0
                };

                let prev_alt = LAST_ALT.swap(alt, Ordering::AcqRel);
                let prev_shift = LAST_SHIFT.swap(shift, Ordering::AcqRel);
                if esc || alt != prev_alt || shift != prev_shift {
                    if let Some(tx) = SEND.get() {
                        let _ = tx.try_send(RawEvent::Modifier { alt, shift, esc });
                    }
                }
            }
        }
    }
    CallNextHookEx(0, code, wparam, lparam)
}

unsafe extern "system" fn wnd(hwnd: Handle, msg: u32, w: usize, l: isize) -> isize {
    match msg {
        WM_TRAY => {
            if l as u32 == 0x205 {
                let menu = CreatePopupMenu();
                if menu != 0 {
                    AppendMenuW(menu, 0, 1, wide("Open FluxPad").as_ptr());
                    AppendMenuW(menu, 0, 2, wide("Exit FluxPad").as_ptr());
                    let mut p = PointI { x: 0, y: 0 };
                    GetCursorPos(&mut p);
                    SetForegroundWindow(hwnd);
                    let choice = TrackPopupMenu(menu, 0x100 | 0x80, p.x, p.y, 0, hwnd, null());
                    DestroyMenu(menu);
                    if choice == 1 {
                        SHOW.store(true, Ordering::Release);
                        restore_window();
                        wake_ui();
                    }
                    if choice == 2 {
                        EXIT.store(true, Ordering::Release);
                        wake_ui();
                    }
                }
                return 0;
            }
            if matches!(l as u32, 0x202 | 0x203) {
                SHOW.store(true, Ordering::Release);
                restore_window();
                wake_ui();
                return 0;
            }
        }
        WM_POWERBROADCAST | WM_DEVICECHANGE | WM_REREGISTER => {
            // Laptop wake from sleep/hibernate or touchpad driver reset:
            // flush stale HID handles, re-register Raw Input, and reset engine track state.
            DEVICES.with(|cache| cache.borrow_mut().clear());
            register_raw(hwnd);
            if let Some(tx) = SEND.get() {
                let _ = tx.try_send(RawEvent::Reset);
            }
            return 0;
        }
        WM_INPUT => {
            let hs = size_of::<Header>() as u32;
            RAW_BUF.with(|buf_cell| {
                let mut buf = buf_cell.borrow_mut();
                if buf.len() < 64 {
                    buf.resize(64, 0);
                }
                let mut n = (buf.len() * 8) as u32;
                let mut res = GetRawInputData(l, 0x1000_0003, buf.as_mut_ptr() as _, &mut n, hs);
                if res == u32::MAX {
                    let mut needed = 0u32;
                    if GetRawInputData(l, 0x1000_0003, null_mut(), &mut needed, hs) == u32::MAX
                        || needed < hs + 8
                    {
                        return;
                    }
                    buf.resize((needed as usize + 7) / 8, 0);
                    n = needed;
                    res = GetRawInputData(l, 0x1000_0003, buf.as_mut_ptr() as _, &mut n, hs);
                }
                if res == u32::MAX || res < hs + 8 {
                    return;
                }
                let head = &*(buf.as_ptr() as *const Header);
                if head.kind != 2 {
                    return;
                }
                let p = (buf.as_ptr() as *const u8).add(hs as usize);
                let stride = std::ptr::read_unaligned(p as *const u32);
                let count = std::ptr::read_unaligned(p.add(4) as *const u32);
                if stride == 0 || (stride as u64) * (count as u64) > (res - hs - 8) as u64 {
                    return;
                }
                DEVICES.with(|cache| {
                    let mut cache = cache.borrow_mut();
                    if !cache.contains_key(&head.device) {
                        if let Some((d, bounds)) = Device::open(head.device) {
                            cache.insert(head.device, d);
                            if let (Some(b), Some(tx)) = (bounds, SEND.get()) {
                                let _ = tx.try_send(RawEvent::DeviceBounds(b));
                            }
                        }
                    }
                    if let Some(d) = cache.get(&head.device) {
                        for i in 0..count {
                            if let Some(s) = d.decode(p.add(8 + (i * stride) as usize), stride) {
                                LAST_ALT.store(s.alt, Ordering::Release);
                                LAST_SHIFT.store(s.shift, Ordering::Release);
                                if let Some(tx) = SEND.get() {
                                    let _ = tx.try_send(RawEvent::Touch(s));
                                }
                            }
                        }
                    }
                });
            });
        }
        _ => (),
    }
    DefWindowProcW(hwnd, msg, w, l)
}

pub fn restore_window() {
    unsafe {
        let mut hwnd = ROOT_WINDOW.load(Ordering::Acquire);
        if hwnd == 0 {
            hwnd = FindWindowW(null(), wide("FluxPad").as_ptr());
        }
        if hwnd != 0 {
            ShowWindow(hwnd, 9);
            SetForegroundWindow(hwnd);
        }
    }
}

pub fn single_instance() -> bool {
    #[link(name = "kernel32")]
    extern "system" {
        fn CreateMutexW(attributes: *const c_void, owner: i32, name: *const u16) -> Handle;
        fn GetLastError() -> u32;
        fn CloseHandle(handle: Handle) -> i32;
        fn CreateEventW(
            attributes: *const c_void,
            manual: i32,
            initial: i32,
            name: *const u16,
        ) -> Handle;
        fn SetEvent(event: Handle) -> i32;
        fn WaitForSingleObject(handle: Handle, timeout: u32) -> u32;
    }
    unsafe {
        let handle = CreateMutexW(null(), 0, wide(r"Local\FluxPadDesktopInstance").as_ptr());
        if handle == 0 {
            return true;
        }
        if GetLastError() == 183 {
            CloseHandle(handle);
            if !std::env::args().any(|a| a == "--tray") {
                let event = CreateEventW(null(), 0, 0, wide(r"Local\FluxPadShowWindow").as_ptr());
                if event != 0 {
                    SetEvent(event);
                    CloseHandle(event);
                }
            }
            return false;
        }
        MUTEX_HOLD.store(handle, Ordering::Release);
        let event = CreateEventW(null(), 0, 0, wide(r"Local\FluxPadShowWindow").as_ptr());
        if event != 0 {
            thread::Builder::new()
                .name("fluxpad-ipc".into())
                .spawn(move || {
                    while WaitForSingleObject(event, u32::MAX) == 0 {
                        SHOW.store(true, Ordering::Release);
                        restore_window();
                        wake_ui();
                    }
                    CloseHandle(event);
                })
                .ok();
        }
        true
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

pub fn start() -> Result<mpsc::Receiver<RawEvent>, String> {
    let (tx, rx) = mpsc::sync_channel(512);
    SEND.set(tx).map_err(|_| "Input already started")?;
    let (ready, wait) = mpsc::channel();
    thread::Builder::new()
        .name("fluxpad-input".into())
        .spawn(move || unsafe {
            // Keep Raw Input + Alt watcher snappy even under heavy system load.
            SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_ABOVE_NORMAL);

            let name = wide("FluxPadRaw");
            let instance = GetModuleHandleW(null());
            let class = WndClass {
                style: 0,
                proc: Some(wnd),
                cls_extra: 0,
                wnd_extra: 0,
                instance,
                icon: 0,
                cursor: 0,
                background: 0,
                menu: null(),
                name: name.as_ptr(),
            };
            if RegisterClassW(&class) == 0 {
                let _ = ready.send(Err("RegisterClass failed".to_string()));
                return;
            }
            let hwnd = CreateWindowExW(
                0,
                name.as_ptr(),
                name.as_ptr(),
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                instance,
                null(),
            );
            if hwnd == 0 {
                let _ = ready.send(Err("CreateWindow failed".to_string()));
                return;
            }
            INPUT_HWND.store(hwnd, Ordering::Release);
            if !register_raw(hwnd) {
                let _ = ready.send(Err("Raw Input registration failed".to_string()));
                return;
            }
            let hook = SetWindowsHookExW(WH_KEYBOARD_LL, kb_hook, instance, 0);
            HOOK_OK.store(hook != 0, Ordering::Release);
            add_tray(hwnd);
            let _ = ready.send(Ok(()));

            let mut msg: Msg = zeroed();
            while GetMessageW(&mut msg, 0, 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            if hook != 0 {
                UnhookWindowsHookEx(hook);
            }
        })
        .map_err(|e| e.to_string())?;
    wait.recv().map_err(|e| e.to_string())??;
    Ok(rx)
}

pub fn held(key: i32) -> bool {
    unsafe { GetAsyncKeyState(key) < 0 }
}

/// Returns the work area (x, y, width, height) in physical pixels of the monitor under the cursor.
pub fn active_monitor_rect() -> (i32, i32, i32, i32) {
    unsafe {
        let mut pt = PointI { x: 0, y: 0 };
        GetCursorPos(&mut pt);
        let mon = MonitorFromPoint(pt, 2); // MONITOR_DEFAULTTONEAREST
        if mon != 0 {
            let mut mi: MonitorInfo = zeroed();
            mi.cb_size = size_of::<MonitorInfo>() as u32;
            if GetMonitorInfoW(mon, &mut mi) != 0 {
                let r = mi.rc_work;
                return (r.left, r.top, r.right - r.left, r.bottom - r.top);
            }
        }
        (0, 0, GetSystemMetrics(0), GetSystemMetrics(1))
    }
}

#[repr(C)]
struct NotifyIcon {
    size: u32,
    hwnd: Handle,
    id: u32,
    flags: u32,
    callback: u32,
    icon: Handle,
    tip: [u16; 128],
    state: u32,
    state_mask: u32,
    info: [u16; 256],
    version: u32,
    title: [u16; 64],
    info_flags: u32,
    guid: [u8; 16],
    balloon: Handle,
}
#[link(name = "shell32")]
extern "system" {
    fn Shell_NotifyIconW(op: u32, data: *const NotifyIcon) -> i32;
}

unsafe fn add_tray(hwnd: Handle) {
    let mut n: NotifyIcon = zeroed();
    n.size = size_of::<NotifyIcon>() as u32;
    n.hwnd = hwnd;
    n.id = 1;
    n.flags = 1 | 2 | 4; // NIF_MESSAGE | NIF_ICON | NIF_TIP
    n.callback = WM_TRAY;
    let custom = crate::icon::create_tray_hicon(32);
    n.icon = if custom != 0 {
        custom
    } else {
        LoadIconW(0, 32512usize as *const u16)
    };
    for (i, c) in "FluxPad — Always awake (click to open)"
        .encode_utf16()
        .take(127)
        .enumerate()
    {
        n.tip[i] = c;
    }
    if Shell_NotifyIconW(0, &n) != 0 {
        let _ = TRAY.set(hwnd);
    }
}

pub fn tray_ready() -> bool {
    TRAY.get().is_some()
}

pub fn remove_tray() {
    if let Some(hwnd) = TRAY.get() {
        unsafe {
            let mut n: NotifyIcon = zeroed();
            n.size = size_of::<NotifyIcon>() as u32;
            n.hwnd = *hwnd;
            n.id = 1;
            Shell_NotifyIconW(2, &n);
        }
    }
}
