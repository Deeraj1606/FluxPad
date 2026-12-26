use crate::resolve::{default_resolve_pages, page_key, ResolvePage, ResolvePageConfig};
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, path::PathBuf};

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Zones {
    pub left: f32,
    pub right: f32,
    pub top: f32,
    pub bottom: f32,
}

impl Default for Zones {
    fn default() -> Self {
        Self {
            left: 0.12,
            right: 0.12,
            top: 0.20,
            bottom: 0.15,
        }
    }
}

impl Zones {
    pub fn sanitize(&mut self) {
        self.left = self.left.clamp(0.02, 0.80);
        self.right = self.right.clamp(0.02, (0.92 - self.left).max(0.02));
        self.top = self.top.clamp(0.02, 0.80);
        self.bottom = self.bottom.clamp(0.02, (0.92 - self.top).max(0.02));
    }

    pub fn valid(self) -> bool {
        [self.left, self.right, self.top, self.bottom]
            .iter()
            .all(|v| v.is_finite() && *v >= 0.02 && *v <= 0.80)
            && self.left + self.right <= 0.94
            && self.top + self.bottom <= 0.94
    }

    pub fn at(self, p: Point) -> Zone {
        if p.x < self.left {
            Zone::Left
        } else if p.x > 1.0 - self.right {
            Zone::Right
        } else if p.y < self.top {
            Zone::Top
        } else if p.y > 1.0 - self.bottom {
            Zone::Bottom
        } else {
            Zone::Centre
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zone {
    Top,
    Bottom,
    Left,
    Right,
    Centre,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum SnapDir {
    Left,
    Right,
    Maximize,
    Minimize,
}

impl SnapDir {
    pub fn label(self) -> &'static str {
        match self {
            Self::Left => "Snap left",
            Self::Right => "Snap right",
            Self::Maximize => "Maximize",
            Self::Minimize => "Minimize",
        }
    }

    pub fn hotkey(self) -> &'static str {
        match self {
            Self::Left => "Win+Left",
            Self::Right => "Win+Right",
            Self::Maximize => "Win+Up",
            Self::Minimize => "Win+Down",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Action {
    Launch { program: String, args: Vec<String> },
    Volume(i32),
    Brightness(i32),
    VolumeSet(i32),
    BrightnessSet(i32),
    Pause,
    Play,
    TogglePlayback,
    ToggleMute,
    Screenshot,
    Seek(i32),
    Hotkey { combo: String, name: String },
    TypeText { text: String, name: String },
    OpenUrl { url: String, name: String },
    ToggleMicMute,
    MuteActiveApp,
    SwitchAudioOutput,
    VirtualDesktop(i32),
    ZoomStep(i32),
    ScrollH(i32),
    RunWorkflow { id: String, name: String },
    PasteSignature { name: String, auto_paste: bool },
    WriteWords,
    OpenRoulette,
    SwitchResolvePage(ResolvePage),
    OpenResolvePageSwitcher,
    OpenResolveHome,
    OpenResolveRecentProjects,
    OpenResolveItem {
        name: String,
        folder: String,
        is_folder: bool,
    },
    LockPc,
    ShowDesktop,
    TaskView,
    SnipScreen,
    ClipboardHistory,
    EmojiPicker,
    ToggleDarkMode,
    SnapWindow(SnapDir),
    None,
}

impl Default for Action {
    fn default() -> Self {
        Self::None
    }
}

impl Action {
    pub fn label(&self) -> String {
        match self {
            Action::Launch { program, .. } => {
                if program.trim().is_empty() {
                    "Open app".into()
                } else if program.to_lowercase().contains("antigravity") {
                    "Antigravity".into()
                } else if program.to_lowercase().contains("resolve") {
                    "DaVinci Resolve".into()
                } else {
                    std::path::Path::new(program)
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .filter(|s| !s.is_empty())
                        .unwrap_or("Open app")
                        .to_string()
                }
            }
            Action::Volume(v) if *v >= 0 => format!("Volume +{v}%"),
            Action::Volume(v) => format!("Volume {v}%"),
            Action::VolumeSet(v) => format!("Volume {v}%"),
            Action::Brightness(v) if *v >= 0 => format!("Brightness +{v}%"),
            Action::Brightness(v) => format!("Brightness {v}%"),
            Action::BrightnessSet(v) => format!("Brightness {v}%"),
            Action::Pause => "Pause".into(),
            Action::Play => "Play".into(),
            Action::TogglePlayback => "Play / Pause".into(),
            Action::ToggleMute => "Mute".into(),
            Action::Screenshot => "Screenshot".into(),
            Action::Seek(v) if *v >= 0 => format!("Seek +{v}s"),
            Action::Seek(v) => format!("Seek {v}s"),
            Action::Hotkey { combo, name } => {
                if !name.trim().is_empty() {
                    name.trim().to_string()
                } else if !combo.trim().is_empty() {
                    combo.trim().to_string()
                } else {
                    "Hotkey".into()
                }
            }
            Action::TypeText { text, name } => {
                if !name.trim().is_empty() {
                    name.trim().to_string()
                } else if !text.trim().is_empty() {
                    text.chars().take(16).collect()
                } else {
                    "Type text".into()
                }
            }
            Action::OpenUrl { url, name } => {
                if !name.trim().is_empty() {
                    name.trim().to_string()
                } else if !url.trim().is_empty() {
                    url.trim().to_string()
                } else {
                    "Open URL".into()
                }
            }
            Action::ToggleMicMute => "Mic mute".into(),
            Action::MuteActiveApp => "Mute tab".into(),
            Action::SwitchAudioOutput => "Audio out".into(),
            Action::VirtualDesktop(d) if *d < 0 => "Prev desktop".into(),
            Action::VirtualDesktop(_) => "Next desktop".into(),
            Action::ZoomStep(n) if *n >= 0 => "Zoom in".into(),
            Action::ZoomStep(_) => "Zoom out".into(),
            Action::ScrollH(n) if *n >= 0 => "Scroll right".into(),
            Action::ScrollH(_) => "Scroll left".into(),
            Action::RunWorkflow { name, .. } => {
                if name.trim().is_empty() {
                    "Workflow".into()
                } else {
                    name.trim().to_string()
                }
            }
            Action::PasteSignature { name, .. } => {
                if name.trim().is_empty() {
                    "Signature".into()
                } else {
                    name.trim().to_string()
                }
            }
            Action::WriteWords => "Write words".into(),
            Action::OpenRoulette => "Roulette".into(),
            Action::SwitchResolvePage(p) => p.label().into(),
            Action::OpenResolvePageSwitcher => "Pages".into(),
            Action::OpenResolveHome => "Folders".into(),
            Action::OpenResolveRecentProjects => "Recent".into(),
            Action::OpenResolveItem { name, .. } => name.clone(),
            Action::LockPc => "Lock PC".into(),
            Action::ShowDesktop => "Desktop".into(),
            Action::TaskView => "Task View".into(),
            Action::SnipScreen => "Snip".into(),
            Action::ClipboardHistory => "Clipboard".into(),
            Action::EmojiPicker => "Emoji".into(),
            Action::ToggleDarkMode => "Dark mode".into(),
            Action::SnapWindow(dir) => dir.label().into(),
            Action::None => "Empty".into(),
        }
    }

    pub fn short_label(&self, muted: Option<bool>) -> String {
        match self {
            Action::ToggleMute if muted == Some(true) => "Unmute".into(),
            Action::ToggleMute => "Mute".into(),
            _ => self.label(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Template {
    pub name: String,
    pub points: Vec<Point>,
    pub tolerance: f32,
    pub action: Action,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct RouletteSlot {
    pub label: String,
    pub action: Action,
    pub accent: Option<[u8; 3]>,
    pub icon: Option<String>,
}

impl Default for RouletteSlot {
    fn default() -> Self {
        Self {
            label: String::new(),
            action: Action::None,
            accent: None,
            icon: None,
        }
    }
}

impl RouletteSlot {
    pub fn new(label: &str, action: Action) -> Self {
        Self {
            label: label.into(),
            action,
            accent: None,
            icon: None,
        }
    }

    pub fn display_label(&self) -> String {
        if !self.label.trim().is_empty() {
            self.label.trim().to_string()
        } else {
            self.action.label()
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum SideMode {
    Brightness,
    Volume,
    TimelineZoom,
    HorizontalScroll,
    None,
}

impl SideMode {
    pub const ALL: [Self; 5] = [
        Self::Brightness,
        Self::Volume,
        Self::TimelineZoom,
        Self::HorizontalScroll,
        Self::None,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Brightness => "Brightness",
            Self::Volume => "Volume",
            Self::TimelineZoom => "Timeline zoom",
            Self::HorizontalScroll => "Horizontal scroll",
            Self::None => "Disabled",
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum BottomMode {
    MediaSeek,
    FrameStep,
    JklShuttle,
    HorizontalScroll,
    None,
}

impl BottomMode {
    pub const ALL: [Self; 5] = [
        Self::MediaSeek,
        Self::FrameStep,
        Self::JklShuttle,
        Self::HorizontalScroll,
        Self::None,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::MediaSeek => "Media seek",
            Self::FrameStep => "Frame step (Left / Right)",
            Self::JklShuttle => "J / K / L shuttle",
            Self::HorizontalScroll => "Horizontal scroll",
            Self::None => "Disabled",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct AppProfile {
    pub id: String,
    pub name: String,
    pub exe_patterns: Vec<String>,
    pub enabled: bool,
    pub zones: Zones,
    pub shortcuts: Vec<Action>,
    pub roulette: Vec<RouletteSlot>,
    pub left_mode: SideMode,
    pub right_mode: SideMode,
    pub bottom_mode: BottomMode,
    pub gestures: Vec<Template>,
    pub resolve_pages: HashMap<String, ResolvePageConfig>,
}

impl Default for AppProfile {
    fn default() -> Self {
        Self::global_default()
    }
}

fn hk(name: &str, combo: &str) -> Action {
    Action::Hotkey {
        combo: combo.into(),
        name: name.into(),
    }
}

impl AppProfile {
    pub fn sanitize(&mut self) {
        self.zones.sanitize();
        while self.shortcuts.len() < 4 {
            self.shortcuts.push(Action::None);
        }
        self.shortcuts.truncate(4);
        // Dynamic Roulette: allow 1..=12 slots (NO forced 10!)
        if self.roulette.is_empty() {
            self.roulette.push(RouletteSlot::new("Write words", Action::WriteWords));
        }
        if self.roulette.len() > 12 {
            self.roulette.truncate(12);
        }
        if self.id == "davinci-resolve" {
            if self.resolve_pages.is_empty() {
                self.resolve_pages = default_resolve_pages();
            }
            for page in ResolvePage::ALL {
                let k = page_key(page).to_string();
                self.resolve_pages
                    .entry(k)
                    .or_insert_with(|| ResolvePageConfig::for_page(page))
                    .sanitize(page);
            }
        }
    }

    pub fn is_global(&self) -> bool {
        self.id == "global" || self.exe_patterns.is_empty()
    }

    pub fn is_resolve(&self) -> bool {
        self.id == "davinci-resolve"
    }

    pub fn matches_exe(&self, exe: &str) -> bool {
        if !self.enabled || self.exe_patterns.is_empty() || exe.trim().is_empty() {
            return false;
        }
        let low = exe.to_ascii_lowercase();
        self.exe_patterns
            .iter()
            .any(|p| !p.trim().is_empty() && low.contains(&p.trim().to_ascii_lowercase()))
    }

    pub fn roulette_for_resolve_page(&self, page: ResolvePage) -> Vec<RouletteSlot> {
        if let Some(cfg) = self.resolve_pages.get(page_key(page)) {
            if !cfg.roulette.is_empty() {
                return cfg.roulette.clone();
            }
        }
        page.default_roulette()
    }

    pub fn resolve_page_mut(&mut self, page: ResolvePage) -> &mut ResolvePageConfig {
        let k = page_key(page).to_string();
        self.resolve_pages
            .entry(k)
            .or_insert_with(|| ResolvePageConfig::for_page(page))
    }

    /// Global Top Dock (Alt + 1 finger on Top) — locked across every application!
    /// Always defaults to: Screenshot, Mute, Play/Pause, Open Antigravity.
    pub fn default_top_dock() -> Vec<Action> {
        let mut launch = Action::Launch {
            program: String::new(),
            args: vec![],
        };
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            let exe = PathBuf::from(local).join("Programs/antigravity/Antigravity.exe");
            if exe.exists() {
                launch = Action::Launch {
                    program: exe.to_string_lossy().into(),
                    args: vec![],
                };
            }
        }
        vec![
            Action::Screenshot,
            Action::ToggleMute,
            Action::TogglePlayback,
            launch,
        ]
    }

    pub fn global_default() -> Self {
        Self {
            id: "global".into(),
            name: "Global (Default)".into(),
            exe_patterns: vec![],
            enabled: true,
            zones: Zones::default(),
            shortcuts: Self::default_top_dock(),
            // Lean, genuinely useful default wheel (4 slots — add/remove 1..=12 anytime!)
            roulette: vec![
                RouletteSlot::new("Write words", Action::WriteWords),
                RouletteSlot::new("Mic mute", Action::ToggleMicMute),
                RouletteSlot::new("Snip", Action::SnipScreen),
                RouletteSlot::new("Clipboard", Action::ClipboardHistory),
            ],
            left_mode: SideMode::Brightness,
            right_mode: SideMode::Volume,
            bottom_mode: BottomMode::MediaSeek,
            gestures: vec![],
            resolve_pages: HashMap::new(),
        }
    }

    pub fn davinci_resolve() -> Self {
        Self {
            id: "davinci-resolve".into(),
            name: "DaVinci Resolve".into(),
            exe_patterns: vec!["resolve.exe".into()],
            enabled: true,
            zones: Zones::default(),
            shortcuts: ResolvePage::Edit.default_shortcuts().to_vec(),
            roulette: ResolvePage::Edit.default_roulette(),
            left_mode: SideMode::TimelineZoom,
            right_mode: SideMode::Volume,
            bottom_mode: BottomMode::FrameStep,
            gestures: vec![],
            resolve_pages: default_resolve_pages(),
        }
    }

    pub fn premiere_pro() -> Self {
        Self {
            id: "premiere-pro".into(),
            name: "Premiere Pro".into(),
            exe_patterns: vec!["adobe premiere pro.exe".into()],
            enabled: true,
            zones: Zones::default(),
            shortcuts: vec![
                hk("Razor", "Ctrl+K"),
                hk("Select", "V"),
                hk("Undo", "Ctrl+Z"),
                hk("Fit", "\\"),
            ],
            roulette: vec![
                RouletteSlot::new("Add edit", hk("Add edit", "Ctrl+K")),
                RouletteSlot::new("Ripple del", hk("Ripple delete", "Shift+Delete")),
                RouletteSlot::new("Mark in", hk("Mark in", "I")),
                RouletteSlot::new("Mark out", hk("Mark out", "O")),
                RouletteSlot::new("Play", hk("Play / Pause", "Space")),
                RouletteSlot::new("Export", hk("Export media", "Ctrl+M")),
            ],
            left_mode: SideMode::TimelineZoom,
            right_mode: SideMode::Volume,
            bottom_mode: BottomMode::FrameStep,
            gestures: vec![],
            resolve_pages: HashMap::new(),
        }
    }

    pub fn vscode() -> Self {
        Self {
            id: "vscode".into(),
            name: "VS Code".into(),
            exe_patterns: vec!["code.exe".into()],
            enabled: true,
            zones: Zones::default(),
            shortcuts: vec![
                hk("Palette", "Ctrl+Shift+P"),
                hk("Terminal", "Ctrl+`"),
                hk("Search", "Ctrl+Shift+F"),
                hk("Sidebar", "Ctrl+B"),
            ],
            roulette: vec![
                RouletteSlot::new("Quick open", hk("Quick open", "Ctrl+P")),
                RouletteSlot::new("Palette", hk("Command palette", "Ctrl+Shift+P")),
                RouletteSlot::new("Terminal", hk("Toggle terminal", "Ctrl+`")),
                RouletteSlot::new("Format", hk("Format file", "Shift+Alt+F")),
                RouletteSlot::new("Search", hk("Find in files", "Ctrl+Shift+F")),
            ],
            left_mode: SideMode::Brightness,
            right_mode: SideMode::Volume,
            bottom_mode: BottomMode::HorizontalScroll,
            gestures: vec![],
            resolve_pages: HashMap::new(),
        }
    }

    pub fn browser() -> Self {
        Self {
            id: "browser".into(),
            name: "Web Browser".into(),
            exe_patterns: vec![
                "chrome.exe".into(),
                "msedge.exe".into(),
                "firefox.exe".into(),
                "brave.exe".into(),
                "opera.exe".into(),
                "arc.exe".into(),
            ],
            enabled: true,
            zones: Zones::default(),
            shortcuts: vec![
                hk("Reopen", "Ctrl+Shift+T"),
                Action::MuteActiveApp,
                hk("Find", "Ctrl+F"),
                hk("Bookmark", "Ctrl+D"),
            ],
            // Practical browser essentials — NO prev/next tab clutter!
            roulette: vec![
                RouletteSlot::new("Reopen tab", hk("Reopen closed tab", "Ctrl+Shift+T")),
                RouletteSlot::new("Mute tab", Action::MuteActiveApp),
                RouletteSlot::new("Downloads", hk("Downloads", "Ctrl+J")),
                RouletteSlot::new("History", hk("History", "Ctrl+H")),
                RouletteSlot::new("Bookmark", hk("Bookmark page", "Ctrl+D")),
            ],
            left_mode: SideMode::Brightness,
            right_mode: SideMode::Volume,
            bottom_mode: BottomMode::MediaSeek,
            gestures: vec![],
            resolve_pages: HashMap::new(),
        }
    }

    pub fn builtins() -> Vec<Self> {
        vec![
            Self::global_default(),
            Self::davinci_resolve(),
            Self::premiere_pro(),
            Self::vscode(),
            Self::browser(),
        ]
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Condition {
    ActiveAppContains(String),
    WindowTitleContains(String),
    MediaIsPlaying,
    AudioIsMuted,
    MicIsMuted,
    VolumeAbove(i32),
    VolumeBelow(i32),
    OnBattery,
    TimeBetween { start_hour: u8, end_hour: u8 },
    FlagSet(String),
}

impl Condition {
    pub fn summary(&self) -> String {
        match self {
            Condition::ActiveAppContains(s) => format!("Active app contains \"{s}\""),
            Condition::WindowTitleContains(s) => format!("Window title contains \"{s}\""),
            Condition::MediaIsPlaying => "Media is playing".into(),
            Condition::AudioIsMuted => "Audio is muted".into(),
            Condition::MicIsMuted => "Microphone is muted".into(),
            Condition::VolumeAbove(v) => format!("Volume > {v}%"),
            Condition::VolumeBelow(v) => format!("Volume < {v}%"),
            Condition::OnBattery => "Running on battery".into(),
            Condition::TimeBetween {
                start_hour,
                end_hour,
            } => format!("Time between {start_hour:02}:00 and {end_hour:02}:00"),
            Condition::FlagSet(s) => format!("Flag \"{s}\" is ON"),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum WorkflowStep {
    Do(Action),
    DelayMs(u64),
    Notify(String),
    SetFlag { name: String, value: bool },
    ToggleFlag(String),
    If {
        condition: Condition,
        then_steps: Vec<WorkflowStep>,
        else_steps: Vec<WorkflowStep>,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Workflow {
    pub id: String,
    pub name: String,
    pub description: String,
    pub steps: Vec<WorkflowStep>,
}

impl Default for Workflow {
    fn default() -> Self {
        Self {
            id: "new-workflow".into(),
            name: "New workflow".into(),
            description: String::new(),
            steps: vec![WorkflowStep::Notify("Workflow completed".into())],
        }
    }
}

impl Workflow {
    pub fn starters() -> Vec<Self> {
        vec![
            Self {
                id: "focus-mode".into(),
                name: "Focus mode".into(),
                description: "Drops volume, toggles a focus flag, and shows a calm toast.".into(),
                steps: vec![
                    WorkflowStep::ToggleFlag("focus".into()),
                    WorkflowStep::If {
                        condition: Condition::FlagSet("focus".into()),
                        then_steps: vec![
                            WorkflowStep::Do(Action::VolumeSet(20)),
                            WorkflowStep::Notify("Focus mode on · Volume 20%".into()),
                        ],
                        else_steps: vec![
                            WorkflowStep::Do(Action::VolumeSet(60)),
                            WorkflowStep::Notify("Focus mode off · Volume 60%".into()),
                        ],
                    },
                ],
            },
            Self {
                id: "resolve-cut-mark".into(),
                name: "Resolve cut & mark".into(),
                description: "Splits the clip at playhead (Ctrl+B), pauses briefly, and drops a marker (M).".into(),
                steps: vec![
                    WorkflowStep::Do(hk("Split clip", "Ctrl+B")),
                    WorkflowStep::DelayMs(60),
                    WorkflowStep::Do(hk("Add marker", "M")),
                    WorkflowStep::Notify("Split & marked".into()),
                ],
            },
            Self {
                id: "night-comfort".into(),
                name: "Night comfort".into(),
                description: "Dims display & softens volume after 20:00; brightens during the day.".into(),
                steps: vec![WorkflowStep::If {
                    condition: Condition::TimeBetween {
                        start_hour: 20,
                        end_hour: 6,
                    },
                    then_steps: vec![
                        WorkflowStep::Do(Action::BrightnessSet(28)),
                        WorkflowStep::Do(Action::VolumeSet(22)),
                        WorkflowStep::Notify("Night comfort applied".into()),
                    ],
                    else_steps: vec![
                        WorkflowStep::Do(Action::BrightnessSet(78)),
                        WorkflowStep::Notify("Daylight brightness applied".into()),
                    ],
                }],
            },
            Self {
                id: "call-ready".into(),
                name: "Call ready".into(),
                description: "Toggles microphone mute and ensures speaker volume is audible.".into(),
                steps: vec![
                    WorkflowStep::Do(Action::ToggleMicMute),
                    WorkflowStep::If {
                        condition: Condition::VolumeBelow(45),
                        then_steps: vec![WorkflowStep::Do(Action::VolumeSet(55))],
                        else_steps: vec![],
                    },
                ],
            },
        ]
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct TextSnippet {
    pub label: String,
    pub text: String,
}

impl TextSnippet {
    pub fn starters() -> Vec<Self> {
        vec![
            Self {
                label: "Email sign-off".into(),
                text: "Best regards,".into(),
            },
            Self {
                label: "Quick thanks".into(),
                text: "Thank you for the update!".into(),
            },
            Self {
                label: "Resolve note".into(),
                text: "Color grade pass — needs review".into(),
            },
        ]
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum AccentTheme {
    Ocean,
    Indigo,
    Emerald,
    Amber,
    Rose,
    Graphite,
}

impl AccentTheme {
    pub const ALL: [Self; 6] = [
        Self::Ocean,
        Self::Indigo,
        Self::Emerald,
        Self::Amber,
        Self::Rose,
        Self::Graphite,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Ocean => "Ocean blue",
            Self::Indigo => "Royal indigo",
            Self::Emerald => "Mint emerald",
            Self::Amber => "Studio amber",
            Self::Rose => "Velvet rose",
            Self::Graphite => "Graphite",
        }
    }

    pub fn rgb(self, dark: bool) -> [u8; 3] {
        match (self, dark) {
            (Self::Ocean, true) => [56, 152, 255],
            (Self::Ocean, false) => [0, 113, 227],
            (Self::Indigo, true) => [124, 134, 255],
            (Self::Indigo, false) => [84, 72, 214],
            (Self::Emerald, true) => [48, 209, 138],
            (Self::Emerald, false) => [14, 118, 72],
            (Self::Amber, true) => [255, 180, 56],
            (Self::Amber, false) => [152, 82, 0],
            (Self::Rose, true) => [255, 104, 132],
            (Self::Rose, false) => [196, 32, 66],
            (Self::Graphite, true) => [190, 194, 204],
            (Self::Graphite, false) => [72, 76, 86],
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum GlassStyle {
    Regular,
    Clear,
    Frosted,
    Tinted,
}

impl GlassStyle {
    pub const ALL: [Self; 4] = [Self::Regular, Self::Clear, Self::Frosted, Self::Tinted];

    pub fn label(self) -> &'static str {
        match self {
            Self::Regular => "Regular glass",
            Self::Clear => "Clear lens",
            Self::Frosted => "Frosted solid",
            Self::Tinted => "Accent tinted",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Regular => "Balanced translucency with live desktop blur",
            Self::Clear => "Lighter glass tint over crisp wallpapers and video",
            Self::Frosted => "Higher opacity matte surface for bright screens",
            Self::Tinted => "Subtle tint drawn from your chosen accent theme",
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum UiDensity {
    Compact,
    Comfortable,
    Spacious,
}

impl UiDensity {
    pub const ALL: [Self; 3] = [Self::Compact, Self::Comfortable, Self::Spacious];

    pub fn label(self) -> &'static str {
        match self {
            Self::Compact => "Compact",
            Self::Comfortable => "Comfortable",
            Self::Spacious => "Spacious",
        }
    }

    pub fn pad(self) -> f32 {
        match self {
            Self::Compact => 10.0,
            Self::Comfortable => 14.0,
            Self::Spacious => 18.0,
        }
    }

    pub fn gap(self) -> f32 {
        match self {
            Self::Compact => 7.0,
            Self::Comfortable => 10.0,
            Self::Spacious => 14.0,
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum RouletteTrigger {
    AltTwoFingers,
    AltCtrl,
}

impl RouletteTrigger {
    pub const ALL: [Self; 2] = [Self::AltTwoFingers, Self::AltCtrl];

    pub fn label(self) -> &'static str {
        match self {
            Self::AltTwoFingers => "Alt + 2 fingers in centre",
            Self::AltCtrl => "Alt + Ctrl + 1 finger",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub seek_first: i32,
    pub seek_repeat: i32,
    pub seek_interval_ms: u64,
    pub dwell_ms: u64,
    pub zones: Zones,
    pub movement: f32,
    pub noise: f32,
    pub smoothing: f32,
    pub volume_step: i32,
    pub brightness_step: i32,
    pub forward_seconds: i32,
    pub x_min: i32,
    pub x_max: i32,
    pub y_min: i32,
    pub y_max: i32,
    #[serde(default = "default_true")]
    pub auto_bounds: bool,
    pub shortcuts: Vec<Action>,
    pub gestures: Vec<Template>,
    pub enabled: bool,
    pub overlay_enabled: bool,
    pub toast_enabled: bool,
    pub overlay_opacity: f32,
    // --- v2.0 flagship features ---
    pub auto_switch_profiles: bool,
    pub profile_toast_enabled: bool,
    pub profiles: Vec<AppProfile>,
    pub workflows: Vec<Workflow>,
    pub snippets: Vec<TextSnippet>,
    pub roulette_enabled: bool,
    pub roulette_trigger: RouletteTrigger,
    pub roulette_radius: f32,
    pub roulette_show_labels: bool,
    pub freeze_cursor_on_alt: bool,
    pub accent_theme: AccentTheme,
    pub glass_style: GlassStyle,
    pub ui_density: UiDensity,
    pub font_scale: f32,
    pub handwriting_commit_ms: u64,
    pub handwriting_auto_type: bool,
    pub handwriting_copy_clipboard: bool,
    pub active_flags: Vec<String>,
    pub schema_version: u32,
}

impl Default for Config {
    fn default() -> Self {
        let global = AppProfile::global_default();
        Self {
            seek_first: 5,
            seek_repeat: 3,
            seek_interval_ms: 480,
            dwell_ms: 65,
            zones: global.zones,
            movement: 0.035,
            noise: 0.0015,
            smoothing: 0.45,
            volume_step: 4,
            brightness_step: 5,
            forward_seconds: 10,
            x_min: 0,
            x_max: 3512,
            y_min: 0,
            y_max: 2442,
            auto_bounds: true,
            shortcuts: global.shortcuts.clone(),
            gestures: vec![],
            enabled: true,
            overlay_enabled: true,
            toast_enabled: true,
            overlay_opacity: 0.90,
            auto_switch_profiles: true,
            profile_toast_enabled: true,
            profiles: AppProfile::builtins(),
            workflows: Workflow::starters(),
            snippets: TextSnippet::starters(),
            roulette_enabled: true,
            roulette_trigger: RouletteTrigger::AltTwoFingers,
            roulette_radius: 126.0,
            roulette_show_labels: true,
            freeze_cursor_on_alt: false,
            accent_theme: AccentTheme::Ocean,
            glass_style: GlassStyle::Regular,
            ui_density: UiDensity::Comfortable,
            font_scale: 1.0,
            handwriting_commit_ms: 1800,
            handwriting_auto_type: true,
            handwriting_copy_clipboard: true,
            active_flags: vec![],
            schema_version: 3,
        }
    }
}

impl Config {
    pub fn sanitize(&mut self) {
        self.seek_first = self.seek_first.clamp(1, 60);
        self.seek_repeat = self.seek_repeat.clamp(1, 60);
        self.seek_interval_ms = self.seek_interval_ms.clamp(100, 5000);
        self.dwell_ms = self.dwell_ms.clamp(0, 300);
        self.zones.sanitize();
        self.movement = self.movement.clamp(0.01, 0.5);
        self.noise = self.noise.clamp(0.0, 0.049);
        self.smoothing = self.smoothing.clamp(0.05, 1.0);
        self.volume_step = self.volume_step.clamp(1, 100);
        self.brightness_step = self.brightness_step.clamp(1, 100);
        self.forward_seconds = self.forward_seconds.clamp(1, 600);
        self.overlay_opacity = self.overlay_opacity.clamp(0.45, 1.0);
        self.roulette_radius = self.roulette_radius.clamp(108.0, 190.0);
        self.font_scale = self.font_scale.clamp(0.90, 1.25);
        self.handwriting_commit_ms = self.handwriting_commit_ms.clamp(450, 3000);
        if self.x_max <= self.x_min {
            self.x_max = self.x_min.saturating_add(1);
        }
        if self.y_max <= self.y_min {
            self.y_max = self.y_min.saturating_add(1);
        }
        while self.shortcuts.len() < 4 {
            self.shortcuts.push(Action::Pause);
        }
        self.shortcuts.truncate(4);

        if self.profiles.is_empty() {
            let mut g = AppProfile::global_default();
            g.zones = self.zones;
            g.shortcuts = self.shortcuts.clone();
            g.gestures = self.gestures.clone();
            self.profiles = vec![
                g,
                AppProfile::davinci_resolve(),
                AppProfile::premiere_pro(),
                AppProfile::vscode(),
                AppProfile::browser(),
            ];
        }
        if !self.profiles.iter().any(|p| p.id == "global") {
            let mut g = AppProfile::global_default();
            g.zones = self.zones;
            g.shortcuts = self.shortcuts.clone();
            self.profiles.insert(0, g);
        }
        for p in &mut self.profiles {
            p.sanitize();
        }
        // Keep Global Top Dock (`self.shortcuts`) strictly authoritative across all apps!
        if let Some(g) = self.profiles.iter_mut().find(|p| p.id == "global") {
            self.zones = g.zones;
            g.shortcuts = self.shortcuts.clone();
        }
    }

    pub fn valid(&self) -> bool {
        self.zones.valid()
            && (1..=60).contains(&self.seek_first)
            && (1..=60).contains(&self.seek_repeat)
            && (100..=5000).contains(&self.seek_interval_ms)
            && self.dwell_ms <= 300
            && self.x_max > self.x_min
            && self.y_max > self.y_min
            && self.movement > 0.0
            && self.movement <= 0.5
            && self.noise >= 0.0
            && self.noise < 0.05
            && self.smoothing > 0.0
            && self.smoothing <= 1.0
            && self.overlay_opacity >= 0.45
            && self.overlay_opacity <= 1.0
            && self.shortcuts.len() == 4
            && !self.profiles.is_empty()
            && (1..=100).contains(&self.volume_step)
            && (1..=100).contains(&self.brightness_step)
            && (1..=600).contains(&self.forward_seconds)
            && self.gestures.iter().all(|g| {
                g.points.len() == 64
                    && g.tolerance > 0.0
                    && g.tolerance <= 1.0
                    && g.points.iter().all(|p| p.x.is_finite() && p.y.is_finite())
            })
    }

    pub fn match_profile(&self, exe: &str) -> &AppProfile {
        if self.auto_switch_profiles && !exe.trim().is_empty() {
            if let Some(p) = self.profiles.iter().find(|p| p.matches_exe(exe)) {
                return p;
            }
        }
        self.profiles
            .iter()
            .find(|p| p.id == "global")
            .unwrap_or(&self.profiles[0])
    }

    pub fn global_profile_mut(&mut self) -> &mut AppProfile {
        let idx = self
            .profiles
            .iter()
            .position(|p| p.id == "global")
            .unwrap_or(0);
        &mut self.profiles[idx]
    }

    pub fn normalize(&self, x: i32, y: i32) -> Point {
        self.normalize_with_bounds(x, y, self.x_min, self.x_max, self.y_min, self.y_max)
    }

    pub fn normalize_with_bounds(
        &self,
        x: i32,
        y: i32,
        x_min: i32,
        x_max: i32,
        y_min: i32,
        y_max: i32,
    ) -> Point {
        let dx = (x_max as f64 - x_min as f64).max(1.0);
        let dy = (y_max as f64 - y_min as f64).max(1.0);
        Point {
            x: ((x as f64 - x_min as f64) / dx).clamp(0.0, 1.0) as f32,
            y: ((y as f64 - y_min as f64) / dy).clamp(0.0, 1.0) as f32,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FluxPadPack {
    pub version: u32,
    pub profiles: Vec<AppProfile>,
    pub workflows: Vec<Workflow>,
    pub snippets: Vec<TextSnippet>,
}

pub fn export_pack(cfg: &Config) -> Result<String, String> {
    let pack = FluxPadPack {
        version: 2,
        profiles: cfg.profiles.clone(),
        workflows: cfg.workflows.clone(),
        snippets: cfg.snippets.clone(),
    };
    serde_json::to_string_pretty(&pack).map_err(|e| e.to_string())
}

pub fn import_pack(raw: &str, cfg: &mut Config) -> Result<(usize, usize), String> {
    let clean = raw.trim_start_matches('\u{feff}');
    let pack: FluxPadPack =
        serde_json::from_str(clean).map_err(|e| format!("Invalid .fluxpad file: {e}"))?;
    let mut prof_count = 0usize;
    for mut p in pack.profiles {
        p.sanitize();
        if let Some(existing) = cfg.profiles.iter_mut().find(|e| e.id == p.id) {
            *existing = p;
        } else {
            cfg.profiles.push(p);
        }
        prof_count += 1;
    }
    let mut wf_count = 0usize;
    for w in pack.workflows {
        if let Some(existing) = cfg.workflows.iter_mut().find(|e| e.id == w.id) {
            *existing = w;
        } else {
            cfg.workflows.push(w);
        }
        wf_count += 1;
    }
    for s in pack.snippets {
        if !cfg.snippets.iter().any(|e| e.label == s.label) {
            cfg.snippets.push(s);
        }
    }
    cfg.sanitize();
    Ok((prof_count, wf_count))
}

fn default_true() -> bool {
    true
}

pub fn settings_dir() -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_else(|| ".".into())).join("FluxPad")
}

pub fn settings_path() -> PathBuf {
    settings_dir().join("settings.json")
}

fn legacy_settings_path() -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_else(|| ".".into()))
        .join("AltTrackpadRust")
        .join("settings.json")
}

pub fn screenshots_dir() -> Result<PathBuf, String> {
    let home = std::env::var_os("USERPROFILE").ok_or("Missing user profile")?;
    Ok(PathBuf::from(home).join("Pictures").join("FluxPad"))
}

pub fn load_config() -> Config {
    let primary = settings_path();
    if let Ok(raw) = std::fs::read_to_string(&primary) {
        let clean = raw.trim_start_matches('\u{feff}');
        if let Ok(mut cfg) = serde_json::from_str::<Config>(clean) {
            let had_profiles = !cfg.profiles.is_empty();
            // Upgrade bloated v2.0.0 10-slot defaults cleanly to lean v2.1 / schema v3 presets
            // (preserving any custom user profiles and custom gestures!).
            if cfg.schema_version < 3 {
                let custom_profiles: Vec<AppProfile> = cfg
                    .profiles
                    .into_iter()
                    .filter(|p| {
                        !matches!(
                            p.id.as_str(),
                            "global" | "davinci-resolve" | "premiere-pro" | "vscode" | "browser"
                        )
                    })
                    .collect();
                let mut rebuilt = AppProfile::builtins();
                rebuilt.extend(custom_profiles);
                cfg.profiles = rebuilt;
                cfg.roulette_radius = 126.0;
                cfg.schema_version = 3;
            }
            cfg.sanitize();
            // Upgrade v1.x settings cleanly: preserve user's custom top dock & zones inside Global!
            if !had_profiles {
                let mut g = cfg.global_profile_mut().clone();
                g.zones = cfg.zones;
                g.shortcuts = cfg.shortcuts.clone();
                g.gestures = cfg.gestures.clone();
                if let Some(slot) = cfg.profiles.iter_mut().find(|p| p.id == "global") {
                    *slot = g;
                }
            }
            if cfg.valid() {
                return cfg;
            }
        }
    }
    let legacy = legacy_settings_path();
    if let Ok(raw) = std::fs::read_to_string(&legacy) {
        if let Ok(mut cfg) = serde_json::from_str::<Config>(&raw) {
            cfg.sanitize();
            if cfg.valid() {
                let _ = save_config(&cfg);
                return cfg;
            }
        }
    }
    Config::default()
}

pub fn save_config(c: &Config) -> Result<(), String> {
    if !c.valid() {
        return Err("Invalid settings".into());
    }
    let p = settings_path();
    if let Some(parent) = p.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let tmp = p.with_extension("tmp");
    let json = serde_json::to_string_pretty(c).map_err(|e| e.to_string())?;
    std::fs::write(&tmp, json).map_err(|e| e.to_string())?;
    if std::fs::rename(&tmp, &p).is_err() {
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::rename(&tmp, &p).map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn distance(a: Point, b: Point) -> f32 {
    (a.x - b.x).hypot(a.y - b.y)
}

fn is_closed(points: &[Point]) -> bool {
    if points.len() < 4 {
        return false;
    }
    distance(points[0], points[points.len() - 1]) < 0.65
}

pub fn normalize_stroke(points: &[Point]) -> Option<Vec<Point>> {
    if points.len() < 3 {
        return None;
    }
    let mut lengths = vec![0.0; points.len()];
    for i in 1..points.len() {
        lengths[i] = lengths[i - 1] + distance(points[i - 1], points[i]);
    }
    let total = *lengths.last()?;
    if !total.is_finite() || total < 0.025 {
        return None;
    }
    let mut out = Vec::with_capacity(64);
    let mut j = 1;
    for i in 0..64 {
        let t = total * i as f32 / 63.0;
        while j + 1 < lengths.len() && lengths[j] < t {
            j += 1;
        }
        let span = lengths[j] - lengths[j - 1];
        let f = if span > 0.0 {
            (t - lengths[j - 1]) / span
        } else {
            0.0
        };
        out.push(Point {
            x: points[j - 1].x + f * (points[j].x - points[j - 1].x),
            y: points[j - 1].y + f * (points[j].y - points[j - 1].y),
        });
    }
    let cx = out.iter().map(|p| p.x).sum::<f32>() / 64.0;
    let cy = out.iter().map(|p| p.y).sum::<f32>() / 64.0;
    let scale = out
        .iter()
        .map(|p| (p.x - cx).hypot(p.y - cy))
        .fold(0.0_f32, f32::max);
    if scale < 0.0001 {
        return None;
    }
    for p in &mut out {
        p.x = (p.x - cx) / scale;
        p.y = (p.y - cy) / scale;
    }
    Some(out)
}

pub fn stroke_distance(a: &[Point], b: &[Point]) -> f32 {
    if a.len() != 64 || b.len() != 64 {
        return f32::INFINITY;
    }
    a.iter().zip(b).map(|(x, y)| distance(*x, *y)).sum::<f32>() / 64.0
}

pub fn train(samples: &[Vec<Point>]) -> Option<(Vec<Point>, f32)> {
    if samples.len() != 8 {
        return None;
    }
    let normalized: Vec<_> = samples
        .iter()
        .map(|s| normalize_stroke(s))
        .collect::<Option<_>>()?;
    let reference = &normalized[0];
    let closed = is_closed(reference);
    let mut aligned = vec![reference.clone()];
    for s in normalized.iter().skip(1) {
        if closed {
            let shift = (0..64).min_by(|a, b| {
                let score = |k: usize| {
                    (0..64)
                        .map(|i| distance(reference[i], s[(i + k) % 64]))
                        .sum::<f32>()
                };
                score(*a).total_cmp(&score(*b))
            })?;
            aligned.push((0..64).map(|i| s[(i + shift) % 64]).collect());
        } else {
            aligned.push(s.clone());
        }
    }
    let mut mean = vec![Point::default(); 64];
    for s in &aligned {
        for (m, p) in mean.iter_mut().zip(s) {
            m.x += p.x / 8.0;
            m.y += p.y / 8.0;
        }
    }
    let spread = aligned
        .iter()
        .map(|s| stroke_distance(s, &mean))
        .fold(0.0_f32, f32::max);
    if spread > 0.45 {
        return None;
    }
    Some((mean, (spread * 1.5 + 0.08).clamp(0.12, 0.55)))
}

pub fn match_score(stroke: &[Point], template: &[Point]) -> f32 {
    let Some(s) = normalize_stroke(stroke) else {
        return f32::INFINITY;
    };
    if template.len() != 64 {
        return f32::INFINITY;
    }
    if is_closed(template) && is_closed(&s) {
        (0..64)
            .map(|k| {
                (0..64)
                    .map(|i| distance(template[i], s[(i + k) % 64]))
                    .sum::<f32>()
                    / 64.0
            })
            .fold(f32::INFINITY, f32::min)
    } else {
        stroke_distance(&s, template)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zones_valid_and_lookup() {
        let z = Zones::default();
        assert!(z.valid());
        assert_eq!(z.at(Point { x: 0.95, y: 0.5 }), Zone::Right);
        assert_eq!(z.at(Point { x: 0.04, y: 0.5 }), Zone::Left);
        assert_eq!(z.at(Point { x: 0.5, y: 0.05 }), Zone::Top);
        assert_eq!(z.at(Point { x: 0.5, y: 0.95 }), Zone::Bottom);
        assert_eq!(z.at(Point { x: 0.5, y: 0.5 }), Zone::Centre);
    }

    #[test]
    fn config_sanitize_clamps_invalid_zones() {
        let mut c = Config::default();
        c.zones.left = 0.7;
        c.zones.right = 0.7;
        c.dwell_ms = 9999;
        c.sanitize();
        assert!(c.valid());
        assert!(c.zones.left + c.zones.right <= 0.94);
    }

    #[test]
    fn train_and_match_closed_star() {
        let star: Vec<Point> = (0..=10)
            .map(|i| {
                let a = i as f32 * std::f32::consts::PI / 5.0;
                let r = if i % 2 == 0 { 0.4 } else { 0.16 };
                Point {
                    x: 0.5 + r * a.cos(),
                    y: 0.5 + r * a.sin(),
                }
            })
            .collect();
        let (p, t) = train(&vec![star.clone(); 8]).unwrap();
        assert!(match_score(&star, &p) < t);
        assert!(train(&vec![star; 7]).is_none());
    }

    #[test]
    fn train_and_match_open_stroke() {
        let swipe_right: Vec<Point> = (0..12)
            .map(|i| Point {
                x: 0.1 + 0.07 * i as f32,
                y: 0.5,
            })
            .collect();
        let swipe_left: Vec<Point> = swipe_right.iter().rev().copied().collect();
        let (template, tol) = train(&vec![swipe_right.clone(); 8]).unwrap();
        assert!(match_score(&swipe_right, &template) < tol);
        assert!(match_score(&swipe_left, &template) > tol);
    }

    #[test]
    fn deserialize_legacy_config_with_defaults() {
        let raw = r#"{
            "zones": {"left": 0.15, "right": 0.15, "top": 0.2, "bottom": 0.15},
            "movement": 0.04,
            "noise": 0.002,
            "smoothing": 0.4,
            "volume_step": 3,
            "brightness_step": 4,
            "forward_seconds": 10,
            "x_min": 0,
            "x_max": 3512,
            "y_min": 0,
            "y_max": 2442,
            "shortcuts": ["Pause", "Play", "ToggleMute", "Screenshot"],
            "gestures": []
        }"#;
        let mut cfg: Config = serde_json::from_str(raw).unwrap();
        cfg.sanitize();
        assert!(cfg.valid());
        assert_eq!(cfg.dwell_ms, 65);
        assert!(cfg.overlay_enabled);
        assert_eq!(cfg.profiles.len(), 5);
        assert_eq!(cfg.match_profile("Resolve.exe").name, "DaVinci Resolve");
        assert_eq!(cfg.match_profile("unknown.exe").name, "Global (Default)");
    }

    #[test]
    fn global_top_dock_defaults_and_icon_mapping() {
        let dock = AppProfile::default_top_dock();
        assert_eq!(dock.len(), 4);
        assert_eq!(dock[0], Action::Screenshot);
        assert_eq!(dock[1], Action::ToggleMute);
        assert_eq!(dock[2], Action::TogglePlayback);
        assert!(matches!(dock[3], Action::Launch { .. }));
        assert_eq!(crate::icons::IconId::for_action(&dock[0], false), crate::icons::IconId::Camera);
        assert_eq!(crate::icons::IconId::for_action(&dock[1], false), crate::icons::IconId::VolumeOn);
        assert_eq!(crate::icons::IconId::for_action(&dock[1], true), crate::icons::IconId::VolumeOff);
        assert_eq!(crate::icons::IconId::for_action(&dock[2], false), crate::icons::IconId::PlayPause);
    }

    #[test]
    fn profile_and_pack_roundtrip() {
        let cfg = Config::default();
        assert_eq!(cfg.match_profile("Resolve.exe").resolve_pages.len(), 8);
        assert_eq!(cfg.match_profile("Code.exe").roulette.len(), 5);
        assert_eq!(cfg.match_profile("chrome.exe").roulette.len(), 5);
        assert_eq!(cfg.match_profile("unknown.exe").roulette.len(), 4);
        assert!(cfg.match_profile("chrome.exe").roulette.iter().all(|s| !s.label.to_lowercase().contains("next tab")));
        let pack = export_pack(&cfg).unwrap();
        let mut dst = Config::default();
        let (pc, wc) = import_pack(&pack, &mut dst).unwrap();
        assert_eq!(pc, cfg.profiles.len());
        assert_eq!(wc, cfg.workflows.len());
    }
}
