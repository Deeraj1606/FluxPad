//! Shared custom duotone SF/Lucide-style vector icon pack for FluxPad.
//! Rendered from a single normalized `[-1.0 .. +1.0]` geometry source into both:
//!   - `overlay.rs` (`Canvas` anti-aliased SDF renderer for Liquid Glass overlays)
//!   - `ui.rs` (`egui::Painter` for sidebar nav, Top Dock cards, Roulette wheel & pickers)

use crate::{core::Action, resolve::ResolvePage};
use std::f32::consts::{FRAC_PI_2, PI, TAU};

/// Minimal vector drawing interface shared between the native Win32 SDF canvas and egui.
pub trait IconDraw {
    fn line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, width: f32, alpha: f32);
    fn fill_rr(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, r: f32, alpha: f32);
    fn stroke_rr(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, r: f32, width: f32, alpha: f32);
    fn fill_circle(&mut self, cx: f32, cy: f32, r: f32, alpha: f32);
    fn stroke_circle(&mut self, cx: f32, cy: f32, r: f32, width: f32, alpha: f32);
    fn fill_tri(&mut self, ax: f32, ay: f32, bx: f32, by: f32, cx: f32, cy: f32, alpha: f32);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum IconId {
    // Global Top Dock hero icons
    Camera,
    VolumeOn,
    VolumeOff,
    PlayPause,
    Antigravity,
    // Navigation & core product
    Home,
    Roulette,
    Resolve,
    Profiles,
    Workflow,
    Signature,
    WriteWords,
    Trackpad,
    GestureWave,
    Settings,
    // Editing / DaVinci Resolve
    Scissors,
    SplitClip,
    Trash,
    Flag,
    ColorWheels,
    Sliders,
    Sparkles,
    Film,
    Export,
    Undo,
    Cursor,
    Folder,
    Project,
    Grid,
    // Browser / System / Productivity
    TabMute,
    ReopenTab,
    Download,
    Clock,
    Bookmark,
    Globe,
    Mic,
    MicOff,
    Headphones,
    Snip,
    Clipboard,
    Smile,
    Lock,
    Window,
    Desktop,
    Search,
    Keyboard,
    Sun,
    SeekFwd,
    SeekBack,
    Play,
    Pause,
    Rocket,
    Star,
}

impl IconId {
    /// Curated subset offered in the Roulette slot custom icon picker.
    pub const PICKABLE: [Self; 36] = [
        Self::Camera,
        Self::VolumeOn,
        Self::VolumeOff,
        Self::PlayPause,
        Self::Antigravity,
        Self::Scissors,
        Self::SplitClip,
        Self::Trash,
        Self::Flag,
        Self::ColorWheels,
        Self::Sliders,
        Self::Sparkles,
        Self::Film,
        Self::Export,
        Self::Undo,
        Self::Cursor,
        Self::Folder,
        Self::Project,
        Self::Grid,
        Self::TabMute,
        Self::ReopenTab,
        Self::Download,
        Self::Clock,
        Self::Bookmark,
        Self::Globe,
        Self::MicOff,
        Self::Headphones,
        Self::WriteWords,
        Self::Signature,
        Self::Snip,
        Self::Clipboard,
        Self::Smile,
        Self::Workflow,
        Self::Lock,
        Self::Rocket,
        Self::Star,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Self::Camera => "camera",
            Self::VolumeOn => "volume-on",
            Self::VolumeOff => "volume-off",
            Self::PlayPause => "play-pause",
            Self::Antigravity => "antigravity",
            Self::Home => "home",
            Self::Roulette => "roulette",
            Self::Resolve => "resolve",
            Self::Profiles => "profiles",
            Self::Workflow => "workflow",
            Self::Signature => "signature",
            Self::WriteWords => "write-words",
            Self::Trackpad => "trackpad",
            Self::GestureWave => "gesture-wave",
            Self::Settings => "settings",
            Self::Scissors => "scissors",
            Self::SplitClip => "split-clip",
            Self::Trash => "trash",
            Self::Flag => "flag",
            Self::ColorWheels => "color-wheels",
            Self::Sliders => "sliders",
            Self::Sparkles => "sparkles",
            Self::Film => "film",
            Self::Export => "export",
            Self::Undo => "undo",
            Self::Cursor => "cursor",
            Self::Folder => "folder",
            Self::Project => "project",
            Self::Grid => "grid",
            Self::TabMute => "tab-mute",
            Self::ReopenTab => "reopen-tab",
            Self::Download => "download",
            Self::Clock => "clock",
            Self::Bookmark => "bookmark",
            Self::Globe => "globe",
            Self::Mic => "mic",
            Self::MicOff => "mic-off",
            Self::Headphones => "headphones",
            Self::Snip => "snip",
            Self::Clipboard => "clipboard",
            Self::Smile => "smile",
            Self::Lock => "lock",
            Self::Window => "window",
            Self::Desktop => "desktop",
            Self::Search => "search",
            Self::Keyboard => "keyboard",
            Self::Sun => "sun",
            Self::SeekFwd => "seek-fwd",
            Self::SeekBack => "seek-back",
            Self::Play => "play",
            Self::Pause => "pause",
            Self::Rocket => "rocket",
            Self::Star => "star",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Camera => "Camera",
            Self::VolumeOn => "Sound",
            Self::VolumeOff => "Mute",
            Self::PlayPause => "Play / Pause",
            Self::Antigravity => "Antigravity",
            Self::Home => "Home",
            Self::Roulette => "Wheel",
            Self::Resolve => "Resolve",
            Self::Profiles => "Apps",
            Self::Workflow => "Bolt",
            Self::Signature => "Pen nib",
            Self::WriteWords => "Handwriting",
            Self::Trackpad => "Trackpad",
            Self::GestureWave => "Gesture",
            Self::Settings => "Settings",
            Self::Scissors => "Blade",
            Self::SplitClip => "Split",
            Self::Trash => "Delete",
            Self::Flag => "Marker",
            Self::ColorWheels => "Color",
            Self::Sliders => "Mixer",
            Self::Sparkles => "Sparkles",
            Self::Film => "Media",
            Self::Export => "Export",
            Self::Undo => "Undo",
            Self::Cursor => "Select",
            Self::Folder => "Folder",
            Self::Project => "Project",
            Self::Grid => "Pages",
            Self::TabMute => "Mute tab",
            Self::ReopenTab => "Reopen tab",
            Self::Download => "Download",
            Self::Clock => "History",
            Self::Bookmark => "Bookmark",
            Self::Globe => "Browser",
            Self::Mic => "Mic",
            Self::MicOff => "Mic mute",
            Self::Headphones => "Audio out",
            Self::Snip => "Snip",
            Self::Clipboard => "Clipboard",
            Self::Smile => "Emoji",
            Self::Lock => "Lock",
            Self::Window => "Window",
            Self::Desktop => "Desktop",
            Self::Search => "Zoom",
            Self::Keyboard => "Shortcut",
            Self::Sun => "Brightness",
            Self::SeekFwd => "Forward",
            Self::SeekBack => "Rewind",
            Self::Play => "Play",
            Self::Pause => "Pause",
            Self::Rocket => "Launch",
            Self::Star => "Star",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        let k = key.trim().to_ascii_lowercase();
        Self::PICKABLE
            .into_iter()
            .find(|id| id.key() == k)
            .or(match k.as_str() {
                "home" => Some(Self::Home),
                "roulette" => Some(Self::Roulette),
                "resolve" => Some(Self::Resolve),
                "profiles" => Some(Self::Profiles),
                "trackpad" => Some(Self::Trackpad),
                "gesture-wave" => Some(Self::GestureWave),
                "settings" => Some(Self::Settings),
                "mic" => Some(Self::Mic),
                "window" => Some(Self::Window),
                "desktop" => Some(Self::Desktop),
                "search" => Some(Self::Search),
                "keyboard" => Some(Self::Keyboard),
                "sun" => Some(Self::Sun),
                "seek-fwd" => Some(Self::SeekFwd),
                "seek-back" => Some(Self::SeekBack),
                "play" => Some(Self::Play),
                "pause" => Some(Self::Pause),
                _ => None,
            })
    }

    pub fn for_resolve_page(page: ResolvePage) -> Self {
        match page {
            ResolvePage::ProjectManager => Self::Home,
            ResolvePage::Media => Self::Film,
            ResolvePage::Cut => Self::SplitClip,
            ResolvePage::Edit => Self::Scissors,
            ResolvePage::Fusion => Self::Sparkles,
            ResolvePage::Color => Self::ColorWheels,
            ResolvePage::Fairlight => Self::Sliders,
            ResolvePage::Deliver => Self::Export,
        }
    }

    pub fn for_action(a: &Action, muted: bool) -> Self {
        match a {
            Action::Screenshot => Self::Camera,
            Action::ToggleMute => {
                if muted {
                    Self::VolumeOff
                } else {
                    Self::VolumeOn
                }
            }
            Action::Volume(_) | Action::VolumeSet(_) => Self::VolumeOn,
            Action::TogglePlayback => Self::PlayPause,
            Action::Play => Self::Play,
            Action::Pause => Self::Pause,
            Action::Launch { program, .. } => {
                let low = program.to_ascii_lowercase();
                if low.contains("antigravity") {
                    Self::Antigravity
                } else if low.contains("resolve") {
                    Self::Resolve
                } else {
                    Self::Rocket
                }
            }
            Action::MuteActiveApp => Self::TabMute,
            Action::ToggleMicMute => Self::MicOff,
            Action::SwitchAudioOutput => Self::Headphones,
            Action::Brightness(_) | Action::BrightnessSet(_) => Self::Sun,
            Action::Seek(v) => {
                if *v < 0 {
                    Self::SeekBack
                } else {
                    Self::SeekFwd
                }
            }
            Action::SwitchResolvePage(pg) => Self::for_resolve_page(*pg),
            Action::OpenResolvePageSwitcher => Self::Grid,
            Action::OpenResolveHome => Self::Folder,
            Action::OpenResolveRecentProjects => Self::Project,
            Action::OpenResolveItem { is_folder: true, .. } => Self::Folder,
            Action::OpenResolveItem { is_folder: false, .. } => Self::Project,
            Action::WriteWords => Self::WriteWords,
            Action::PasteSignature { .. } => Self::Signature,
            Action::TypeText { .. } => Self::WriteWords,
            Action::OpenUrl { .. } => Self::Globe,
            Action::RunWorkflow { .. } => Self::Workflow,
            Action::SnipScreen => Self::Snip,
            Action::ClipboardHistory => Self::Clipboard,
            Action::EmojiPicker => Self::Smile,
            Action::TaskView | Action::ShowDesktop | Action::VirtualDesktop(_) => Self::Desktop,
            Action::SnapWindow(_) => Self::Window,
            Action::LockPc => Self::Lock,
            Action::ZoomStep(_) | Action::ScrollH(_) => Self::Search,
            Action::OpenRoulette => Self::Roulette,
            Action::Hotkey { combo, name } => infer_hotkey_icon(combo, name),
            Action::ToggleDarkMode => Self::Sun,
            Action::None => Self::Star,
        }
    }

    pub fn for_slot(slot_icon: Option<&str>, action: &Action, muted: bool) -> Self {
        slot_icon
            .and_then(Self::from_key)
            .unwrap_or_else(|| Self::for_action(action, muted))
    }
}

fn infer_hotkey_icon(combo: &str, name: &str) -> IconId {
    let c = combo.to_ascii_lowercase();
    let n = name.to_ascii_lowercase();
    if n.contains("blade") || c == "b" {
        IconId::Scissors
    } else if n.contains("split") || c == "ctrl+b" || c == "ctrl+k" {
        IconId::SplitClip
    } else if n.contains("ripple") || n.contains("delete") || c.contains("delete") || c.contains("backspace") {
        IconId::Trash
    } else if n.contains("marker") || c == "m" {
        IconId::Flag
    } else if n.contains("undo") || c == "ctrl+z" {
        IconId::Undo
    } else if n.contains("select") || c == "a" || c == "v" {
        IconId::Cursor
    } else if n.contains("reopen") || c == "ctrl+shift+t" {
        IconId::ReopenTab
    } else if n.contains("download") || c == "ctrl+j" {
        IconId::Download
    } else if n.contains("history") || c == "ctrl+h" {
        IconId::Clock
    } else if n.contains("bookmark") || c == "ctrl+d" {
        IconId::Bookmark
    } else if n.contains("still") || n.contains("grade") || n.contains("serial") || n.contains("node") || n.contains("bypass") || c == "alt+s" || c == "shift+d" {
        IconId::ColorWheels
    } else if n.contains("tool") || n.contains("fusion") || c == "shift+space" {
        IconId::Sparkles
    } else if n.contains("render") || n.contains("export") || n.contains("deliver") {
        IconId::Export
    } else if n.contains("terminal") || c == "ctrl+`" {
        IconId::Keyboard
    } else if n.contains("search") || n.contains("find") || c == "ctrl+f" || c == "ctrl+p" || c == "ctrl+shift+p" {
        IconId::Search
    } else if n.contains("save") || c == "ctrl+s" {
        IconId::Bookmark
    } else {
        IconId::Keyboard
    }
}

fn draw_arc(d: &mut impl IconDraw, cx: f32, cy: f32, r: f32, a0: f32, a1: f32, steps: usize, w: f32, alpha: f32) {
    let n = steps.max(4);
    for i in 0..n {
        let t0 = a0 + (a1 - a0) * (i as f32 / n as f32);
        let t1 = a0 + (a1 - a0) * ((i + 1) as f32 / n as f32);
        d.line(
            cx + t0.cos() * r,
            cy + t0.sin() * r,
            cx + t1.cos() * r,
            cy + t1.sin() * r,
            w,
            alpha,
        );
    }
}

/// Renders `icon` centered at `(cx, cy)` inside a box of size `sz`.
/// Uses gentle duotone interior fills (`alpha ~ 0.16..0.24`) paired with crisp strokes (`1.0`).
pub fn draw_icon(d: &mut impl IconDraw, icon: IconId, cx: f32, cy: f32, sz: f32) {
    let r = sz * 0.5;
    let sw = (sz * 0.095).max(1.35);
    let px = |x: f32| cx + x * r;
    let py = |y: f32| cy + y * r;

    match icon {
        IconId::Camera => {
            d.fill_rr(px(-0.84), py(-0.46), px(0.84), py(0.68), r * 0.24, 0.18);
            d.fill_rr(px(-0.34), py(-0.74), px(0.34), py(-0.44), r * 0.12, 0.85);
            d.stroke_rr(px(-0.84), py(-0.46), px(0.84), py(0.68), r * 0.24, sw, 1.0);
            d.fill_circle(px(0.0), py(0.10), r * 0.34, 0.22);
            d.stroke_circle(px(0.0), py(0.10), r * 0.34, sw, 1.0);
            d.fill_circle(px(0.50), py(-0.22), r * 0.09, 0.90);
        }
        IconId::VolumeOn => {
            d.fill_rr(px(-0.82), py(-0.28), px(-0.34), py(0.28), r * 0.08, 0.22);
            d.fill_tri(px(-0.42), py(-0.28), px(0.02), py(-0.66), px(0.02), py(0.66), 0.22);
            d.fill_tri(px(-0.42), py(-0.28), px(0.02), py(0.66), px(-0.42), py(0.28), 0.22);
            d.line(px(-0.80), py(-0.26), px(-0.38), py(-0.26), sw, 1.0);
            d.line(px(-0.38), py(-0.26), px(0.04), py(-0.64), sw, 1.0);
            d.line(px(0.04), py(-0.64), px(0.04), py(0.64), sw, 1.0);
            d.line(px(0.04), py(0.64), px(-0.38), py(0.26), sw, 1.0);
            d.line(px(-0.38), py(0.26), px(-0.80), py(0.26), sw, 1.0);
            d.line(px(-0.80), py(0.26), px(-0.80), py(-0.26), sw, 1.0);
            draw_arc(d, px(0.12), py(0.0), r * 0.40, -0.78, 0.78, 7, sw * 0.92, 1.0);
            draw_arc(d, px(0.12), py(0.0), r * 0.70, -0.82, 0.82, 9, sw * 0.92, 0.85);
        }
        IconId::VolumeOff | IconId::TabMute => {
            d.fill_tri(px(-0.42), py(-0.28), px(0.02), py(-0.66), px(0.02), py(0.66), 0.18);
            d.line(px(-0.80), py(-0.26), px(-0.38), py(-0.26), sw, 1.0);
            d.line(px(-0.38), py(-0.26), px(0.04), py(-0.64), sw, 1.0);
            d.line(px(0.04), py(-0.64), px(0.04), py(0.64), sw, 1.0);
            d.line(px(0.04), py(0.64), px(-0.38), py(0.26), sw, 1.0);
            d.line(px(-0.38), py(0.26), px(-0.80), py(0.26), sw, 1.0);
            d.line(px(-0.80), py(0.26), px(-0.80), py(-0.26), sw, 1.0);
            d.line(px(0.32), py(-0.28), px(0.80), py(0.28), sw, 1.0);
            d.line(px(0.80), py(-0.28), px(0.32), py(0.28), sw, 1.0);
        }
        IconId::PlayPause => {
            d.fill_tri(px(-0.78), py(-0.56), px(-0.78), py(0.56), px(0.06), py(0.0), 1.0);
            d.fill_rr(px(0.22), py(-0.50), px(0.46), py(0.50), r * 0.09, 1.0);
            d.fill_rr(px(0.60), py(-0.50), px(0.84), py(0.50), r * 0.09, 1.0);
        }
        IconId::Play => {
            d.fill_tri(px(-0.46), py(-0.64), px(-0.46), py(0.64), px(0.62), py(0.0), 1.0);
        }
        IconId::Pause => {
            d.fill_rr(px(-0.56), py(-0.58), px(-0.14), py(0.58), r * 0.14, 1.0);
            d.fill_rr(px(0.14), py(-0.58), px(0.56), py(0.58), r * 0.14, 1.0);
        }
        IconId::Antigravity => {
            // Sleek floating delta-arch with lifted orbital dot (custom brand mark).
            d.fill_tri(px(-0.66), py(0.68), px(0.0), py(-0.68), px(0.66), py(0.68), 0.16);
            d.line(px(-0.66), py(0.66), px(-0.10), py(-0.52), sw * 1.15, 1.0);
            d.line(px(0.66), py(0.66), px(0.10), py(-0.52), sw * 1.15, 1.0);
            draw_arc(d, px(0.0), py(-0.50), r * 0.14, PI, TAU, 6, sw * 1.0, 1.0);
            // Smooth levitation crossbar curve
            draw_arc(d, px(0.0), py(0.66), r * 0.44, PI + 0.48, TAU - 0.48, 8, sw * 0.92, 0.92);
            d.fill_circle(px(0.0), py(-0.08), r * 0.13, 0.95);
        }
        IconId::Home => {
            d.fill_rr(px(-0.58), py(-0.08), px(0.58), py(0.74), r * 0.12, 0.18);
            d.line(px(-0.82), py(0.04), px(0.0), py(-0.74), sw, 1.0);
            d.line(px(0.0), py(-0.74), px(0.82), py(0.04), sw, 1.0);
            d.line(px(-0.60), py(-0.08), px(-0.60), py(0.72), sw, 1.0);
            d.line(px(0.60), py(-0.08), px(0.60), py(0.72), sw, 1.0);
            d.line(px(-0.60), py(0.72), px(0.60), py(0.72), sw, 1.0);
            d.fill_rr(px(-0.20), py(0.24), px(0.20), py(0.72), r * 0.08, 0.35);
        }
        IconId::Roulette => {
            d.fill_circle(px(0.0), py(0.0), r * 0.78, 0.14);
            d.stroke_circle(px(0.0), py(0.0), r * 0.78, sw, 1.0);
            for i in 0..4 {
                let a = i as f32 * FRAC_PI_2;
                d.line(
                    px(a.cos() * 0.28),
                    py(a.sin() * 0.28),
                    px(a.cos() * 0.76),
                    py(a.sin() * 0.76),
                    sw * 0.75,
                    0.75,
                );
            }
            d.fill_circle(px(0.0), py(0.0), r * 0.26, 0.95);
        }
        IconId::Resolve | IconId::ColorWheels => {
            // Iconic triad color wheel circles (DaVinci Resolve nod)
            let cr = r * 0.36;
            d.fill_circle(px(0.0), py(-0.34), cr, 0.24);
            d.fill_circle(px(-0.34), py(0.28), cr, 0.24);
            d.fill_circle(px(0.34), py(0.28), cr, 0.24);
            d.stroke_circle(px(0.0), py(-0.34), cr, sw * 0.92, 1.0);
            d.stroke_circle(px(-0.34), py(0.28), cr, sw * 0.92, 1.0);
            d.stroke_circle(px(0.34), py(0.28), cr, sw * 0.92, 1.0);
        }
        IconId::Profiles => {
            d.fill_rr(px(-0.76), py(-0.76), px(-0.10), py(-0.10), r * 0.18, 0.26);
            d.stroke_rr(px(-0.76), py(-0.76), px(-0.10), py(-0.10), r * 0.18, sw * 0.92, 1.0);
            d.stroke_rr(px(0.10), py(-0.76), px(0.76), py(-0.10), r * 0.18, sw * 0.92, 1.0);
            d.stroke_rr(px(-0.76), py(0.10), px(-0.10), py(0.76), r * 0.18, sw * 0.92, 1.0);
            d.fill_rr(px(0.10), py(0.10), px(0.76), py(0.76), r * 0.18, 0.26);
            d.stroke_rr(px(0.10), py(0.10), px(0.76), py(0.76), r * 0.18, sw * 0.92, 1.0);
        }
        IconId::Workflow => {
            d.fill_tri(px(0.14), py(-0.82), px(-0.56), py(0.08), px(0.10), py(0.08), 0.96);
            d.fill_tri(px(-0.14), py(0.82), px(0.56), py(-0.08), px(-0.10), py(-0.08), 0.96);
        }
        IconId::Signature => {
            d.line(px(-0.62), py(0.32), px(0.36), py(-0.66), sw, 1.0);
            d.line(px(-0.22), py(0.60), px(0.66), py(-0.28), sw, 1.0);
            d.line(px(0.36), py(-0.66), px(0.66), py(-0.28), sw, 1.0);
            d.fill_tri(px(-0.66), py(0.66), px(-0.62), py(0.28), px(-0.22), py(0.58), 0.92);
            d.line(px(0.10), py(0.68), px(0.80), py(0.68), sw * 0.85, 0.8);
        }
        IconId::WriteWords => {
            d.line(px(-0.78), py(0.22), px(-0.46), py(-0.34), sw, 1.0);
            d.line(px(-0.46), py(-0.34), px(-0.18), py(0.22), sw, 1.0);
            d.line(px(-0.18), py(0.22), px(0.12), py(-0.26), sw, 1.0);
            d.line(px(0.12), py(-0.26), px(0.36), py(0.20), sw, 1.0);
            d.line(px(-0.78), py(0.62), px(0.78), py(0.62), sw * 0.85, 0.72);
            d.fill_circle(px(0.62), py(-0.22), r * 0.14, 0.95);
        }
        IconId::Trackpad => {
            d.fill_rr(px(-0.84), py(-0.62), px(0.84), py(0.62), r * 0.22, 0.16);
            d.stroke_rr(px(-0.84), py(-0.62), px(0.84), py(0.62), r * 0.22, sw, 1.0);
            d.line(px(-0.44), py(-0.60), px(-0.44), py(0.60), sw * 0.7, 0.55);
            d.line(px(0.44), py(-0.60), px(0.44), py(0.60), sw * 0.7, 0.55);
            d.fill_circle(px(0.0), py(0.0), r * 0.17, 0.95);
        }
        IconId::GestureWave => {
            d.fill_circle(px(-0.64), py(0.36), r * 0.13, 0.55);
            d.line(px(-0.64), py(0.36), px(-0.20), py(-0.44), sw * 1.05, 1.0);
            d.line(px(-0.20), py(-0.44), px(0.24), py(0.42), sw * 1.05, 1.0);
            d.line(px(0.24), py(0.42), px(0.68), py(-0.32), sw * 1.05, 1.0);
            d.fill_circle(px(0.68), py(-0.32), r * 0.18, 1.0);
        }
        IconId::Settings => {
            d.fill_circle(px(0.0), py(0.0), r * 0.34, 0.20);
            d.stroke_circle(px(0.0), py(0.0), r * 0.34, sw, 1.0);
            for i in 0..6 {
                let a = i as f32 * (TAU / 6.0);
                d.line(
                    px(a.cos() * 0.48),
                    py(a.sin() * 0.48),
                    px(a.cos() * 0.78),
                    py(a.sin() * 0.78),
                    sw * 1.25,
                    1.0,
                );
            }
        }
        IconId::Scissors => {
            d.stroke_circle(px(-0.46), py(-0.44), r * 0.26, sw * 0.92, 1.0);
            d.stroke_circle(px(-0.46), py(0.44), r * 0.26, sw * 0.92, 1.0);
            d.line(px(-0.22), py(-0.28), px(0.76), py(0.48), sw, 1.0);
            d.line(px(-0.22), py(0.28), px(0.76), py(-0.48), sw, 1.0);
        }
        IconId::SplitClip => {
            d.fill_rr(px(-0.80), py(-0.42), px(-0.18), py(0.42), r * 0.12, 0.22);
            d.stroke_rr(px(-0.80), py(-0.42), px(-0.18), py(0.42), r * 0.12, sw * 0.9, 1.0);
            d.fill_rr(px(0.18), py(-0.42), px(0.80), py(0.42), r * 0.12, 0.22);
            d.stroke_rr(px(0.18), py(-0.42), px(0.80), py(0.42), r * 0.12, sw * 0.9, 1.0);
            d.line(px(0.0), py(-0.78), px(0.0), py(0.78), sw, 1.0);
        }
        IconId::Trash => {
            d.fill_rr(px(-0.54), py(-0.34), px(0.54), py(0.74), r * 0.14, 0.18);
            d.stroke_rr(px(-0.54), py(-0.34), px(0.54), py(0.74), r * 0.14, sw * 0.92, 1.0);
            d.line(px(-0.74), py(-0.34), px(0.74), py(-0.34), sw, 1.0);
            d.line(px(-0.26), py(-0.62), px(0.26), py(-0.62), sw, 1.0);
            d.line(px(-0.18), py(-0.04), px(-0.18), py(0.44), sw * 0.8, 0.85);
            d.line(px(0.18), py(-0.04), px(0.18), py(0.44), sw * 0.8, 0.85);
        }
        IconId::Flag => {
            d.fill_rr(px(-0.38), py(-0.68), px(0.62), py(0.08), r * 0.10, 0.24);
            d.stroke_rr(px(-0.38), py(-0.68), px(0.62), py(0.08), r * 0.10, sw * 0.92, 1.0);
            d.line(px(-0.38), py(-0.70), px(-0.38), py(0.76), sw * 1.05, 1.0);
        }
        IconId::Sliders => {
            for (y, kx) in [(-0.48_f32, -0.26_f32), (0.0, 0.34), (0.48, -0.10)] {
                d.line(px(-0.74), py(y), px(0.74), py(y), sw * 0.88, 0.72);
                d.fill_circle(px(kx), py(y), r * 0.19, 1.0);
            }
        }
        IconId::Sparkles => {
            d.fill_tri(px(-0.06), py(-0.78), px(-0.22), py(-0.08), px(0.10), py(-0.08), 0.95);
            d.fill_tri(px(-0.06), py(0.62), px(-0.22), py(-0.08), px(0.10), py(-0.08), 0.95);
            d.fill_tri(px(-0.76), py(-0.08), px(-0.06), py(-0.24), px(-0.06), py(0.08), 0.95);
            d.fill_tri(px(0.64), py(-0.08), px(-0.06), py(-0.24), px(-0.06), py(0.08), 0.95);
            d.fill_circle(px(0.56), py(-0.56), r * 0.13, 0.9);
            d.fill_circle(px(0.52), py(0.46), r * 0.10, 0.8);
        }
        IconId::Film => {
            d.fill_rr(px(-0.78), py(-0.58), px(0.78), py(0.58), r * 0.16, 0.18);
            d.stroke_rr(px(-0.78), py(-0.58), px(0.78), py(0.58), r * 0.16, sw, 1.0);
            d.line(px(-0.38), py(-0.56), px(-0.38), py(0.56), sw * 0.75, 0.8);
            d.line(px(0.38), py(-0.56), px(0.38), py(0.56), sw * 0.75, 0.8);
            d.line(px(-0.76), py(0.0), px(-0.38), py(0.0), sw * 0.75, 0.8);
            d.line(px(0.38), py(0.0), px(0.76), py(0.0), sw * 0.75, 0.8);
        }
        IconId::Export => {
            d.line(px(0.0), py(0.24), px(0.0), py(-0.72), sw, 1.0);
            d.line(px(-0.36), py(-0.36), px(0.0), py(-0.74), sw, 1.0);
            d.line(px(0.36), py(-0.36), px(0.0), py(-0.74), sw, 1.0);
            d.line(px(-0.72), py(0.24), px(-0.72), py(0.68), sw, 1.0);
            d.line(px(-0.72), py(0.68), px(0.72), py(0.68), sw, 1.0);
            d.line(px(0.72), py(0.68), px(0.72), py(0.24), sw, 1.0);
        }
        IconId::Undo | IconId::ReopenTab => {
            draw_arc(d, px(0.06), py(0.06), r * 0.56, -PI * 0.85, PI * 0.65, 11, sw, 1.0);
            d.line(px(-0.46), py(-0.18), px(-0.62), py(-0.66), sw, 1.0);
            d.line(px(-0.46), py(-0.18), px(-0.02), py(-0.28), sw, 1.0);
        }
        IconId::Cursor => {
            d.fill_tri(px(-0.44), py(-0.72), px(-0.44), py(0.56), px(0.50), py(0.08), 0.25);
            d.line(px(-0.44), py(-0.72), px(-0.44), py(0.56), sw, 1.0);
            d.line(px(-0.44), py(-0.72), px(0.50), py(0.08), sw, 1.0);
            d.line(px(-0.44), py(0.56), px(0.0), py(0.24), sw, 1.0);
            d.line(px(0.0), py(0.24), px(0.50), py(0.08), sw, 1.0);
            d.line(px(0.0), py(0.24), px(0.28), py(0.72), sw, 1.0);
        }
        IconId::Folder => {
            d.fill_rr(px(-0.80), py(-0.34), px(0.80), py(0.62), r * 0.18, 0.20);
            d.stroke_rr(px(-0.80), py(-0.34), px(0.80), py(0.62), r * 0.18, sw, 1.0);
            d.line(px(-0.76), py(-0.36), px(-0.56), py(-0.62), sw, 1.0);
            d.line(px(-0.56), py(-0.62), px(-0.08), py(-0.62), sw, 1.0);
            d.line(px(-0.08), py(-0.62), px(0.12), py(-0.36), sw, 1.0);
        }
        IconId::Project => {
            d.fill_rr(px(-0.74), py(-0.58), px(0.74), py(0.58), r * 0.18, 0.18);
            d.stroke_rr(px(-0.74), py(-0.58), px(0.74), py(0.58), r * 0.18, sw, 1.0);
            d.fill_tri(px(-0.18), py(-0.28), px(-0.18), py(0.28), px(0.34), py(0.0), 0.95);
        }
        IconId::Grid => {
            for (x, y) in [(-0.42, -0.42), (0.42, -0.42), (-0.42, 0.42), (0.42, 0.42)] {
                d.fill_rr(px(x - 0.28), py(y - 0.28), px(x + 0.28), py(y + 0.28), r * 0.12, 0.20);
                d.stroke_rr(px(x - 0.28), py(y - 0.28), px(x + 0.28), py(y + 0.28), r * 0.12, sw * 0.85, 1.0);
            }
        }
        IconId::Download => {
            d.line(px(0.0), py(-0.70), px(0.0), py(0.22), sw, 1.0);
            d.line(px(-0.36), py(-0.12), px(0.0), py(0.26), sw, 1.0);
            d.line(px(0.36), py(-0.12), px(0.0), py(0.26), sw, 1.0);
            d.line(px(-0.72), py(0.30), px(-0.72), py(0.68), sw, 1.0);
            d.line(px(-0.72), py(0.68), px(0.72), py(0.68), sw, 1.0);
            d.line(px(0.72), py(0.68), px(0.72), py(0.30), sw, 1.0);
        }
        IconId::Clock => {
            d.fill_circle(px(0.0), py(0.0), r * 0.74, 0.16);
            d.stroke_circle(px(0.0), py(0.0), r * 0.74, sw, 1.0);
            d.line(px(0.0), py(-0.42), px(0.0), py(0.02), sw, 1.0);
            d.line(px(0.0), py(0.02), px(0.34), py(0.20), sw, 1.0);
        }
        IconId::Bookmark => {
            d.fill_rr(px(-0.48), py(-0.74), px(0.48), py(0.38), r * 0.12, 0.22);
            d.line(px(-0.48), py(-0.74), px(0.48), py(-0.74), sw, 1.0);
            d.line(px(-0.48), py(-0.74), px(-0.48), py(0.72), sw, 1.0);
            d.line(px(0.48), py(-0.74), px(0.48), py(0.72), sw, 1.0);
            d.line(px(-0.48), py(0.72), px(0.0), py(0.32), sw, 1.0);
            d.line(px(0.0), py(0.32), px(0.48), py(0.72), sw, 1.0);
        }
        IconId::Globe => {
            d.fill_circle(px(0.0), py(0.0), r * 0.74, 0.14);
            d.stroke_circle(px(0.0), py(0.0), r * 0.74, sw, 1.0);
            d.line(px(-0.74), py(0.0), px(0.74), py(0.0), sw * 0.78, 0.82);
            d.stroke_rr(px(-0.34), py(-0.74), px(0.34), py(0.74), r * 0.34, sw * 0.78, 0.82);
        }
        IconId::Mic => {
            d.fill_rr(px(-0.28), py(-0.74), px(0.28), py(0.14), r * 0.28, 0.24);
            d.stroke_rr(px(-0.28), py(-0.74), px(0.28), py(0.14), r * 0.28, sw, 1.0);
            draw_arc(d, px(0.0), py(-0.10), r * 0.56, 0.15, PI - 0.15, 8, sw * 0.9, 1.0);
            d.line(px(0.0), py(0.46), px(0.0), py(0.76), sw, 1.0);
            d.line(px(-0.32), py(0.76), px(0.32), py(0.76), sw, 1.0);
        }
        IconId::MicOff => {
            d.fill_rr(px(-0.28), py(-0.72), px(0.28), py(0.12), r * 0.28, 0.18);
            d.stroke_rr(px(-0.28), py(-0.72), px(0.28), py(0.12), r * 0.28, sw * 0.92, 1.0);
            draw_arc(d, px(0.0), py(-0.10), r * 0.54, 0.2, PI - 0.2, 8, sw * 0.86, 0.85);
            d.line(px(0.0), py(0.44), px(0.0), py(0.74), sw * 0.9, 0.9);
            d.line(px(-0.62), py(-0.64), px(0.62), py(0.64), sw * 1.05, 1.0);
        }
        IconId::Headphones => {
            draw_arc(d, px(0.0), py(0.06), r * 0.66, PI, TAU, 10, sw, 1.0);
            d.fill_rr(px(-0.80), py(0.04), px(-0.44), py(0.66), r * 0.14, 0.95);
            d.fill_rr(px(0.44), py(0.04), px(0.80), py(0.66), r * 0.14, 0.95);
        }
        IconId::Snip => {
            d.stroke_rr(px(-0.56), py(-0.56), px(0.56), py(0.56), r * 0.10, sw * 0.9, 0.72);
            d.line(px(-0.82), py(-0.56), px(-0.34), py(-0.56), sw * 1.05, 1.0);
            d.line(px(-0.56), py(-0.82), px(-0.56), py(-0.34), sw * 1.05, 1.0);
            d.line(px(0.34), py(0.56), px(0.82), py(0.56), sw * 1.05, 1.0);
            d.line(px(0.56), py(0.34), px(0.56), py(0.82), sw * 1.05, 1.0);
        }
        IconId::Clipboard => {
            d.fill_rr(px(-0.58), py(-0.56), px(0.58), py(0.76), r * 0.16, 0.18);
            d.stroke_rr(px(-0.58), py(-0.56), px(0.58), py(0.76), r * 0.16, sw, 1.0);
            d.fill_rr(px(-0.28), py(-0.76), px(0.28), py(-0.42), r * 0.12, 0.95);
            d.line(px(-0.28), py(0.0), px(0.28), py(0.0), sw * 0.8, 0.8);
            d.line(px(-0.28), py(0.32), px(0.18), py(0.32), sw * 0.8, 0.8);
        }
        IconId::Smile => {
            d.fill_circle(px(0.0), py(0.0), r * 0.74, 0.16);
            d.stroke_circle(px(0.0), py(0.0), r * 0.74, sw, 1.0);
            d.fill_circle(px(-0.26), py(-0.18), r * 0.10, 1.0);
            d.fill_circle(px(0.26), py(-0.18), r * 0.10, 1.0);
            draw_arc(d, px(0.0), py(0.02), r * 0.40, 0.35, PI - 0.35, 8, sw * 0.92, 1.0);
        }
        IconId::Lock => {
            d.fill_rr(px(-0.58), py(-0.10), px(0.58), py(0.74), r * 0.18, 0.24);
            d.stroke_rr(px(-0.58), py(-0.10), px(0.58), py(0.74), r * 0.18, sw, 1.0);
            draw_arc(d, px(0.0), py(-0.18), r * 0.36, PI, TAU, 9, sw, 1.0);
            d.line(px(-0.36), py(-0.18), px(-0.36), py(-0.10), sw, 1.0);
            d.line(px(0.36), py(-0.18), px(0.36), py(-0.10), sw, 1.0);
            d.fill_circle(px(0.0), py(0.30), r * 0.11, 1.0);
        }
        IconId::Window => {
            d.fill_rr(px(-0.76), py(-0.58), px(0.76), py(0.58), r * 0.16, 0.16);
            d.stroke_rr(px(-0.76), py(-0.58), px(0.76), py(0.58), r * 0.16, sw, 1.0);
            d.line(px(0.0), py(-0.56), px(0.0), py(0.56), sw * 0.85, 0.9);
            d.fill_rr(px(-0.74), py(-0.56), px(0.0), py(0.56), r * 0.10, 0.24);
        }
        IconId::Desktop => {
            d.fill_rr(px(-0.78), py(-0.58), px(0.78), py(0.36), r * 0.16, 0.18);
            d.stroke_rr(px(-0.78), py(-0.58), px(0.78), py(0.36), r * 0.16, sw, 1.0);
            d.line(px(0.0), py(0.36), px(0.0), py(0.68), sw, 1.0);
            d.line(px(-0.42), py(0.68), px(0.42), py(0.68), sw, 1.0);
        }
        IconId::Search => {
            d.fill_circle(px(-0.16), py(-0.16), r * 0.50, 0.16);
            d.stroke_circle(px(-0.16), py(-0.16), r * 0.50, sw, 1.0);
            d.line(px(0.22), py(0.22), px(0.72), py(0.72), sw * 1.12, 1.0);
        }
        IconId::Keyboard => {
            d.fill_rr(px(-0.82), py(-0.48), px(0.82), py(0.48), r * 0.18, 0.18);
            d.stroke_rr(px(-0.82), py(-0.48), px(0.82), py(0.48), r * 0.18, sw, 1.0);
            for kx in [-0.46, -0.15, 0.15, 0.46] {
                d.fill_circle(px(kx), py(-0.14), r * 0.08, 0.9);
            }
            d.line(px(-0.40), py(0.18), px(0.40), py(0.18), sw * 0.85, 0.92);
        }
        IconId::Sun => {
            d.fill_circle(px(0.0), py(0.0), r * 0.38, 0.92);
            for i in 0..8 {
                let a = i as f32 * (TAU / 8.0);
                d.line(
                    px(a.cos() * 0.58),
                    py(a.sin() * 0.58),
                    px(a.cos() * 0.84),
                    py(a.sin() * 0.84),
                    sw,
                    1.0,
                );
            }
        }
        IconId::SeekFwd => {
            d.fill_tri(px(-0.70), py(-0.48), px(-0.70), py(0.48), px(-0.04), py(0.0), 0.95);
            d.fill_tri(px(0.02), py(-0.48), px(0.02), py(0.48), px(0.68), py(0.0), 0.95);
        }
        IconId::SeekBack => {
            d.fill_tri(px(0.70), py(-0.48), px(0.70), py(0.48), px(0.04), py(0.0), 0.95);
            d.fill_tri(px(-0.02), py(-0.48), px(-0.02), py(0.48), px(-0.68), py(0.0), 0.95);
        }
        IconId::Rocket => {
            d.fill_tri(px(0.0), py(-0.78), px(-0.34), py(0.24), px(0.34), py(0.24), 0.24);
            d.line(px(0.0), py(-0.76), px(-0.34), py(0.24), sw, 1.0);
            d.line(px(0.0), py(-0.76), px(0.34), py(0.24), sw, 1.0);
            d.line(px(-0.34), py(0.24), px(0.34), py(0.24), sw, 1.0);
            d.line(px(-0.34), py(0.08), px(-0.62), py(0.42), sw * 0.9, 1.0);
            d.line(px(0.34), py(0.08), px(0.62), py(0.42), sw * 0.9, 1.0);
            d.fill_circle(px(0.0), py(-0.16), r * 0.13, 0.95);
            d.line(px(-0.14), py(0.48), px(0.0), py(0.76), sw * 0.9, 0.85);
            d.line(px(0.14), py(0.48), px(0.0), py(0.76), sw * 0.9, 0.85);
        }
        IconId::Star => {
            d.fill_tri(px(0.0), py(-0.74), px(-0.42), py(0.56), px(0.42), py(0.56), 0.18);
            for i in 0..5 {
                let a0 = -FRAC_PI_2 + i as f32 * (TAU / 5.0);
                let a1 = a0 + TAU * 0.4;
                d.line(
                    px(a0.cos() * 0.72),
                    py(a0.sin() * 0.72),
                    px(a1.cos() * 0.72),
                    py(a1.sin() * 0.72),
                    sw * 0.85,
                    1.0,
                );
            }
        }
    }
}
