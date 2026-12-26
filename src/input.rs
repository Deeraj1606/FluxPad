use std::{
    cell::RefCell,
    collections::{hash_map::DefaultHasher, HashMap},
    ffi::c_void,
    hash::{Hash, Hasher},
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

// ---------- Exact x64 Win32 & HID Structs (verified against Windows SDK 10.0.26100.0) ----------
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
#[derive(Clone, Copy)]
struct RawInputDeviceList {
    device: Handle,
    kind: u32,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct RidDeviceInfo {
    cb_size: u32,
    dw_type: u32,
    data: [u32; 6], // Largest union arm is RID_DEVICE_INFO_KEYBOARD (24 bytes) -> total 32 bytes
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct HidpCaps {
    usage: u16,
    usage_page: u16,
    input_report_byte_length: u16,
    output_report_byte_length: u16,
    feature_report_byte_length: u16,
    reserved: [u16; 17],
    number_link_collection_nodes: u16,
    number_input_button_caps: u16,
    number_input_value_caps: u16,
    number_input_data_indices: u16,
    number_output_button_caps: u16,
    number_output_value_caps: u16,
    number_output_data_indices: u16,
    number_feature_button_caps: u16,
    number_feature_value_caps: u16,
    number_feature_data_indices: u16,
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct HidpValueCaps {
    usage_page: u16,
    report_id: u8,
    is_alias: u8,
    bit_field: u16,
    link_collection: u16,
    link_usage: u16,
    link_usage_page: u16,
    is_range: u8,
    is_string_range: u8,
    is_designator_range: u8,
    is_absolute: u8,
    has_null: u8,
    reserved: u8,
    bit_size: u16,
    report_count: u16,
    reserved2: [u16; 5],
    units_exp: u32,
    units: u32,
    logical_min: i32,
    logical_max: i32,
    physical_min: i32,
    physical_max: i32,
    u0: u16, // Range.UsageMin or NotRange.Usage
    u1: u16, // Range.UsageMax or NotRange.Reserved1
    rest: [u16; 6],
}
impl HidpValueCaps {
    fn matches_usage(&self, target: u16) -> bool {
        if self.is_range != 0 {
            self.u0 <= target && target <= self.u1
        } else {
            self.u0 == target
        }
    }
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct HidpButtonCaps {
    usage_page: u16,
    report_id: u8,
    is_alias: u8,
    bit_field: u16,
    link_collection: u16,
    link_usage: u16,
    link_usage_page: u16,
    is_range: u8,
    is_string_range: u8,
    is_designator_range: u8,
    is_absolute: u8,
    report_count: u16,
    reserved2: u16,
    reserved: [u32; 9],
    u0: u16, // Range.UsageMin or NotRange.Usage
    u1: u16, // Range.UsageMax or NotRange.Reserved1
    rest: [u16; 6],
}
impl HidpButtonCaps {
    fn matches_usage(&self, target: u16) -> bool {
        if self.is_range != 0 {
            self.u0 <= target && target <= self.u1
        } else {
            self.u0 == target
        }
    }
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct HidpLinkCollectionNode {
    link_usage: u16,
    link_usage_page: u16,
    parent: u16,
    num_children: u16,
    next_sibling: u16,
    first_child: u16,
    flags: u32,
    user_context: usize,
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
    fn GetRawInputDeviceList(
        list: *mut RawInputDeviceList,
        num_devices: *mut u32,
        size: u32,
    ) -> u32;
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
    fn IsWindowVisible(hwnd: Handle) -> i32;
    fn GetWindowLongPtrW(hwnd: Handle, index: i32) -> isize;
    fn SetWindowLongPtrW(hwnd: Handle, index: i32, new_long: isize) -> isize;
    fn SetWindowPos(
        hwnd: Handle,
        after: Handle,
        x: i32,
        y: i32,
        cx: i32,
        cy: i32,
        flags: u32,
    ) -> i32;
    fn SetWinEventHook(
        event_min: u32,
        event_max: u32,
        hmod: Handle,
        proc: unsafe extern "system" fn(Handle, u32, Handle, i32, i32, u32, u32),
        id_process: u32,
        id_thread: u32,
        dw_flags: u32,
    ) -> Handle;
    fn UnhookWinEvent(hook: Handle) -> i32;
    fn LoadIconW(instance: Handle, name: *const u16) -> Handle;
    fn MonitorFromPoint(pt: PointI, flags: u32) -> Handle;
    fn GetMonitorInfoW(hmonitor: Handle, lpmi: *mut MonitorInfo) -> i32;
    fn GetSystemMetrics(i: i32) -> i32;
    fn PostMessageW(hwnd: Handle, msg: u32, w: usize, l: isize) -> i32;
    fn OpenClipboard(hwnd: Handle) -> i32;
    fn EmptyClipboard() -> i32;
    fn SetClipboardData(fmt: u32, mem: Handle) -> Handle;
    fn CloseClipboard() -> i32;
}
#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(name: *const u16) -> Handle;
    fn GetCurrentThread() -> Handle;
    fn SetThreadPriority(thread: Handle, priority: i32) -> i32;
    fn GlobalAlloc(flags: u32, bytes: usize) -> Handle;
    fn GlobalLock(mem: Handle) -> *mut u8;
    fn GlobalUnlock(mem: Handle) -> i32;
    fn GlobalFree(mem: Handle) -> Handle;
}
#[link(name = "hid")]
extern "system" {
    fn HidP_GetCaps(data: *const c_void, caps: *mut HidpCaps) -> i32;
    fn HidP_GetValueCaps(
        kind: i32,
        caps: *mut HidpValueCaps,
        n: *mut u16,
        data: *const c_void,
    ) -> i32;
    fn HidP_GetButtonCaps(
        kind: i32,
        caps: *mut HidpButtonCaps,
        n: *mut u16,
        data: *const c_void,
    ) -> i32;
    fn HidP_GetLinkCollectionNodes(
        nodes: *mut HidpLinkCollectionNode,
        n: *mut u32,
        data: *const c_void,
    ) -> i32;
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

const WM_INPUT_DEVICE_CHANGE: u32 = 0x00FE;
const WM_INPUT: u32 = 0x00FF;
const WM_POWERBROADCAST: u32 = 0x0218;
const WM_DEVICECHANGE: u32 = 0x0219;
const WM_TRAY: u32 = 0x8001;
const WM_REREGISTER: u32 = 0x8002;
const RIDEV_INPUTSINK: u32 = 0x0000_0100;
const RIDEV_DEVNOTIFY: u32 = 0x0000_2000;
const RIDI_PREPARSEDDATA: u32 = 0x2000_0005;
const RIDI_DEVICENAME: u32 = 0x2000_0007;
const RIDI_DEVICEINFO: u32 = 0x2000_000B;
const RIM_TYPEHID: u32 = 2;
const HIDP_INPUT: i32 = 0;
const HIDP_STATUS_SUCCESS: i32 = 0x0011_0000;
const WH_KEYBOARD_LL: i32 = 13;
const WH_MOUSE_LL: i32 = 14;
const WM_MOUSEMOVE: usize = 0x0200;
const WM_KEYDOWN: usize = 0x0100;
const WM_KEYUP: usize = 0x0101;
const WM_SYSKEYDOWN: usize = 0x0104;
const WM_SYSKEYUP: usize = 0x0105;
const VK_SHIFT: u32 = 0x10;
const VK_CONTROL: u32 = 0x11;
const VK_MENU: u32 = 0x12;
const VK_ESCAPE: u32 = 0x1B;
const VK_LSHIFT: u32 = 0xA0;
const VK_RSHIFT: u32 = 0xA1;
const VK_LCONTROL: u32 = 0xA2;
const VK_RCONTROL: u32 = 0xA3;
const VK_LMENU: u32 = 0xA4;
const VK_RMENU: u32 = 0xA5;
const GWL_EXSTYLE: i32 = -20;
const WS_EX_APPWINDOW: isize = 0x0004_0000;
const WS_EX_TOOLWINDOW: isize = 0x0000_0080;
const SWP_NOSIZE: u32 = 0x0001;
const SWP_NOMOVE: u32 = 0x0002;
const SWP_NOZORDER: u32 = 0x0004;
const SWP_NOACTIVATE: u32 = 0x0010;
const SWP_FRAMECHANGED: u32 = 0x0020;
const SW_HIDE: i32 = 0;
const SW_RESTORE: i32 = 9;
const EVENT_SYSTEM_FOREGROUND: u32 = 0x0003;
const EVENT_OBJECT_NAMECHANGE: u32 = 0x800C;
const WINEVENT_OUTOFCONTEXT: u32 = 0x0000;
const THREAD_PRIORITY_ABOVE_NORMAL: i32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeviceBounds {
    pub x_min: i32,
    pub x_max: i32,
    pub y_min: i32,
    pub y_max: i32,
}

impl DeviceBounds {
    pub fn valid(self) -> bool {
        self.x_max > self.x_min && self.y_max > self.y_min
    }
}

#[derive(Clone, Debug)]
pub struct DeviceSummary {
    pub id: u64,
    pub label: String,
    pub vid: u16,
    pub pid: u16,
    pub usage_page: u16,
    pub usage: u16,
    pub mode: String,
    pub slots: usize,
    pub report_ids: Vec<u8>,
    pub bounds: Option<DeviceBounds>,
    pub physical_mm: Option<(f32, f32)>,
    pub supported: bool,
    pub note: String,
    pub path: String,
}

#[derive(Clone, Copy, Debug)]
pub struct Contact {
    pub device_id: u64,
    pub x: i32,
    pub y: i32,
    pub id: u32,
    pub count: u32,
    pub down: bool,
    pub bounds: Option<DeviceBounds>,
    pub time: Instant,
    pub alt: bool,
    pub shift: bool,
    pub ctrl: bool,
}

#[derive(Clone, Debug)]
pub enum RawEvent {
    Touch(Contact),
    Modifier {
        alt: bool,
        shift: bool,
        ctrl: bool,
        esc: bool,
    },
    ForegroundChanged(crate::win_actions::ForegroundInfo),
    ResolvePageKey(crate::resolve::ResolvePage),
    DeviceBounds {
        device_id: u64,
        bounds: DeviceBounds,
    },
    DevicesChanged(Vec<DeviceSummary>),
    Reset,
}

#[derive(Clone, Copy, Debug)]
struct ContactSlot {
    report_id: u8,
    x_link: u16,
    y_link: u16,
    x_page: u16,
    y_page: u16,
    x_bits: u16,
    y_bits: u16,
    x_lmin: i32,
    y_lmin: i32,
    id_link: Option<u16>,
    tip_link: Option<u16>,
    tip_usage: u16,
    count_link: Option<u16>,
}

struct Device {
    id: u64,
    data: Vec<u64>,
    slots: Vec<ContactSlot>,
    bounds: Option<DeviceBounds>,
    expected_contacts: u32,
    seen_in_frame: u32,
}

fn hash_str(s: &str) -> u64 {
    let mut h = DefaultHasher::new();
    s.hash(&mut h);
    h.finish()
}

fn vendor_name(vid: u16, path: &str) -> &'static str {
    let upper = path.to_ascii_uppercase();
    match vid {
        0x04F3 => "ELAN",
        0x06CB => "Synaptics",
        0x0488 => "Cirque / Alps",
        0x044E => "ALPS",
        0x27C6 => "Goodix",
        0x05AC => "Apple",
        0x046D => "Logitech",
        0x045E => "Microsoft",
        0x1532 => "Razer",
        0x093A => "PixArt",
        0x2575 => "Weida",
        0x2808 => "FocalTech",
        0x0B05 => "ASUS",
        0x17EF => "Lenovo",
        0x413C => "Dell",
        0x03F0 => "HP",
        0x1059 | 0x2C2F => "Touchpad",
        _ if upper.contains("DELL") => "Dell",
        _ if upper.contains("ELAN") => "ELAN",
        _ if upper.contains("SYNA") || upper.contains("SYN") => "Synaptics",
        _ if upper.contains("GXTP") || upper.contains("GOODIX") => "Goodix",
        _ if upper.contains("ALPS") || upper.contains("ALP0") => "ALPS",
        _ if upper.contains("ASUE") || upper.contains("ASUP") || upper.contains("ASUS") => "ASUS",
        _ if upper.contains("MSFT") => "Microsoft",
        _ if upper.contains("PNP0C50") => "Precision",
        _ => "HID",
    }
}

fn decode_physical_mm(cap: &HidpValueCaps) -> Option<f32> {
    if cap.physical_max <= cap.physical_min || cap.units == 0 {
        return None;
    }
    let exp_nibble = (cap.units_exp & 0x0F) as i32;
    let exp = if exp_nibble >= 8 {
        exp_nibble - 16
    } else {
        exp_nibble
    };
    let factor = match cap.units {
        0x11 => 10.0_f32, // SI Linear (cm) -> mm
        0x13 => 25.4_f32, // English Linear (in) -> mm
        _ => return None,
    };
    let mm = (cap.physical_max - cap.physical_min) as f32 * 10.0_f32.powi(exp) * factor;
    if mm.is_finite() && mm > 5.0 && mm < 1000.0 {
        Some(mm)
    } else {
        None
    }
}

fn decode_coord(raw: u32, bit_size: u16, logical_min: i32) -> i32 {
    if logical_min < 0 && bit_size > 0 && bit_size < 32 {
        let shift = 32 - bit_size as u32;
        ((raw << shift) as i32) >> shift
    } else {
        raw.min(i32::MAX as u32) as i32
    }
}

unsafe fn query_device_path(h: Handle) -> String {
    let mut n = 0u32;
    if GetRawInputDeviceInfoW(h, RIDI_DEVICENAME, null_mut(), &mut n) == u32::MAX || n == 0 {
        return String::new();
    }
    let mut buf = vec![0u16; n as usize + 1];
    let got = GetRawInputDeviceInfoW(h, RIDI_DEVICENAME, buf.as_mut_ptr() as _, &mut n);
    if got == u32::MAX {
        return String::new();
    }
    let end = buf.iter().position(|&c| c == 0).unwrap_or(got as usize);
    String::from_utf16_lossy(&buf[..end.min(buf.len())])
}

unsafe fn query_device_info(h: Handle) -> Option<RidDeviceInfo> {
    let mut info = RidDeviceInfo {
        cb_size: size_of::<RidDeviceInfo>() as u32,
        dw_type: 0,
        data: [0; 6],
    };
    let mut size = size_of::<RidDeviceInfo>() as u32;
    if GetRawInputDeviceInfoW(h, RIDI_DEVICEINFO, &mut info as *mut _ as _, &mut size) == u32::MAX {
        return None;
    }
    Some(info)
}

fn walk_ancestors(nodes: &[HidpLinkCollectionNode], start: u16) -> Vec<u16> {
    let mut chain = Vec::with_capacity(6);
    let mut cur = start;
    for _ in 0..16 {
        chain.push(cur);
        if cur == 0 || (cur as usize) >= nodes.len() {
            break;
        }
        let parent = nodes[cur as usize].parent;
        if parent == cur {
            break;
        }
        cur = parent;
    }
    if !chain.contains(&0) {
        chain.push(0);
    }
    chain
}

fn find_button_link(
    buttons: &[HidpButtonCaps],
    nodes: &[HidpLinkCollectionNode],
    report_id: u8,
    slot_link: u16,
    target_usage: u16,
) -> Option<u16> {
    // Prefer exact link collection match first, then walk parent chain.
    for anc in walk_ancestors(nodes, slot_link) {
        if buttons.iter().any(|b| {
            b.report_id == report_id
                && b.usage_page == 13
                && b.link_collection == anc
                && b.matches_usage(target_usage)
        }) {
            return Some(anc);
        }
    }
    None
}

fn find_value_link(
    vals: &[HidpValueCaps],
    nodes: &[HidpLinkCollectionNode],
    report_id: u8,
    slot_link: u16,
    page: u16,
    usage: u16,
) -> Option<u16> {
    for anc in walk_ancestors(nodes, slot_link) {
        if vals.iter().any(|v| {
            v.report_id == report_id
                && v.usage_page == page
                && v.link_collection == anc
                && v.matches_usage(usage)
        }) {
            return Some(anc);
        }
    }
    None
}

impl Device {
    unsafe fn inspect(h: Handle) -> (Option<Self>, Option<DeviceSummary>) {
        let Some(dev_info) = query_device_info(h) else {
            return (None, None);
        };
        if dev_info.dw_type != RIM_TYPEHID {
            return (None, None);
        }
        let vid = (dev_info.data[0] & 0xFFFF) as u16;
        let pid = (dev_info.data[1] & 0xFFFF) as u16;
        let usage_page = (dev_info.data[3] & 0xFFFF) as u16;
        let usage = ((dev_info.data[3] >> 16) & 0xFFFF) as u16;

        // Only inspect Digitizer top-level collections (Touch Pad 0x0D/0x05 and report Touch Screen 0x0D/0x04 in diagnostics).
        if usage_page != 13 {
            return (None, None);
        }

        let path = query_device_path(h);
        let id = if path.is_empty() {
            h as u64
        } else {
            hash_str(&path)
        };
        let vendor = vendor_name(vid, &path);
        let kind_label = match usage {
            5 => "Touchpad",
            4 => "Touch screen",
            2 => "Pen digitizer",
            _ => "Digitizer",
        };
        let label = format!("{vendor} {kind_label} ({vid:04X}:{pid:04X})");

        let mut n = 0u32;
        if GetRawInputDeviceInfoW(h, RIDI_PREPARSEDDATA, null_mut(), &mut n) == u32::MAX || n == 0 {
            let summary = DeviceSummary {
                id,
                label,
                vid,
                pid,
                usage_page,
                usage,
                mode: "Unreadable".into(),
                slots: 0,
                report_ids: vec![],
                bounds: None,
                physical_mm: None,
                supported: false,
                note: "Driver did not expose HID preparsed data.".into(),
                path,
            };
            return (None, Some(summary));
        }

        let mut data = vec![0u64; (n as usize + 7) / 8];
        if GetRawInputDeviceInfoW(h, RIDI_PREPARSEDDATA, data.as_mut_ptr() as _, &mut n) == u32::MAX
        {
            return (None, None);
        }
        let d = data.as_ptr() as *const c_void;
        let mut caps = HidpCaps::default();
        if HidP_GetCaps(d, &mut caps) != HIDP_STATUS_SUCCESS {
            return (None, None);
        }

        // Only bind Precision Touch Pad (UsagePage 13, Usage 5) for live gesture tracking.
        // Still surface Usage 4 / others in diagnostics so users immediately see what Windows reports.
        if caps.usage_page != 13 || caps.usage != 5 {
            let summary = DeviceSummary {
                id,
                label,
                vid,
                pid,
                usage_page: caps.usage_page,
                usage: caps.usage,
                mode: "Ignored".into(),
                slots: 0,
                report_ids: vec![],
                bounds: None,
                physical_mm: None,
                supported: false,
                note: "Not a Precision Touchpad (UsagePage 0x0D / Usage 0x05).".into(),
                path,
            };
            return (None, Some(summary));
        }

        let mut val_len = caps.number_input_value_caps;
        let mut vals = vec![HidpValueCaps::default(); val_len as usize];
        if val_len > 0 && HidP_GetValueCaps(HIDP_INPUT, vals.as_mut_ptr(), &mut val_len, d) != HIDP_STATUS_SUCCESS {
            val_len = 0;
        }
        vals.truncate(val_len as usize);

        let mut btn_len = caps.number_input_button_caps;
        let mut buttons = vec![HidpButtonCaps::default(); btn_len as usize];
        if btn_len > 0 && HidP_GetButtonCaps(HIDP_INPUT, buttons.as_mut_ptr(), &mut btn_len, d) != HIDP_STATUS_SUCCESS {
            btn_len = 0;
        }
        buttons.truncate(btn_len as usize);

        let mut node_len = caps.number_link_collection_nodes as u32;
        let mut nodes = vec![HidpLinkCollectionNode::default(); node_len as usize];
        if node_len > 0 && HidP_GetLinkCollectionNodes(nodes.as_mut_ptr(), &mut node_len, d) != HIDP_STATUS_SUCCESS {
            node_len = 0;
        }
        nodes.truncate(node_len as usize);

        // Universal slot discovery: handles Serial, Parallel, and Hybrid PTP layouts,
        // range-encoded X/Y (IsRange=1), missing Contact ID, non-zero Report IDs, Report ID 0,
        // Contact Count at ANY link collection, Tip Switch / In Range fallback, and signed coords.
        let mut x_candidates: Vec<&HidpValueCaps> = vals
            .iter()
            .filter(|v| v.usage_page == 1 && v.matches_usage(0x30))
            .collect();
        // Prefer finger collections (LinkUsage 0x22) and caps with valid logical range.
        x_candidates.sort_by_key(|v| {
            let is_finger = if v.link_usage_page == 13 && v.link_usage == 0x22 {
                0
            } else {
                1
            };
            let has_range = if v.logical_max > v.logical_min { 0 } else { 1 };
            (is_finger, has_range, v.report_id, v.link_collection)
        });

        let mut slots = Vec::new();
        let mut seen_keys = std::collections::HashSet::new();
        let mut best_bounds: Option<DeviceBounds> = None;
        let mut phys_x: Option<f32> = None;
        let mut phys_y: Option<f32> = None;

        for xc in &x_candidates {
            let key = (xc.report_id, xc.link_collection);
            if !seen_keys.insert(key) {
                continue;
            }
            // Match Y in the same collection (or ancestor) on the same Report ID.
            let Some(y_link) = find_value_link(&vals, &nodes, xc.report_id, xc.link_collection, 1, 0x31) else {
                continue;
            };
            let yc = vals.iter().find(|v| {
                v.report_id == xc.report_id
                    && v.usage_page == 1
                    && v.link_collection == y_link
                    && v.matches_usage(0x31)
            });
            let Some(yc) = yc else { continue };

            let id_link = find_value_link(&vals, &nodes, xc.report_id, xc.link_collection, 13, 0x51);
            // Tip Switch (0x42) preferred, fallback to In Range (0x32), then Confidence (0x47).
            let (tip_link, tip_usage) = if let Some(l) = find_button_link(&buttons, &nodes, xc.report_id, xc.link_collection, 0x42) {
                (Some(l), 0x42)
            } else if let Some(l) = find_button_link(&buttons, &nodes, xc.report_id, xc.link_collection, 0x32) {
                (Some(l), 0x32)
            } else if let Some(l) = find_button_link(&buttons, &nodes, xc.report_id, xc.link_collection, 0x47) {
                (Some(l), 0x47)
            } else {
                (None, 0)
            };
            // Contact Count (0x54) may live in root collection 0 OR any sibling/sub-collection sharing ReportID!
            let count_link = vals
                .iter()
                .find(|v| v.report_id == xc.report_id && v.usage_page == 13 && v.matches_usage(0x54))
                .map(|v| v.link_collection);

            if best_bounds.is_none() && xc.logical_max > xc.logical_min && yc.logical_max > yc.logical_min {
                best_bounds = Some(DeviceBounds {
                    x_min: xc.logical_min,
                    x_max: xc.logical_max,
                    y_min: yc.logical_min,
                    y_max: yc.logical_max,
                });
            }
            if phys_x.is_none() {
                phys_x = decode_physical_mm(xc);
            }
            if phys_y.is_none() {
                phys_y = decode_physical_mm(yc);
            }

            slots.push(ContactSlot {
                report_id: xc.report_id,
                x_link: xc.link_collection,
                y_link,
                x_page: xc.usage_page,
                y_page: yc.usage_page,
                x_bits: xc.bit_size,
                y_bits: yc.bit_size,
                x_lmin: xc.logical_min,
                y_lmin: yc.logical_min,
                id_link,
                tip_link,
                tip_usage,
                count_link,
            });
        }

        // If descriptor exposed finger slots WITH Tip Switch/Contact ID, drop any stray non-finger summary slot.
        let has_rich_slot = slots.iter().any(|s| s.tip_link.is_some() && s.id_link.is_some());
        if has_rich_slot {
            slots.retain(|s| s.tip_link.is_some() || s.id_link.is_some());
        }

        let mut report_ids: Vec<u8> = slots.iter().map(|s| s.report_id).collect();
        report_ids.sort_unstable();
        report_ids.dedup();

        let physical_mm = match (phys_x, phys_y) {
            (Some(w), Some(h)) => Some((w, h)),
            _ => None,
        };

        if slots.is_empty() {
            let summary = DeviceSummary {
                id,
                label,
                vid,
                pid,
                usage_page: caps.usage_page,
                usage: caps.usage,
                mode: "Unsupported layout".into(),
                slots: 0,
                report_ids: vec![],
                bounds: None,
                physical_mm,
                supported: false,
                note: format!(
                    "Found {} value caps & {} button caps, but no linked X/Y contact slot.",
                    vals.len(),
                    buttons.len()
                ),
                path,
            };
            return (None, Some(summary));
        }

        let has_count = slots.iter().any(|s| s.count_link.is_some());
        let mode = if slots.len() >= 2 {
            format!("Parallel/Hybrid · {} slots", slots.len())
        } else if has_count {
            "Serial · 1 slot".into()
        } else {
            "Direct · 1 slot".into()
        };

        let summary = DeviceSummary {
            id,
            label,
            vid,
            pid,
            usage_page: caps.usage_page,
            usage: caps.usage,
            mode,
            slots: slots.len(),
            report_ids,
            bounds: best_bounds,
            physical_mm,
            supported: true,
            note: "Ready".into(),
            path,
        };

        let dev = Self {
            id,
            data,
            slots,
            bounds: best_bounds,
            expected_contacts: 0,
            seen_in_frame: 0,
        };
        (Some(dev), Some(summary))
    }

    unsafe fn decode_into(&mut self, r: *const u8, len: u32, out: &mut Vec<Contact>) {
        if len == 0 {
            return;
        }
        let report_id = *r;
        let d = self.data.as_ptr() as *const c_void;
        let alt = GetAsyncKeyState(0x12) < 0;
        let shift = GetAsyncKeyState(0x10) < 0;
        let ctrl = GetAsyncKeyState(0x11) < 0;
        let now = Instant::now();

        let mut matching_slots = 0usize;
        let mut reported_count: Option<u32> = None;
        let mut decoded_batch: Vec<(i32, i32, u32, bool)> = Vec::with_capacity(self.slots.len());

        for (slot_idx, slot) in self.slots.iter().enumerate() {
            if slot.report_id != report_id {
                continue;
            }
            matching_slots += 1;

            if reported_count.is_none() {
                if let Some(cl) = slot.count_link {
                    let mut cv = 0u32;
                    if HidP_GetUsageValue(HIDP_INPUT, 13, cl, 0x54, &mut cv, d, r, len)
                        == HIDP_STATUS_SUCCESS
                    {
                        reported_count = Some(cv);
                    }
                }
            }

            let mut rx = 0u32;
            let mut ry = 0u32;
            if HidP_GetUsageValue(HIDP_INPUT, slot.x_page, slot.x_link, 0x30, &mut rx, d, r, len)
                != HIDP_STATUS_SUCCESS
                || HidP_GetUsageValue(
                    HIDP_INPUT,
                    slot.y_page,
                    slot.y_link,
                    0x31,
                    &mut ry,
                    d,
                    r,
                    len,
                ) != HIDP_STATUS_SUCCESS
            {
                continue;
            }
            let x = decode_coord(rx, slot.x_bits, slot.x_lmin);
            let y = decode_coord(ry, slot.y_bits, slot.y_lmin);

            let contact_id = if let Some(il) = slot.id_link {
                let mut iv = 0u32;
                if HidP_GetUsageValue(HIDP_INPUT, 13, il, 0x51, &mut iv, d, r, len)
                    == HIDP_STATUS_SUCCESS
                {
                    iv
                } else {
                    slot_idx as u32
                }
            } else {
                slot_idx as u32
            };

            let down = if let Some(tl) = slot.tip_link {
                let mut usages = [0u16; 32];
                let mut un = 32u32;
                if HidP_GetUsages(
                    HIDP_INPUT,
                    13,
                    tl,
                    usages.as_mut_ptr(),
                    &mut un,
                    d,
                    r,
                    len,
                ) == HIDP_STATUS_SUCCESS
                {
                    usages[..un as usize].contains(&slot.tip_usage)
                } else {
                    false
                }
            } else {
                reported_count.unwrap_or(0) > 0
            };

            decoded_batch.push((x, y, contact_id, down));
        }

        if matching_slots == 0 {
            return;
        }

        let down_in_packet = decoded_batch.iter().filter(|c| c.3).count() as u32;
        let effective_count = match reported_count {
            Some(0) => {
                // Hybrid-mode continuation report: keep expected_contacts until frame finishes.
                if down_in_packet > 0 && self.seen_in_frame < self.expected_contacts {
                    self.seen_in_frame = self
                        .seen_in_frame
                        .saturating_add(decoded_batch.len() as u32);
                    self.expected_contacts.max(down_in_packet)
                } else {
                    self.expected_contacts = 0;
                    self.seen_in_frame = 0;
                    down_in_packet
                }
            }
            Some(c) => {
                self.expected_contacts = c;
                self.seen_in_frame = decoded_batch.len() as u32;
                c.max(down_in_packet)
            }
            None => down_in_packet,
        };

        // In Parallel mode (multiple slots in one report):
        // - Emit active down contacts (so 1-finger and multi-finger blocking both work accurately)
        // - If all fingers lifted, emit a single clean lift contact.
        if matching_slots > 1 {
            if down_in_packet > 0 {
                for (x, y, id, down) in decoded_batch {
                    if down {
                        out.push(Contact {
                            device_id: self.id,
                            x,
                            y,
                            id,
                            count: effective_count,
                            down: true,
                            bounds: self.bounds,
                            time: now,
                            alt,
                            shift,
                            ctrl,
                        });
                    }
                }
            } else if let Some((x, y, id, _)) = decoded_batch.into_iter().next() {
                out.push(Contact {
                    device_id: self.id,
                    x,
                    y,
                    id,
                    count: 0,
                    down: false,
                    bounds: self.bounds,
                    time: now,
                    alt,
                    shift,
                    ctrl,
                });
            }
        } else {
            for (x, y, id, down) in decoded_batch {
                out.push(Contact {
                    device_id: self.id,
                    x,
                    y,
                    id,
                    count: effective_count,
                    down,
                    bounds: self.bounds,
                    time: now,
                    alt,
                    shift,
                    ctrl,
                });
            }
        }
    }
}

/// Scans all currently connected HID digitizer/touchpad devices via `GetRawInputDeviceList`
/// and returns summaries for diagnostics and proactive auto-calibration.
pub fn enumerate_devices() -> Vec<DeviceSummary> {
    let mut out = Vec::new();
    unsafe {
        let mut count = 0u32;
        if GetRawInputDeviceList(null_mut(), &mut count, size_of::<RawInputDeviceList>() as u32)
            == u32::MAX
            || count == 0
        {
            return out;
        }
        let mut list = vec![
            RawInputDeviceList {
                device: 0,
                kind: 0,
            };
            count as usize
        ];
        let got = GetRawInputDeviceList(
            list.as_mut_ptr(),
            &mut count,
            size_of::<RawInputDeviceList>() as u32,
        );
        if got == u32::MAX {
            return out;
        }
        for entry in list.into_iter().take(got as usize) {
            if entry.kind != RIM_TYPEHID {
                continue;
            }
            let (_, summary) = Device::inspect(entry.device);
            if let Some(s) = summary {
                out.push(s);
            }
        }
    }
    // Sort supported Precision Touchpads first.
    out.sort_by_key(|s| (!s.supported, s.usage != 5, s.label.clone()));
    out
}

/// Builds a human-readable diagnostics report for troubleshooting any laptop or external trackpad.
pub fn format_diagnostics(devices: &[DeviceSummary], raw_ok: bool, hook_ok: bool) -> String {
    let mut s = String::new();
    s.push_str(&format!(
        "FluxPad Device Diagnostics (Windows build {}, RawInput={}, AltHook={})\n",
        crate::win_theme::windows_build(),
        raw_ok,
        hook_ok
    ));
    if devices.is_empty() {
        s.push_str("No HID digitizer/touchpad devices exposed by Windows.\n");
        return s;
    }
    for (i, d) in devices.iter().enumerate() {
        let bounds = d
            .bounds
            .map(|b| format!("X:{}..{} Y:{}..{}", b.x_min, b.x_max, b.y_min, b.y_max))
            .unwrap_or_else(|| "none".into());
        let phys = d
            .physical_mm
            .map(|(w, h)| format!("{w:.0}x{h:.0} mm"))
            .unwrap_or_else(|| "unknown".into());
        s.push_str(&format!(
            "[{}] {} (VID={:04X} PID={:04X}) | supported={} | page=0x{:02X} usage=0x{:02X} | mode={} | slots={} | reports={:?} | bounds={} | size={} | {}\n    path={}\n",
            i + 1,
            d.label,
            d.vid,
            d.pid,
            d.supported,
            d.usage_page,
            d.usage,
            d.mode,
            d.slots,
            d.report_ids,
            bounds,
            phys,
            d.note,
            d.path
        ));
    }
    s
}

pub fn copy_to_clipboard(text: &str) {
    unsafe {
        let mut opened = false;
        for _ in 0..6 {
            if OpenClipboard(0) != 0 {
                opened = true;
                break;
            }
            thread::sleep(std::time::Duration::from_millis(10));
        }
        if !opened {
            return;
        }
        EmptyClipboard();
        let utf16: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
        let bytes = utf16.len() * 2;
        let mem = GlobalAlloc(0x0002, bytes); // GMEM_MOVEABLE
        if mem != 0 {
            let ptr = GlobalLock(mem) as *mut u16;
            if !ptr.is_null() {
                std::ptr::copy_nonoverlapping(utf16.as_ptr(), ptr, utf16.len());
                GlobalUnlock(mem);
                if SetClipboardData(13, mem) == 0 {
                    GlobalFree(mem);
                }
            } else {
                GlobalFree(mem);
            }
        }
        CloseClipboard();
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
static LAST_CTRL: AtomicBool = AtomicBool::new(false);
static FREEZE_CURSOR: AtomicBool = AtomicBool::new(false);
static IN_RESOLVE: AtomicBool = AtomicBool::new(false);
static LAST_FG_HWND: AtomicIsize = AtomicIsize::new(0);
static MUTEX_HOLD: AtomicIsize = AtomicIsize::new(0);
static HOOK_OK: AtomicBool = AtomicBool::new(false);
static RAW_OK: AtomicBool = AtomicBool::new(false);

pub fn set_cursor_freeze(freeze: bool) {
    FREEZE_CURSOR.store(freeze, Ordering::Release);
}
pub fn cursor_pos() -> (i32, i32) {
    unsafe {
        let mut pt = PointI { x: 0, y: 0 };
        GetCursorPos(&mut pt);
        (pt.x, pt.y)
    }
}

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
    static CONTACT_BUF: RefCell<Vec<Contact>> = RefCell::new(Vec::with_capacity(8));
}

unsafe fn register_raw(hwnd: Handle) -> bool {
    // Register for Precision Touch Pads (UsagePage 0x0D, Usage 0x05) with background sink
    // + hotplug arrival/removal notifications (RIDEV_DEVNOTIFY).
    let r = Registration {
        page: 13,
        usage: 5,
        flags: RIDEV_INPUTSINK | RIDEV_DEVNOTIFY,
        target: hwnd,
    };
    let mut ok = RegisterRawInputDevices(&r, 1, size_of::<Registration>() as u32) != 0;
    if !ok {
        // Fallback without RIDEV_DEVNOTIFY on older/restricted configurations.
        let r_fallback = Registration {
            page: 13,
            usage: 5,
            flags: RIDEV_INPUTSINK,
            target: hwnd,
        };
        ok = RegisterRawInputDevices(&r_fallback, 1, size_of::<Registration>() as u32) != 0;
    }
    RAW_OK.store(ok, Ordering::Release);
    ok
}

fn publish_enumerated_devices() {
    let summaries = enumerate_devices();
    if let Some(tx) = SEND.get() {
        for s in &summaries {
            if s.supported {
                if let Some(b) = s.bounds {
                    let _ = tx.try_send(RawEvent::DeviceBounds {
                        device_id: s.id,
                        bounds: b,
                    });
                }
            }
        }
        let _ = tx.try_send(RawEvent::DevicesChanged(summaries));
    }
}

// Ultra-fast (<1 us) non-blocking keyboard hook that only observes Alt, Shift, and Esc
// so the engine wakes the instant Alt is pressed/released (zero polling, 0% idle CPU).
unsafe extern "system" fn kb_hook(code: i32, wparam: usize, lparam: isize) -> isize {
    if code >= 0 && lparam != 0 {
        let info = &*(lparam as *const KbdLlHookStruct);
        // Ignore our own synthetic SendInput modifier releases / MenuMaskKey events
        // so they never desync physical Alt/Shift/Ctrl tracking.
        if (info.flags & 0x10) != 0 {
            return CallNextHookEx(0, code, wparam, lparam);
        }
        let vk = info.vk_code;
        if matches!(
            vk,
            VK_MENU
                | VK_LMENU
                | VK_RMENU
                | VK_SHIFT
                | VK_LSHIFT
                | VK_RSHIFT
                | VK_CONTROL
                | VK_LCONTROL
                | VK_RCONTROL
                | VK_ESCAPE
        ) {
            let is_down = matches!(wparam, WM_KEYDOWN | WM_SYSKEYDOWN);
            let is_up = matches!(wparam, WM_KEYUP | WM_SYSKEYUP);
            if is_down || is_up {
                let is_alt_key = matches!(vk, VK_MENU | VK_LMENU | VK_RMENU);
                let is_shift_key = matches!(vk, VK_SHIFT | VK_LSHIFT | VK_RSHIFT);
                let is_ctrl_key = matches!(vk, VK_CONTROL | VK_LCONTROL | VK_RCONTROL);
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
                let ctrl = if is_ctrl_key {
                    is_down || (GetAsyncKeyState(0x11) < 0 && !is_up)
                } else {
                    GetAsyncKeyState(0x11) < 0
                };

                let prev_alt = LAST_ALT.swap(alt, Ordering::AcqRel);
                let prev_shift = LAST_SHIFT.swap(shift, Ordering::AcqRel);
                let prev_ctrl = LAST_CTRL.swap(ctrl, Ordering::AcqRel);
                if esc || alt != prev_alt || shift != prev_shift || ctrl != prev_ctrl {
                    if let Some(tx) = SEND.get() {
                        let _ = tx.try_send(RawEvent::Modifier {
                            alt,
                            shift,
                            ctrl,
                            esc,
                        });
                    }
                }
            }
        } else if matches!(wparam, WM_KEYDOWN | WM_SYSKEYDOWN)
            && IN_RESOLVE.load(Ordering::Acquire)
            && GetAsyncKeyState(0x10) < 0
            && GetAsyncKeyState(0x11) >= 0
            && GetAsyncKeyState(0x12) >= 0
        {
            if let Some(page) = crate::resolve::ResolvePage::from_shift_digit(vk) {
                if let Some(tx) = SEND.get() {
                    let _ = tx.try_send(RawEvent::ResolvePageKey(page));
                }
            }
        }
    }
    CallNextHookEx(0, code, wparam, lparam)
}

unsafe extern "system" fn mouse_hook(code: i32, wparam: usize, lparam: isize) -> isize {
    if code >= 0
        && wparam == WM_MOUSEMOVE
        && FREEZE_CURSOR.load(Ordering::Acquire)
        && GetAsyncKeyState(0x12) < 0
    {
        return 1;
    }
    CallNextHookEx(0, code, wparam, lparam)
}

unsafe extern "system" fn foreground_hook(
    _hook: Handle,
    event: u32,
    hwnd: Handle,
    id_obj: i32,
    _id_child: i32,
    _tid: u32,
    _time: u32,
) {
    if hwnd == 0 {
        return;
    }
    if event == EVENT_OBJECT_NAMECHANGE {
        // Only listen to top-level window title changes for the active foreground window (OBJID_WINDOW = 0).
        if id_obj != 0 || hwnd != LAST_FG_HWND.load(Ordering::Acquire) {
            return;
        }
    } else {
        LAST_FG_HWND.store(hwnd, Ordering::Release);
    }
    let info = crate::win_actions::foreground_info_for_hwnd(hwnd);
    if !info.exe.is_empty() {
        IN_RESOLVE.store(
            info.exe.eq_ignore_ascii_case("resolve.exe"),
            Ordering::Release,
        );
        if let Some(tx) = SEND.get() {
            let _ = tx.try_send(RawEvent::ForegroundChanged(info));
        }
    }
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
        WM_INPUT_DEVICE_CHANGE | WM_POWERBROADCAST | WM_DEVICECHANGE | WM_REREGISTER => {
            // Hot-plug external trackpad, sleep/wake resume, or driver reset:
            // flush stale HID handles, re-register Raw Input, re-scan devices, and reset track state.
            DEVICES.with(|cache| cache.borrow_mut().clear());
            if matches!(msg, WM_POWERBROADCAST | WM_REREGISTER | WM_DEVICECHANGE) {
                register_raw(hwnd);
            }
            publish_enumerated_devices();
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
                if head.kind != RIM_TYPEHID {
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
                        let (dev, summary) = Device::inspect(head.device);
                        if let Some(d) = dev {
                            if let (Some(b), Some(tx)) = (d.bounds, SEND.get()) {
                                let _ = tx.try_send(RawEvent::DeviceBounds {
                                    device_id: d.id,
                                    bounds: b,
                                });
                            }
                            cache.insert(head.device, d);
                        } else if summary.is_some() {
                            // Refresh diagnostics if an unrecognized device appeared.
                            publish_enumerated_devices();
                        }
                    }
                    if let Some(d) = cache.get_mut(&head.device) {
                        CONTACT_BUF.with(|cb| {
                            let mut out = cb.borrow_mut();
                            out.clear();
                            for i in 0..count {
                                d.decode_into(p.add(8 + (i * stride) as usize), stride, &mut out);
                            }
                            if let Some(tx) = SEND.get() {
                                for s in out.iter().copied() {
                                    LAST_ALT.store(s.alt, Ordering::Release);
                                    LAST_SHIFT.store(s.shift, Ordering::Release);
                                    LAST_CTRL.store(s.ctrl, Ordering::Release);
                                    let _ = tx.try_send(RawEvent::Touch(s));
                                }
                            }
                        });
                    }
                });
            });
        }
        _ => (),
    }
    DefWindowProcW(hwnd, msg, w, l)
}

/// Returns true if the FluxPad Settings window is currently visible.
pub fn is_root_visible() -> bool {
    unsafe {
        let mut hwnd = ROOT_WINDOW.load(Ordering::Acquire);
        if hwnd == 0 {
            hwnd = FindWindowW(null(), wide("FluxPad").as_ptr());
        }
        hwnd != 0 && IsWindowVisible(hwnd) != 0
    }
}

/// Truly removes the FluxPad Settings window from the Windows taskbar & Alt+Tab switcher
/// while leaving the always-awake engine and system tray icon running seamlessly.
pub fn hide_root_window() {
    unsafe {
        let mut hwnd = ROOT_WINDOW.load(Ordering::Acquire);
        if hwnd == 0 {
            hwnd = FindWindowW(null(), wide("FluxPad").as_ptr());
        }
        if hwnd != 0 {
            let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            let next = (ex & !WS_EX_APPWINDOW) | WS_EX_TOOLWINDOW;
            if next != ex {
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, next);
                SetWindowPos(
                    hwnd,
                    0,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
                );
            }
            ShowWindow(hwnd, SW_HIDE);
        }
    }
}

pub fn restore_window() {
    unsafe {
        let mut hwnd = ROOT_WINDOW.load(Ordering::Acquire);
        if hwnd == 0 {
            hwnd = FindWindowW(null(), wide("FluxPad").as_ptr());
        }
        if hwnd != 0 {
            let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            let next = (ex | WS_EX_APPWINDOW) & !WS_EX_TOOLWINDOW;
            if next != ex {
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, next);
                SetWindowPos(
                    hwnd,
                    0,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_FRAMECHANGED,
                );
            }
            ShowWindow(hwnd, SW_RESTORE);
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
            let mhook = SetWindowsHookExW(WH_MOUSE_LL, mouse_hook, instance, 0);
            let fhook = SetWinEventHook(
                EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_FOREGROUND,
                0,
                foreground_hook,
                0,
                0,
                WINEVENT_OUTOFCONTEXT,
            );
            let nhook = SetWinEventHook(
                EVENT_OBJECT_NAMECHANGE,
                EVENT_OBJECT_NAMECHANGE,
                0,
                foreground_hook,
                0,
                0,
                WINEVENT_OUTOFCONTEXT,
            );
            add_tray(hwnd);
            // Proactively discover every connected touchpad before the first touch!
            publish_enumerated_devices();
            let init_fg = crate::win_actions::active_foreground_info();
            if !init_fg.exe.is_empty() {
                LAST_FG_HWND.store(init_fg.hwnd, Ordering::Release);
                IN_RESOLVE.store(
                    init_fg.exe.eq_ignore_ascii_case("resolve.exe"),
                    Ordering::Release,
                );
                if let Some(tx) = SEND.get() {
                    let _ = tx.try_send(RawEvent::ForegroundChanged(init_fg));
                }
            }
            let _ = ready.send(Ok(()));

            let mut msg: Msg = zeroed();
            while GetMessageW(&mut msg, 0, 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            if nhook != 0 {
                UnhookWinEvent(nhook);
            }
            if fhook != 0 {
                UnhookWinEvent(fhook);
            }
            if mhook != 0 {
                UnhookWindowsHookEx(mhook);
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
        let mon = MonitorFromPoint(pt, 2);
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
    n.flags = 1 | 2 | 4;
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

pub fn update_tray_tooltip(tip: &str) {
    if let Some(hwnd) = TRAY.get() {
        unsafe {
            let mut n: NotifyIcon = zeroed();
            n.size = size_of::<NotifyIcon>() as u32;
            n.hwnd = *hwnd;
            n.id = 1;
            n.flags = 4; // NIF_TIP
            for (i, c) in tip.encode_utf16().take(127).enumerate() {
                n.tip[i] = c;
            }
            Shell_NotifyIconW(1, &n); // NIM_MODIFY
        }
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hid_struct_sizes_match_windows_sdk_x64() {
        assert_eq!(size_of::<HidpCaps>(), 64);
        assert_eq!(size_of::<HidpValueCaps>(), 72);
        assert_eq!(size_of::<HidpButtonCaps>(), 72);
        assert_eq!(size_of::<HidpLinkCollectionNode>(), 24);
        assert_eq!(size_of::<RidDeviceInfo>(), 32);
        assert_eq!(std::mem::offset_of!(HidpValueCaps, logical_min), 40);
        assert_eq!(std::mem::offset_of!(HidpValueCaps, logical_max), 44);
        assert_eq!(std::mem::offset_of!(HidpValueCaps, u0), 56);
        assert_eq!(std::mem::offset_of!(HidpButtonCaps, u0), 56);
    }

    #[test]
    fn decode_signed_and_unsigned_coords() {
        // Apple Magic Trackpad style signed 16-bit (-3678..3934)
        let neg_100 = (-100i16 as u16) as u32;
        assert_eq!(decode_coord(neg_100, 16, -3678), -100);
        assert_eq!(decode_coord(3512, 16, 0), 3512);
        // 12-bit signed (-500)
        let neg_12 = ((-500i32) & 0x0FFF) as u32;
        assert_eq!(decode_coord(neg_12, 12, -2048), -500);
    }
}
