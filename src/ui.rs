//! FluxPad v2.1 — Clean, Apple-inspired Windows 10 & 11 Control Panel.
//! - True tray-only hide: strips WS_EX_APPWINDOW, sets WS_EX_TOOLWINDOW, SW_HIDE + boot guard.
//! - Dynamic 1..=12 slot Roulette Studio (add/remove/reorder freely — even 1 single slot!).
//! - Deep DaVinci Resolve Studio Hub: live disk-scanned top 5 recent folders & top 3 recent
//!   projects, plus dedicated shortcuts & Roulette wheel for all 7 workspace pages + Home.
//! - Non-blocking offline Write words test pad & synchronized settings across UI/Engine/Overlay.

use crate::{
    actions,
    core::*,
    engine::{EngineCmd, EngineHandle, OverlayKind, UiSnapshot},
    handwriting,
    icons::{self, IconDraw, IconId},
    input,
    resolve::{self, ResolvePage},
    signature::{self, InkColor, SignatureAsset},
    startup,
    win_theme::{self, SystemPrefs},
};
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId,
    Layout, Margin, Pos2, Rect, RichText, Sense, Shadow, Shape, Stroke, StrokeKind, Vec2,
};
use std::{
    f32::consts::{FRAC_PI_2, TAU},
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

// ---------- Accessible Dynamic Palette ----------
#[derive(Clone, Copy)]
struct Palette {
    dark: bool,
    window_bg: Color32,
    sidebar_bg: Color32,
    card_bg: Color32,
    card_alt_bg: Color32,
    input_bg: Color32,
    border_subtle: Color32,
    separator: Color32,
    label_primary: Color32,
    label_secondary: Color32,
    label_tertiary: Color32,
    accent_fill: Color32,
    accent_text: Color32,
    on_accent: Color32,
    accent_soft: Color32,
    success_text: Color32,
    danger_text: Color32,
    danger_fill: Color32,
    amber_text: Color32,
    switch_off: Color32,
    nav_active_bg: Color32,
    nav_hover_bg: Color32,
    card_shadow: Shadow,
}

fn rel_lum(c: Color32) -> f32 {
    let f = |v: u8| {
        let s = v as f32 / 255.0;
        if s <= 0.03928 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * f(c.r()) + 0.7152 * f(c.g()) + 0.0722 * f(c.b())
}

impl Palette {
    fn build(dark: bool, theme: AccentTheme) -> Self {
        let [ar, ag, ab] = theme.rgb(dark);
        let accent_fill = Color32::from_rgb(ar, ag, ab);
        let on_accent = if rel_lum(accent_fill) > 0.34 {
            Color32::from_rgb(18, 18, 22)
        } else {
            Color32::WHITE
        };
        let accent_text = if dark {
            Color32::from_rgb(ar.saturating_add(30), ag.saturating_add(26), ab.saturating_add(22))
        } else {
            Color32::from_rgb(ar.saturating_sub(12), ag.saturating_sub(12), ab.saturating_sub(8))
        };
        let accent_soft = Color32::from_rgba_unmultiplied(ar, ag, ab, if dark { 40 } else { 24 });

        if dark {
            Self {
                dark: true,
                window_bg: Color32::from_rgb(18, 18, 21),
                sidebar_bg: Color32::from_rgb(24, 24, 28),
                card_bg: Color32::from_rgb(31, 31, 35),
                card_alt_bg: Color32::from_rgb(41, 41, 46),
                input_bg: Color32::from_rgb(22, 22, 26),
                border_subtle: Color32::from_rgba_unmultiplied(255, 255, 255, 16),
                separator: Color32::from_rgba_unmultiplied(255, 255, 255, 20),
                label_primary: Color32::from_rgb(245, 245, 247),
                label_secondary: Color32::from_rgb(184, 186, 196),
                label_tertiary: Color32::from_rgb(148, 150, 162),
                accent_fill,
                accent_text,
                on_accent,
                accent_soft,
                success_text: Color32::from_rgb(64, 214, 114),
                danger_text: Color32::from_rgb(255, 112, 104),
                danger_fill: Color32::from_rgb(212, 56, 48),
                amber_text: Color32::from_rgb(255, 204, 82),
                switch_off: Color32::from_rgb(56, 56, 62),
                nav_active_bg: Color32::from_rgba_unmultiplied(255, 255, 255, 20),
                nav_hover_bg: Color32::from_rgba_unmultiplied(255, 255, 255, 10),
                card_shadow: Shadow::NONE,
            }
        } else {
            Self {
                dark: false,
                window_bg: Color32::from_rgb(245, 245, 249),
                sidebar_bg: Color32::from_rgb(236, 237, 243),
                card_bg: Color32::from_rgb(255, 255, 255),
                card_alt_bg: Color32::from_rgb(245, 246, 250),
                input_bg: Color32::from_rgb(238, 239, 245),
                border_subtle: Color32::from_rgba_unmultiplied(0, 0, 0, 14),
                separator: Color32::from_rgba_unmultiplied(50, 50, 60, 26),
                label_primary: Color32::from_rgb(24, 24, 28),
                label_secondary: Color32::from_rgb(74, 76, 86),
                label_tertiary: Color32::from_rgb(100, 102, 114),
                accent_fill,
                accent_text,
                on_accent,
                accent_soft,
                success_text: Color32::from_rgb(22, 126, 56),
                danger_text: Color32::from_rgb(196, 36, 30),
                danger_fill: Color32::from_rgb(218, 48, 40),
                amber_text: Color32::from_rgb(152, 86, 0),
                switch_off: Color32::from_rgb(206, 208, 216),
                nav_active_bg: Color32::from_rgba_unmultiplied(0, 0, 0, 14),
                nav_hover_bg: Color32::from_rgba_unmultiplied(0, 0, 0, 7),
                card_shadow: Shadow {
                    offset: [0, 1],
                    blur: 8,
                    spread: 0,
                    color: Color32::from_rgba_unmultiplied(0, 0, 0, 9),
                },
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Home,
    Roulette,
    Resolve,
    Profiles,
    Automations,
    Signatures,
    WriteWords,
    Trackpad,
    Gestures,
    Settings,
}

impl Page {
    const ALL: [Self; 10] = [
        Self::Home,
        Self::Roulette,
        Self::Resolve,
        Self::Profiles,
        Self::Automations,
        Self::Signatures,
        Self::WriteWords,
        Self::Trackpad,
        Self::Gestures,
        Self::Settings,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::Home => "Home",
            Self::Roulette => "Roulette",
            Self::Resolve => "DaVinci Resolve",
            Self::Profiles => "Profiles",
            Self::Automations => "Automations",
            Self::Signatures => "Signatures",
            Self::WriteWords => "Write words",
            Self::Trackpad => "Trackpad",
            Self::Gestures => "Custom gestures",
            Self::Settings => "Settings",
        }
    }

    fn subtitle(self) -> &'static str {
        match self {
            Self::Home => "Engine status, locked global top dock, and quick tools",
            Self::Roulette => "Two-finger app shortcuts — add 1 to 12 actions with custom icons",
            Self::Resolve => "Detected folders, recent projects, and two-finger shortcuts per page",
            Self::Profiles => "Auto-switch two-finger Roulette and zone modes by active app",
            Self::Automations => "Chain actions, delays, flags, and If / Else rules",
            Self::Signatures => "Draw velocity-tapered transparent PNG signatures locally",
            Self::WriteWords => "Offline Windows handwriting recognition and snippets",
            Self::Trackpad => "Zone bounds, sensitivity, and connected hardware",
            Self::Gestures => "Train 8-sample strokes, tune tolerance, and manage gestures across all apps",
            Self::Settings => "Accent, glass material, global top dock, roulette feel, and startup",
        }
    }

    fn icon(self) -> IconId {
        match self {
            Self::Home => IconId::Home,
            Self::Roulette => IconId::Roulette,
            Self::Resolve => IconId::Resolve,
            Self::Profiles => IconId::Profiles,
            Self::Automations => IconId::Workflow,
            Self::Signatures => IconId::Signature,
            Self::WriteWords => IconId::WriteWords,
            Self::Trackpad => IconId::Trackpad,
            Self::Gestures => IconId::GestureWave,
            Self::Settings => IconId::Settings,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ActionKind {
    Hotkey,
    MuteActiveApp,
    SwitchResolvePage,
    OpenResolvePageSwitcher,
    OpenResolveHome,
    OpenResolveRecentProjects,
    Launch,
    RunWorkflow,
    PasteSignature,
    WriteWords,
    TypeText,
    OpenUrl,
    TogglePlayback,
    Pause,
    Play,
    ToggleMute,
    ToggleMicMute,
    SwitchAudioOutput,
    Seek,
    Screenshot,
    SnipScreen,
    ClipboardHistory,
    EmojiPicker,
    TaskView,
    ShowDesktop,
    LockPc,
    SnapLeft,
    SnapRight,
    SnapMax,
    NextDesktop,
    PrevDesktop,
    ZoomIn,
    ZoomOut,
    None,
}

impl ActionKind {
    const ALL: [Self; 34] = [
        Self::Hotkey,
        Self::MuteActiveApp,
        Self::SwitchResolvePage,
        Self::OpenResolvePageSwitcher,
        Self::OpenResolveHome,
        Self::OpenResolveRecentProjects,
        Self::Launch,
        Self::RunWorkflow,
        Self::PasteSignature,
        Self::WriteWords,
        Self::TypeText,
        Self::OpenUrl,
        Self::TogglePlayback,
        Self::Pause,
        Self::Play,
        Self::ToggleMute,
        Self::ToggleMicMute,
        Self::SwitchAudioOutput,
        Self::Seek,
        Self::Screenshot,
        Self::SnipScreen,
        Self::ClipboardHistory,
        Self::EmojiPicker,
        Self::TaskView,
        Self::ShowDesktop,
        Self::LockPc,
        Self::SnapLeft,
        Self::SnapRight,
        Self::SnapMax,
        Self::NextDesktop,
        Self::PrevDesktop,
        Self::ZoomIn,
        Self::ZoomOut,
        Self::None,
    ];

    fn from_action(a: &Action) -> Self {
        match a {
            Action::None => Self::None,
            Action::Hotkey { .. } => Self::Hotkey,
            Action::MuteActiveApp => Self::MuteActiveApp,
            Action::SwitchResolvePage(_) => Self::SwitchResolvePage,
            Action::OpenResolvePageSwitcher => Self::OpenResolvePageSwitcher,
            Action::OpenResolveHome => Self::OpenResolveHome,
            Action::OpenResolveRecentProjects => Self::OpenResolveRecentProjects,
            Action::Launch { .. } => Self::Launch,
            Action::TypeText { .. } => Self::TypeText,
            Action::OpenUrl { .. } => Self::OpenUrl,
            Action::RunWorkflow { .. } => Self::RunWorkflow,
            Action::PasteSignature { .. } => Self::PasteSignature,
            Action::WriteWords => Self::WriteWords,
            Action::ToggleMute => Self::ToggleMute,
            Action::ToggleMicMute => Self::ToggleMicMute,
            Action::SwitchAudioOutput => Self::SwitchAudioOutput,
            Action::TogglePlayback => Self::TogglePlayback,
            Action::Pause => Self::Pause,
            Action::Play => Self::Play,
            Action::Seek(_) => Self::Seek,
            Action::Screenshot => Self::Screenshot,
            Action::SnipScreen => Self::SnipScreen,
            Action::ClipboardHistory => Self::ClipboardHistory,
            Action::EmojiPicker => Self::EmojiPicker,
            Action::TaskView => Self::TaskView,
            Action::ShowDesktop => Self::ShowDesktop,
            Action::LockPc => Self::LockPc,
            Action::SnapWindow(SnapDir::Left) => Self::SnapLeft,
            Action::SnapWindow(SnapDir::Right) => Self::SnapRight,
            Action::SnapWindow(SnapDir::Maximize | SnapDir::Minimize) => Self::SnapMax,
            Action::VirtualDesktop(d) if *d < 0 => Self::PrevDesktop,
            Action::VirtualDesktop(_) => Self::NextDesktop,
            Action::ZoomStep(n) if *n < 0 => Self::ZoomOut,
            Action::ZoomStep(_) => Self::ZoomIn,
            _ => Self::Hotkey,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Hotkey => "Keyboard shortcut (Hotkey)",
            Self::MuteActiveApp => "Mute active app / browser tab",
            Self::SwitchResolvePage => "Switch DaVinci Resolve page",
            Self::OpenResolvePageSwitcher => "Open Resolve page wheel",
            Self::OpenResolveHome => "Open Resolve top folders",
            Self::OpenResolveRecentProjects => "Open Resolve recent projects",
            Self::Launch => "Open app (.exe)",
            Self::RunWorkflow => "Run automation workflow",
            Self::PasteSignature => "Paste saved signature",
            Self::WriteWords => "Open Write words pad",
            Self::TypeText => "Type text",
            Self::OpenUrl => "Open URL",
            Self::TogglePlayback => "Play / Pause media",
            Self::Pause => "Pause media",
            Self::Play => "Play media",
            Self::ToggleMute => "Mute / Unmute speakers",
            Self::ToggleMicMute => "Mute / Unmute microphone",
            Self::SwitchAudioOutput => "Switch audio output",
            Self::Seek => "Seek media",
            Self::Screenshot => "Save full screenshot",
            Self::SnipScreen => "Snip screen (Win+Shift+S)",
            Self::ClipboardHistory => "Clipboard history (Win+V)",
            Self::EmojiPicker => "Emoji picker (Win+.)",
            Self::TaskView => "Task View (Win+Tab)",
            Self::ShowDesktop => "Show desktop (Win+D)",
            Self::LockPc => "Lock PC",
            Self::SnapLeft => "Snap window left",
            Self::SnapRight => "Snap window right",
            Self::SnapMax => "Maximize window",
            Self::NextDesktop => "Next virtual desktop",
            Self::PrevDesktop => "Previous virtual desktop",
            Self::ZoomIn => "Zoom in (Ctrl+Wheel)",
            Self::ZoomOut => "Zoom out (Ctrl+Wheel)",
            Self::None => "Nothing",
        }
    }

    fn default_action(self) -> Action {
        match self {
            Self::None => Action::None,
            Self::Hotkey => Action::Hotkey {
                combo: "Ctrl+B".into(),
                name: String::new(),
            },
            Self::MuteActiveApp => Action::MuteActiveApp,
            Self::SwitchResolvePage => Action::SwitchResolvePage(ResolvePage::Edit),
            Self::OpenResolvePageSwitcher => Action::OpenResolvePageSwitcher,
            Self::OpenResolveHome => Action::OpenResolveHome,
            Self::OpenResolveRecentProjects => Action::OpenResolveRecentProjects,
            Self::Launch => Action::Launch {
                program: String::new(),
                args: vec![],
            },
            Self::TypeText => Action::TypeText {
                text: String::new(),
                name: String::new(),
            },
            Self::OpenUrl => Action::OpenUrl {
                url: "https://".into(),
                name: String::new(),
            },
            Self::RunWorkflow => Action::RunWorkflow {
                id: "focus-mode".into(),
                name: "Focus mode".into(),
            },
            Self::PasteSignature => Action::PasteSignature {
                name: String::new(),
                auto_paste: true,
            },
            Self::WriteWords => Action::WriteWords,
            Self::ToggleMute => Action::ToggleMute,
            Self::ToggleMicMute => Action::ToggleMicMute,
            Self::SwitchAudioOutput => Action::SwitchAudioOutput,
            Self::TogglePlayback => Action::TogglePlayback,
            Self::Pause => Action::Pause,
            Self::Play => Action::Play,
            Self::Seek => Action::Seek(10),
            Self::Screenshot => Action::Screenshot,
            Self::SnipScreen => Action::SnipScreen,
            Self::ClipboardHistory => Action::ClipboardHistory,
            Self::EmojiPicker => Action::EmojiPicker,
            Self::TaskView => Action::TaskView,
            Self::ShowDesktop => Action::ShowDesktop,
            Self::LockPc => Action::LockPc,
            Self::SnapLeft => Action::SnapWindow(SnapDir::Left),
            Self::SnapRight => Action::SnapWindow(SnapDir::Right),
            Self::SnapMax => Action::SnapWindow(SnapDir::Maximize),
            Self::NextDesktop => Action::VirtualDesktop(1),
            Self::PrevDesktop => Action::VirtualDesktop(-1),
            Self::ZoomIn => Action::ZoomStep(1),
            Self::ZoomOut => Action::ZoomStep(-1),
        }
    }
}

struct FluxPadApp {
    root_hwnd: isize,
    engine: EngineHandle,
    config: Config,
    prefs: SystemPrefs,
    last_prefs_check: Instant,
    hidden_to_tray: bool,
    page: Page,
    dirty: bool,
    notice: Option<(String, bool, Instant)>,
    // Selection state
    selected_profile_idx: usize,
    selected_roulette_slot: usize,
    selected_resolve_page: ResolvePage,
    selected_workflow_idx: usize,
    new_profile_name: String,
    new_profile_exe: String,
    // Gesture trainer state
    new_gesture_name: String,
    new_gesture_profile_id: String,
    new_gesture_action: Action,
    // Signature Studio state
    sig_name: String,
    sig_color: InkColor,
    sig_thickness: f32,
    sig_dark_paper: bool,
    sig_strokes: Vec<Vec<Point>>,
    sig_active: Vec<Point>,
    sig_auto_paste: bool,
    signatures: Vec<SignatureAsset>,
    // Write words async tester state
    ink_strokes: Vec<Vec<Point>>,
    ink_active: Vec<Point>,
    ink_pad_aspect: f32,
    ink_result: String,
    ink_candidates: Vec<String>,
    ink_error: Option<String>,
    ink_busy: bool,
    ink_pending: Arc<Mutex<Option<Result<Vec<String>, String>>>>,
    new_snippet_label: String,
    new_snippet_text: String,
    // Trackpad drag edge
    drag_edge: Option<u8>,
    startup_on: bool,
}

impl FluxPadApp {
    fn new(root_hwnd: isize, prefs: SystemPrefs, start_hidden: bool) -> Self {
        let config = load_config();
        let engine = EngineHandle::start(config.clone());
        let signatures = signature::list_signatures();
        let startup_on = startup::enabled();

        if start_hidden {
            let _ = engine.cmd_tx.send(EngineCmd::SetUiVisible(false));
            input::hide_root_window();
        }

        Self {
            root_hwnd,
            engine,
            config,
            prefs,
            last_prefs_check: Instant::now(),
            hidden_to_tray: start_hidden,
            page: Page::Home,
            dirty: false,
            notice: None,
            selected_profile_idx: 0,
            selected_roulette_slot: 0,
            selected_resolve_page: ResolvePage::Edit,
            selected_workflow_idx: 0,
            new_profile_name: String::new(),
            new_profile_exe: String::new(),
            new_gesture_name: "Star".into(),
            new_gesture_profile_id: "global".into(),
            new_gesture_action: Action::Screenshot,
            sig_name: "My Signature".into(),
            sig_color: InkColor::Black,
            sig_thickness: 3.0,
            sig_dark_paper: false,
            sig_strokes: Vec::new(),
            sig_active: Vec::new(),
            sig_auto_paste: true,
            signatures,
            ink_strokes: Vec::new(),
            ink_active: Vec::new(),
            ink_pad_aspect: 4.2,
            ink_result: String::new(),
            ink_candidates: Vec::new(),
            ink_error: None,
            ink_busy: false,
            ink_pending: Arc::new(Mutex::new(None)),
            new_snippet_label: String::new(),
            new_snippet_text: String::new(),
            drag_edge: None,
            startup_on,
        }
    }

    fn set_notice(&mut self, msg: impl Into<String>, ok: bool) {
        self.notice = Some((msg.into(), ok, Instant::now() + Duration::from_secs(4)));
    }

    fn commit(&mut self, ctx: &egui::Context) {
        self.config.sanitize();
        self.dirty = true;
        let _ = save_config(&self.config);
        self.dirty = false;
        let _ = self
            .engine
            .cmd_tx
            .send(EngineCmd::UpdateConfig(self.config.clone()));
        let pal = Palette::build(self.prefs.dark, self.config.accent_theme);
        apply_visuals(ctx, pal, self.config.font_scale, self.config.ui_density);
    }

    fn hide_to_tray(&mut self) {
        self.hidden_to_tray = true;
        let _ = self.engine.cmd_tx.send(EngineCmd::SetUiVisible(false));
        input::hide_root_window();
    }

    fn show_from_tray(&mut self, ctx: &egui::Context) {
        self.hidden_to_tray = false;
        let _ = self.engine.cmd_tx.send(EngineCmd::SetUiVisible(true));
        input::restore_window();
        ctx.request_repaint();
    }

    fn ui_cfg(&self) -> UiCfg {
        UiCfg {
            pad: self.config.ui_density.pad() as i8,
            fscale: self.config.font_scale,
            root_hwnd: self.root_hwnd,
        }
    }

    fn profile_idx(&mut self) -> usize {
        if self.config.profiles.is_empty() {
            self.config.profiles = AppProfile::builtins();
        }
        if self.selected_profile_idx >= self.config.profiles.len() {
            self.selected_profile_idx = 0;
        }
        self.selected_profile_idx
    }

    fn resolve_profile_idx(&mut self) -> Option<usize> {
        self.config.profiles.iter().position(|p| p.is_resolve())
    }

    // ---------- Pages ----------

    fn page_home(&mut self, ui: &mut egui::Ui, pal: Palette, snap: &UiSnapshot) {
        let st = self.ui_cfg();
        let gap = self.config.ui_density.gap();

        card(ui, pal, st, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        let dot_col = if self.config.enabled {
                            pal.success_text
                        } else {
                            pal.label_tertiary
                        };
                        let (r, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                        ui.painter().circle_filled(r.center(), 4.5, dot_col);
                        ui.label(
                            RichText::new(if self.config.enabled {
                                "Ready in background"
                            } else {
                                "Paused"
                            })
                            .font(font_semi(st.fs(15.0)))
                            .color(pal.label_primary),
                        );
                    });
                    ui.add_space(3.0);
                    let prof_line = if snap.active_profile_id == "davinci-resolve" {
                        match &snap.resolve_project {
                            Some(proj) => format!(
                                "DaVinci Resolve · {} — {proj}",
                                snap.resolve_page.label()
                            ),
                            None => format!("DaVinci Resolve · {}", snap.resolve_page.label()),
                        }
                    } else if snap.active_app_exe.is_empty() {
                        format!("Active profile: {}", snap.active_profile_name)
                    } else {
                        format!(
                            "Active profile: {} ({})",
                            snap.active_profile_name, snap.active_app_exe
                        )
                    };
                    ui.label(
                        RichText::new(prof_line)
                            .font(font_reg(st.fs(12.5)))
                            .color(pal.label_secondary),
                    );
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let mut on = self.config.enabled;
                    if toggle_switch(ui, pal, &mut on) {
                        self.config.enabled = on;
                        self.commit(ui.ctx());
                    }
                    ui.label(
                        RichText::new(if on { "On" } else { "Off" })
                            .font(font_semi(st.fs(12.0)))
                            .color(pal.label_secondary),
                    );
                });
            });

            ui.add_space(10.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
                status_chip(ui, pal, "Raw Input", snap.raw_ok, st.fs(11.5));
                status_chip(ui, pal, "Alt Hook", snap.hook_ok, st.fs(11.5));
                status_chip(ui, pal, "Brightness", snap.brightness_ready, st.fs(11.5));
                if let Some(m) = snap.mic_muted {
                    status_chip(ui, pal, if m { "Mic muted" } else { "Mic live" }, !m, st.fs(11.5));
                }
                if let Some((bat, pct)) = snap.battery {
                    let txt = if bat {
                        format!("Battery {pct}%")
                    } else {
                        format!("AC {pct}%")
                    };
                    status_chip(ui, pal, &txt, pct > 20 || !bat, st.fs(11.5));
                }
            });
        });

        ui.add_space(gap);

        // Global Top Dock hero strip (always identical in EVERY app!)
        card(ui, pal, st, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("Global Top Dock · Alt + 1 finger")
                            .font(font_semi(st.fs(13.5)))
                            .color(pal.label_primary),
                    );
                    ui.label(
                        RichText::new("Locked across every app — app shortcuts appear on 2-finger Roulette")
                            .font(font_reg(st.fs(11.5)))
                            .color(pal.label_tertiary),
                    );
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if secondary_btn(ui, pal, st, "Preview dock").clicked() {
                        let _ = self.engine.cmd_tx.send(EngineCmd::PreviewOverlay(OverlayKind::TopDock));
                    }
                });
            });
            ui.add_space(10.0);
            let mut trig: Option<Action> = None;
            ui.columns(4, |cols| {
                for i in 0..4 {
                    if let Some(act) = self.config.shortcuts.get(i).cloned() {
                        let icon = IconId::for_action(&act, snap.muted == Some(true));
                        let lbl = act.short_label(snap.muted);
                        let (r, resp) = cols[i].allocate_exact_size(
                            Vec2::new(cols[i].available_width(), 72.0),
                            Sense::click(),
                        );
                        let bg = if resp.hovered() {
                            pal.accent_soft
                        } else {
                            pal.card_alt_bg
                        };
                        let stroke = if resp.hovered() {
                            Stroke::new(1.2_f32, pal.accent_fill)
                        } else {
                            Stroke::new(1.0_f32, pal.border_subtle)
                        };
                        cols[i].painter().rect_filled(r, CornerRadius::same(12), bg);
                        cols[i].painter().rect_stroke(r, CornerRadius::same(12), stroke, StrokeKind::Inside);
                        let ic_c = Pos2::new(r.center().x, r.top() + 26.0);
                        cols[i].painter().circle_filled(ic_c, 16.0, pal.accent_soft);
                        draw_egui_icon(
                            cols[i].painter(),
                            icon,
                            ic_c,
                            if resp.hovered() { 21.0 } else { 19.0 },
                            if resp.hovered() { pal.accent_fill } else { pal.accent_text },
                        );
                        cols[i].painter().text(
                            Pos2::new(r.center().x, r.bottom() - 16.0),
                            Align2::CENTER_CENTER,
                            short_str(&lbl, 14),
                            font_semi(st.fs(11.6)),
                            pal.label_primary,
                        );
                        if resp.clicked() {
                            trig = Some(act);
                        }
                    }
                }
            });
            if let Some(a) = trig {
                let _ = self.engine.cmd_tx.send(EngineCmd::Execute(a));
            }
        });

        ui.add_space(gap);

        ui.columns(3, |cols| {
            card(&mut cols[0], pal, st, |ui| {
                ui.label(RichText::new("Roulette wheel").font(font_semi(st.fs(13.5))).color(pal.label_primary));
                ui.label(
                    RichText::new(self.config.roulette_trigger.label())
                        .font(font_reg(st.fs(11.5)))
                        .color(pal.label_tertiary),
                );
                ui.add_space(8.0);
                if primary_btn(ui, pal, st, "Preview wheel").clicked() {
                    let _ = self.engine.cmd_tx.send(EngineCmd::PreviewOverlay(OverlayKind::Roulette));
                }
            });
            card(&mut cols[1], pal, st, |ui| {
                ui.label(RichText::new("DaVinci Resolve").font(font_semi(st.fs(13.5))).color(pal.label_primary));
                let lib = &snap.resolve_library;
                let info = if lib.top_folders.is_empty() {
                    format!("{} projects found", lib.all_projects_count)
                } else {
                    format!("{} folders · {} projects", lib.top_folders.len(), lib.all_projects_count)
                };
                ui.label(RichText::new(info).font(font_reg(st.fs(11.5))).color(pal.label_tertiary));
                ui.add_space(8.0);
                if secondary_btn(ui, pal, st, "Open Resolve hub").clicked() {
                    self.page = Page::Resolve;
                }
            });
            card(&mut cols[2], pal, st, |ui| {
                ui.label(RichText::new("Write words").font(font_semi(st.fs(13.5))).color(pal.label_primary));
                ui.label(
                    RichText::new("Offline Windows handwriting")
                        .font(font_reg(st.fs(11.5)))
                        .color(pal.label_tertiary),
                );
                ui.add_space(8.0);
                if snap.writing_active {
                    if secondary_btn(ui, pal, st, "Exit live pad").clicked() {
                        let _ = self.engine.cmd_tx.send(EngineCmd::ExitWriteWords);
                    }
                } else if secondary_btn(ui, pal, st, "Open live pad").clicked() {
                    let _ = self.engine.cmd_tx.send(EngineCmd::EnterWriteWords);
                }
            });
        });

        ui.add_space(gap);

        ui.columns(2, |cols| {
            card(&mut cols[0], pal, st, |ui| {
                ui.label(RichText::new("Live trackpad").font(font_semi(st.fs(13.5))).color(pal.label_primary));
                ui.add_space(6.0);
                let active_prof = self.config.match_profile(&snap.active_app_exe).clone();
                draw_zone_preview(ui, pal, &active_prof.zones, snap, 150.0, st.fs(11.0));
                ui.add_space(6.0);
                let dev = snap
                    .active_device_label
                    .as_deref()
                    .unwrap_or("Waiting for first touch…");
                ui.label(RichText::new(dev).font(font_reg(st.fs(11.5))).color(pal.label_tertiary));
            });

            card(&mut cols[1], pal, st, |ui| {
                ui.label(RichText::new("Recent activity").font(font_semi(st.fs(13.5))).color(pal.label_primary));
                ui.add_space(6.0);
                if snap.log.is_empty() {
                    ui.label(
                        RichText::new("Hold Alt + 2 fingers in centre to open Roulette, or swipe any edge.")
                            .font(font_reg(st.fs(12.0)))
                            .color(pal.label_tertiary),
                    );
                } else {
                    for entry in snap.log.iter().take(6) {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&entry.time).font(font_reg(st.fs(11.0))).color(pal.label_tertiary));
                            ui.label(
                                RichText::new(&entry.message)
                                    .font(font_reg(st.fs(12.0)))
                                    .color(if entry.ok { pal.label_primary } else { pal.danger_text }),
                            );
                        });
                    }
                }
            });
        });
    }

    fn page_resolve(&mut self, ui: &mut egui::Ui, pal: Palette, snap: &UiSnapshot) {
        let st = self.ui_cfg();
        let gap = self.config.ui_density.gap();
        let lib = &snap.resolve_library;

        // Live Project Library Discovery (Top 5 Folders + Top 3 Recent Projects)
        card(ui, pal, st, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("Project Library (auto-detected)")
                            .font(font_semi(st.fs(14.0)))
                            .color(pal.label_primary),
                    );
                    let status = match (&snap.resolve_project, snap.resolve_page) {
                        (Some(proj), pg) => format!("Active: {proj} · {} page", pg.label()),
                        (None, ResolvePage::ProjectManager) => "In Project Manager (Home)".into(),
                        (None, pg) => format!("Current page: {} (press Shift+2–8 in Resolve to sync)", pg.label()),
                    };
                    ui.label(RichText::new(status).font(font_reg(st.fs(11.5))).color(pal.label_tertiary));
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if secondary_btn(ui, pal, st, "Refresh library").clicked() {
                        let _ = self.engine.cmd_tx.send(EngineCmd::RefreshResolveLibrary);
                    }
                    if primary_btn(ui, pal, st, "Preview Home wheel").clicked() {
                        let _ = self.engine.cmd_tx.send(EngineCmd::PreviewRoulette {
                            slots: lib.home_roulette_slots(),
                            title: if lib.top_folders.is_empty() {
                                "Recent".into()
                            } else {
                                "Folders".into()
                            },
                        });
                    }
                });
            });

            ui.add_space(10.0);
            ui.columns(2, |cols| {
                cols[0].label(RichText::new("Top 5 recent folders").font(font_semi(st.fs(12.2))).color(pal.label_secondary));
                cols[0].add_space(4.0);
                if lib.top_folders.is_empty() {
                    cols[0].label(RichText::new("No folders found — root projects shown instead.").font(font_reg(st.fs(11.5))).color(pal.label_tertiary));
                } else {
                    for f in &lib.top_folders {
                        let count_txt = if f.project_count == 1 {
                            "1 project".into()
                        } else {
                            format!("{} projects", f.project_count)
                        };
                        cols[0].horizontal(|ui| {
                            ui.label(RichText::new(&f.name).font(font_semi(st.fs(12.2))).color(pal.label_primary));
                            ui.label(RichText::new(count_txt).font(font_reg(st.fs(11.0))).color(pal.label_tertiary));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.small_button("Filter").clicked() {
                                    let _ = self.engine.cmd_tx.send(EngineCmd::Execute(Action::OpenResolveItem {
                                        name: f.name.clone(),
                                        folder: String::new(),
                                        is_folder: true,
                                    }));
                                }
                            });
                        });
                    }
                }

                cols[1].label(RichText::new("Top 3 recent projects").font(font_semi(st.fs(12.2))).color(pal.label_secondary));
                cols[1].add_space(4.0);
                if lib.recent_projects.is_empty() {
                    cols[1].label(RichText::new("No recent projects detected yet.").font(font_reg(st.fs(11.5))).color(pal.label_tertiary));
                } else {
                    for p in &lib.recent_projects {
                        cols[1].horizontal(|ui| {
                            let sub = if p.folder.is_empty() {
                                "Home".into()
                            } else {
                                p.folder.clone()
                            };
                            ui.label(RichText::new(&p.name).font(font_semi(st.fs(12.2))).color(pal.label_primary));
                            ui.label(RichText::new(sub).font(font_reg(st.fs(11.0))).color(pal.label_tertiary));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.small_button("Filter").clicked() {
                                    let _ = self.engine.cmd_tx.send(EngineCmd::Execute(Action::OpenResolveItem {
                                        name: p.name.clone(),
                                        folder: p.folder.clone(),
                                        is_folder: false,
                                    }));
                                }
                            });
                        });
                    }
                }
            });
        });

        ui.add_space(gap);

        // Per-Page Resolve Shortcut Switcher (All 7 workspace pages + Home!)
        let Some(ridx) = self.resolve_profile_idx() else {
            card(ui, pal, st, |ui| {
                ui.label("DaVinci Resolve profile is missing.");
                if primary_btn(ui, pal, st, "Restore Resolve profile").clicked() {
                    self.config.profiles.push(AppProfile::davinci_resolve());
                    self.commit(ui.ctx());
                }
            });
            return;
        };

        card(ui, pal, st, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Workspace page:").font(font_semi(st.fs(12.5))).color(pal.label_secondary));
                for pg in ResolvePage::ALL {
                    let sel = self.selected_resolve_page == pg;
                    let btn = egui::Button::new(
                        RichText::new(pg.label())
                            .font(font_semi(st.fs(12.0)))
                            .color(if sel { pal.on_accent } else { pal.label_primary }),
                    )
                    .fill(if sel { pal.accent_fill } else { pal.card_alt_bg })
                    .stroke(Stroke::NONE)
                    .corner_radius(CornerRadius::same(16))
                    .min_size(Vec2::new(0.0, 28.0));
                    if ui.add(btn).clicked() {
                        self.selected_resolve_page = pg;
                        self.selected_roulette_slot = 0;
                    }
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if secondary_btn(ui, pal, st, "Jump in Resolve").clicked() {
                        let _ = self.engine.cmd_tx.send(EngineCmd::SetResolvePage(self.selected_resolve_page));
                        let _ = self.engine.cmd_tx.send(EngineCmd::Execute(Action::SwitchResolvePage(self.selected_resolve_page)));
                    }
                });
            });
        });

        ui.add_space(gap);

        let pg = self.selected_resolve_page;
        let wfs = self.config.workflows.clone();
        let sigs = self.signatures.clone();
        let mut changed = false;

        ui.columns(2, |cols| {
            card(&mut cols[0], pal, st, |ui| {
                let page_cfg = self.config.profiles[ridx].resolve_page_mut(pg);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("{} wheel ({} slots)", pg.label(), page_cfg.roulette.len()))
                            .font(font_semi(st.fs(13.5)))
                            .color(pal.label_primary),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.small_button("Reset page").clicked() {
                            *page_cfg = resolve::ResolvePageConfig::for_page(pg);
                            changed = true;
                        }
                        if secondary_btn(ui, pal, st, "Preview").clicked() {
                            let _ = self.engine.cmd_tx.send(EngineCmd::PreviewRoulette {
                                slots: page_cfg.roulette.clone(),
                                title: format!("Resolve · {}", pg.label()),
                            });
                        }
                    });
                });
                ui.add_space(6.0);
                if pg == ResolvePage::ProjectManager {
                    ui.label(
                        RichText::new("On Home (Project Manager), FluxPad dynamically shows your top 5 recent folders or top 3 recent projects automatically.")
                            .font(font_reg(st.fs(11.5)))
                            .color(pal.label_tertiary),
                    );
                } else {
                    if self.selected_roulette_slot >= page_cfg.roulette.len() {
                        self.selected_roulette_slot = page_cfg.roulette.len().saturating_sub(1);
                    }
                    let mut remove_idx = None;
                    let total_slots = page_cfg.roulette.len();
                    for (i, slot) in page_cfg.roulette.iter().enumerate() {
                        ui.horizontal(|ui| {
                            let sel = i == self.selected_roulette_slot;
                            if ui.selectable_label(sel, format!("{}. {}", i + 1, slot.display_label())).clicked() {
                                self.selected_roulette_slot = i;
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if total_slots > 1 && ui.small_button("×").clicked() {
                                    remove_idx = Some(i);
                                }
                            });
                        });
                    }
                    if let Some(ri) = remove_idx {
                        page_cfg.roulette.remove(ri);
                        changed = true;
                    }
                    ui.add_space(6.0);
                    if page_cfg.roulette.len() < 12 && secondary_btn(ui, pal, st, "+ Add slot").clicked() {
                        page_cfg.roulette.push(RouletteSlot::new("Action", Action::Hotkey { combo: "M".into(), name: "Marker".into() }));
                        self.selected_roulette_slot = page_cfg.roulette.len() - 1;
                        changed = true;
                    }
                    ui.add_space(8.0);
                    if let Some(slot) = page_cfg.roulette.get_mut(self.selected_roulette_slot) {
                        ui.separator();
                        ui.add_space(6.0);
                        if ui.add(egui::TextEdit::singleline(&mut slot.label).desired_width(220.0).hint_text("Slot label")).changed() {
                            changed = true;
                        }
                        if action_editor(ui, pal, st, &format!("res-wh-{pg:?}-{}", self.selected_roulette_slot), &mut slot.action, &wfs, &sigs) {
                            changed = true;
                        }
                    }
                }
            });

            card(&mut cols[1], pal, st, |ui| {
                ui.horizontal(|ui| {
                    let (ir, _) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
                    draw_egui_icon(ui.painter(), IconId::for_resolve_page(pg), ir.center(), 17.5, pal.accent_text);
                    ui.label(
                        RichText::new(format!("{} · quick actions", pg.label()))
                            .font(font_semi(st.fs(13.5)))
                            .color(pal.label_primary),
                    );
                });
                ui.add_space(6.0);
                egui::Frame::new()
                    .fill(pal.accent_soft)
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::symmetric(10, 8))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let (ir, _) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::hover());
                            draw_egui_icon(ui.painter(), IconId::Lock, ir.center(), 15.0, pal.accent_text);
                            ui.label(
                                RichText::new("Top dock (Alt + 1 finger) stays locked globally: Screenshot · Mute · Play/Pause · Antigravity.")
                                    .font(font_reg(st.fs(11.4)))
                                    .color(pal.label_secondary),
                            );
                        });
                    });
                ui.add_space(10.0);
                ui.label(
                    RichText::new("Tap any 2-finger wheel action below to test it live:")
                        .font(font_reg(st.fs(11.5)))
                        .color(pal.label_tertiary),
                );
                ui.add_space(6.0);
                let page_cfg = self.config.profiles[ridx].resolve_page_mut(pg);
                let slots_preview = page_cfg.roulette.clone();
                let mut fire: Option<Action> = None;
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                    for sl in &slots_preview {
                        let ic = IconId::for_slot(sl.icon.as_deref(), &sl.action, false);
                        let (r, resp) = ui.allocate_exact_size(Vec2::new(112.0, 34.0), Sense::click());
                        ui.painter().rect_filled(
                            r,
                            CornerRadius::same(9),
                            if resp.hovered() { pal.accent_soft } else { pal.card_alt_bg },
                        );
                        ui.painter().rect_stroke(
                            r,
                            CornerRadius::same(9),
                            Stroke::new(1.0_f32, if resp.hovered() { pal.accent_fill } else { pal.border_subtle }),
                            StrokeKind::Inside,
                        );
                        draw_egui_icon(ui.painter(), ic, Pos2::new(r.left() + 18.0, r.center().y), 15.5, pal.accent_text);
                        ui.painter().text(
                            Pos2::new(r.left() + 33.0, r.center().y),
                            Align2::LEFT_CENTER,
                            short_str(&sl.display_label(), 11),
                            font_semi(st.fs(11.5)),
                            pal.label_primary,
                        );
                        if resp.clicked() {
                            fire = Some(sl.action.clone());
                        }
                    }
                });
                ui.add_space(10.0);
                if secondary_btn(ui, pal, st, "Customize icons & slots in Roulette").clicked() {
                    if let Some(idx) = self.resolve_profile_idx() {
                        self.selected_profile_idx = idx;
                    }
                    self.selected_resolve_page = pg;
                    self.page = Page::Roulette;
                }
                if let Some(a) = fire {
                    let _ = self.engine.cmd_tx.send(EngineCmd::Execute(a));
                }
            });
        });

        if changed {
            self.commit(ui.ctx());
        }
    }

    fn page_roulette(&mut self, ui: &mut egui::Ui, pal: Palette) {
        let st = self.ui_cfg();
        let gap = self.config.ui_density.gap();
        let pidx = self.profile_idx();

        // Profile selector strip
        card(ui, pal, st, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Profile:").font(font_semi(st.fs(12.5))).color(pal.label_secondary));
                for (i, p) in self.config.profiles.iter().enumerate() {
                    let sel = i == pidx;
                    let btn = egui::Button::new(
                        RichText::new(&p.name)
                            .font(font_semi(st.fs(12.0)))
                            .color(if sel { pal.on_accent } else { pal.label_primary }),
                    )
                    .fill(if sel { pal.accent_fill } else { pal.card_alt_bg })
                    .stroke(Stroke::NONE)
                    .corner_radius(CornerRadius::same(16))
                    .min_size(Vec2::new(0.0, 28.0));
                    if ui.add(btn).clicked() {
                        self.selected_profile_idx = i;
                        self.selected_roulette_slot = 0;
                    }
                }
            });
            if self.config.profiles[pidx].is_resolve() {
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Resolve page:").font(font_reg(st.fs(12.0))).color(pal.label_tertiary));
                    for pg in ResolvePage::WORKSPACE_PAGES {
                        let sel = self.selected_resolve_page == pg;
                        if ui.selectable_label(sel, pg.label()).clicked() {
                            self.selected_resolve_page = pg;
                            self.selected_roulette_slot = 0;
                        }
                    }
                });
            }
        });

        ui.add_space(gap);

        let is_resolve = self.config.profiles[pidx].is_resolve();
        let resolve_pg = if self.selected_resolve_page == ResolvePage::ProjectManager {
            ResolvePage::Edit
        } else {
            self.selected_resolve_page
        };
        let preview_title = if is_resolve {
            format!("Resolve · {}", resolve_pg.label())
        } else {
            self.config.profiles[pidx].name.clone()
        };

        let workflows = self.config.workflows.clone();
        let sigs = self.signatures.clone();
        let mut changed = false;
        let mut test_act: Option<Action> = None;
        let mut preview_slots: Option<Vec<RouletteSlot>> = None;

        ui.columns(2, |cols| {
            // Left: Dynamic 1..=12 circular wheel preview
            card(&mut cols[0], pal, st, |ui| {
                let slots_ref = if is_resolve {
                    &self.config.profiles[pidx].resolve_page_mut(resolve_pg).roulette
                } else {
                    &self.config.profiles[pidx].roulette
                };
                let n = slots_ref.len().max(1);
                if self.selected_roulette_slot >= n {
                    self.selected_roulette_slot = n - 1;
                }
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("{} slot{} (click wedge to edit)", n, if n == 1 { "" } else { "s" }))
                            .font(font_semi(st.fs(13.0)))
                            .color(pal.label_primary),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if secondary_btn(ui, pal, st, "Preview").clicked() {
                            preview_slots = Some(slots_ref.clone());
                        }
                    });
                });
                ui.add_space(8.0);
                let size = ui.available_width().clamp(240.0, 330.0);
                let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
                let painter = ui.painter_at(rect);
                let c = rect.center();
                let outer_r = size * 0.45;
                let inner_r = outer_r * 0.36;

                if resp.clicked() {
                    if let Some(pos) = resp.interact_pointer_pos() {
                        let dx = pos.x - c.x;
                        let dy = pos.y - c.y;
                        let dist = dx.hypot(dy);
                        if dist >= inner_r && dist <= outer_r + 10.0 {
                            if n == 1 {
                                self.selected_roulette_slot = 0;
                            } else {
                                let mut a = dy.atan2(dx) + FRAC_PI_2;
                                if a < 0.0 {
                                    a += TAU;
                                }
                                let sector = TAU / n as f32;
                                self.selected_roulette_slot = (((a + sector * 0.5) / sector).floor() as usize) % n;
                            }
                        }
                    }
                }

                painter.circle_filled(c, outer_r, pal.card_alt_bg);
                painter.circle_stroke(c, outer_r, Stroke::new(1.0_f32, pal.border_subtle));

                let sector = TAU / n as f32;
                for (i, slot) in slots_ref.iter().enumerate() {
                    let mid = if n == 1 { -FRAC_PI_2 } else { -FRAC_PI_2 + i as f32 * sector };
                    let a0 = mid - sector * 0.5;
                    let a1 = mid + sector * 0.5;
                    let is_sel = i == self.selected_roulette_slot;

                    if is_sel && n >= 2 {
                        let mut pts = Vec::with_capacity(20);
                        for k in 0..=8 {
                            let ang = a0 + (a1 - a0) * (k as f32 / 8.0);
                            pts.push(Pos2::new(c.x + ang.cos() * (outer_r - 2.0), c.y + ang.sin() * (outer_r - 2.0)));
                        }
                        for k in (0..=8).rev() {
                            let ang = a0 + (a1 - a0) * (k as f32 / 8.0);
                            pts.push(Pos2::new(c.x + ang.cos() * (inner_r + 2.0), c.y + ang.sin() * (inner_r + 2.0)));
                        }
                        painter.add(Shape::convex_polygon(pts, pal.accent_soft, Stroke::new(1.5_f32, pal.accent_fill)));
                    } else if is_sel && n == 1 {
                        painter.circle_stroke(c, (inner_r + outer_r) * 0.5, Stroke::new(outer_r - inner_r - 4.0, pal.accent_soft));
                    }

                    if n >= 2 {
                        let p0 = Pos2::new(c.x + a0.cos() * inner_r, c.y + a0.sin() * inner_r);
                        let p1 = Pos2::new(c.x + a0.cos() * outer_r, c.y + a0.sin() * outer_r);
                        painter.line_segment([p0, p1], Stroke::new(1.0_f32, pal.separator));
                    }

                    let r_mid = (inner_r + outer_r) * 0.52;
                    let lp = Pos2::new(c.x + mid.cos() * r_mid, c.y + mid.sin() * r_mid);
                    let icon = IconId::for_slot(slot.icon.as_deref(), &slot.action, false);
                    draw_egui_icon(
                        &painter,
                        icon,
                        lp + Vec2::new(0.0, -7.0),
                        if is_sel { 18.0 } else { 15.5 },
                        if is_sel { pal.accent_fill } else { pal.label_secondary },
                    );
                    painter.text(
                        lp + Vec2::new(0.0, 9.5),
                        Align2::CENTER_CENTER,
                        short_str(&slot.display_label(), 9),
                        font_semi(st.fs(10.2)),
                        if is_sel { pal.label_primary } else { pal.label_secondary },
                    );
                }

                painter.circle_filled(c, inner_r, pal.card_bg);
                painter.circle_stroke(c, inner_r, Stroke::new(1.0_f32, pal.border_subtle));
                if let Some(sel_sl) = slots_ref.get(self.selected_roulette_slot) {
                    let sel_ic = IconId::for_slot(sel_sl.icon.as_deref(), &sel_sl.action, false);
                    draw_egui_icon(&painter, sel_ic, c + Vec2::new(0.0, -14.0), 19.0, pal.accent_text);
                    painter.text(c + Vec2::new(0.0, 5.0), Align2::CENTER_CENTER, short_str(&sel_sl.display_label(), 12), font_semi(st.fs(11.6)), pal.label_primary);
                    painter.text(c + Vec2::new(0.0, 20.0), Align2::CENTER_CENTER, format!("{}/{}", self.selected_roulette_slot + 1, n), font_reg(st.fs(10.2)), pal.label_tertiary);
                }
            });

            // Right: Dynamic add/remove/reorder + slot editor
            card(&mut cols[1], pal, st, |ui| {
                let slots_vec = if is_resolve {
                    &mut self.config.profiles[pidx].resolve_page_mut(resolve_pg).roulette
                } else {
                    &mut self.config.profiles[pidx].roulette
                };
                ui.horizontal_wrapped(|ui| {
                    if slots_vec.len() < 12 && primary_btn(ui, pal, st, "+ Add slot").clicked() {
                        slots_vec.push(RouletteSlot::new("New action", Action::SnipScreen));
                        self.selected_roulette_slot = slots_vec.len() - 1;
                        changed = true;
                    }
                    if slots_vec.len() > 1 && secondary_btn(ui, pal, st, "Remove slot").clicked() {
                        let rm = self.selected_roulette_slot.min(slots_vec.len() - 1);
                        slots_vec.remove(rm);
                        self.selected_roulette_slot = rm.min(slots_vec.len().saturating_sub(1));
                        changed = true;
                    }
                    if self.selected_roulette_slot > 0 && secondary_btn(ui, pal, st, "Move earlier").clicked() {
                        let i = self.selected_roulette_slot;
                        slots_vec.swap(i, i - 1);
                        self.selected_roulette_slot = i - 1;
                        changed = true;
                    }
                    if self.selected_roulette_slot + 1 < slots_vec.len() && secondary_btn(ui, pal, st, "Move later").clicked() {
                        let i = self.selected_roulette_slot;
                        slots_vec.swap(i, i + 1);
                        self.selected_roulette_slot = i + 1;
                        changed = true;
                    }
                });

                ui.add_space(10.0);
                ui.separator();
                ui.add_space(8.0);

                let cur_idx = self.selected_roulette_slot.min(slots_vec.len().saturating_sub(1));
                let slot_total = slots_vec.len();
                if let Some(slot) = slots_vec.get_mut(cur_idx) {
                    ui.label(
                        RichText::new(format!("Slot {} of {} · {preview_title}", cur_idx + 1, slot_total))
                            .font(font_semi(st.fs(14.0)))
                            .color(pal.label_primary),
                    );
                    ui.add_space(8.0);
                    ui.label(RichText::new("Label").font(font_semi(st.fs(12.0))).color(pal.label_secondary));
                    if ui.add(egui::TextEdit::singleline(&mut slot.label).desired_width(240.0).hint_text("Auto from action")).changed() {
                        changed = true;
                    }
                    ui.add_space(8.0);
                    ui.label(RichText::new("Action").font(font_semi(st.fs(12.0))).color(pal.label_secondary));
                    if action_editor(ui, pal, st, &format!("roulette-{pidx}-{cur_idx}"), &mut slot.action, &workflows, &sigs) {
                        changed = true;
                    }
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Icon").font(font_semi(st.fs(12.0))).color(pal.label_secondary));
                        let auto_sel = slot.icon.is_none();
                        if ui.selectable_label(auto_sel, "Auto").clicked() && !auto_sel {
                            slot.icon = None;
                            changed = true;
                        }
                    });
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(5.0, 5.0);
                        let effective = IconId::for_slot(slot.icon.as_deref(), &slot.action, false);
                        for ic in IconId::PICKABLE {
                            let is_active = slot.icon.as_deref() == Some(ic.key())
                                || (slot.icon.is_none() && effective == ic);
                            let (ir, resp) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::click());
                            ui.painter().rect_filled(
                                ir,
                                CornerRadius::same(8),
                                if is_active {
                                    pal.accent_soft
                                } else if resp.hovered() {
                                    pal.nav_hover_bg
                                } else {
                                    pal.card_alt_bg
                                },
                            );
                            ui.painter().rect_stroke(
                                ir,
                                CornerRadius::same(8),
                                Stroke::new(
                                    if is_active { 1.4_f32 } else { 1.0_f32 },
                                    if is_active { pal.accent_fill } else { pal.border_subtle },
                                ),
                                StrokeKind::Inside,
                            );
                            draw_egui_icon(
                                ui.painter(),
                                ic,
                                ir.center(),
                                16.5,
                                if is_active { pal.accent_fill } else { pal.label_secondary },
                            );
                            if resp.on_hover_text(ic.label()).clicked() {
                                slot.icon = Some(ic.key().to_string());
                                changed = true;
                            }
                        }
                    });
                    ui.add_space(12.0);
                    if secondary_btn(ui, pal, st, "Test action").clicked() {
                        test_act = Some(slot.action.clone());
                    }
                }
            });
        });

        if let Some(slots) = preview_slots {
            let _ = self.engine.cmd_tx.send(EngineCmd::PreviewRoulette { slots, title: preview_title });
        }
        if let Some(a) = test_act {
            let _ = self.engine.cmd_tx.send(EngineCmd::Execute(a));
        }
        if changed {
            self.commit(ui.ctx());
        }
    }

    fn page_profiles(&mut self, ui: &mut egui::Ui, pal: Palette, snap: &UiSnapshot) {
        let st = self.ui_cfg();
        let gap = self.config.ui_density.gap();
        let pidx = self.profile_idx();
        let mut changed = false;

        card(ui, pal, st, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new("Auto-switch profiles by active app").font(font_semi(st.fs(13.5))).color(pal.label_primary));
                    ui.label(
                        RichText::new("Global, DaVinci Resolve, Premiere Pro, VS Code, Web Browser + custom apps.")
                            .font(font_reg(st.fs(11.5)))
                            .color(pal.label_tertiary),
                    );
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if toggle_switch(ui, pal, &mut self.config.auto_switch_profiles) {
                        changed = true;
                    }
                });
            });
            ui.add_space(10.0);
            ui.separator();
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.new_profile_name).desired_width(140.0).hint_text("Profile name"));
                ui.add(egui::TextEdit::singleline(&mut self.new_profile_exe).desired_width(150.0).hint_text("app.exe"));
                if primary_btn(ui, pal, st, "+ New profile").clicked() && !self.new_profile_name.trim().is_empty() {
                    let name = self.new_profile_name.trim().to_string();
                    let exe = self.new_profile_exe.trim().to_string();
                    let mut prof = AppProfile::global_default();
                    prof.id = format!("custom-{}", self.config.profiles.len() + 1);
                    prof.name = name;
                    prof.exe_patterns = if exe.is_empty() { vec![] } else { vec![exe] };
                    self.config.profiles.push(prof);
                    self.selected_profile_idx = self.config.profiles.len() - 1;
                    self.new_profile_name.clear();
                    self.new_profile_exe.clear();
                    changed = true;
                }
                if secondary_btn(ui, pal, st, "Refresh apps").clicked() {
                    let _ = self.engine.cmd_tx.send(EngineCmd::RefreshRunningApps);
                }
                if !snap.running_apps.is_empty() {
                    egui::ComboBox::from_id_salt("pick-running")
                        .selected_text("Pick running app…")
                        .width(160.0)
                        .show_ui(ui, |ui| {
                            for (exe, title) in &snap.running_apps {
                                let label = format!("{exe} — {}", short_str(title, 22));
                                if ui.selectable_label(false, label).clicked() {
                                    self.new_profile_name = exe.trim_end_matches(".exe").to_string();
                                    self.new_profile_exe = exe.clone();
                                }
                            }
                        });
                }
            });
        });

        ui.add_space(gap);

        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
            for (i, p) in self.config.profiles.iter().enumerate() {
                let sel = i == pidx;
                let btn = egui::Button::new(
                    RichText::new(&p.name)
                        .font(font_semi(st.fs(12.2)))
                        .color(if sel { pal.on_accent } else { pal.label_primary }),
                )
                .fill(if sel { pal.accent_fill } else { pal.card_bg })
                .stroke(Stroke::new(1.0_f32, pal.border_subtle))
                .corner_radius(CornerRadius::same(16))
                .min_size(Vec2::new(0.0, 29.0));
                if ui.add(btn).clicked() {
                    self.selected_profile_idx = i;
                }
            }
        });

        ui.add_space(gap);

        let mut remove_idx: Option<usize> = None;

        card(ui, pal, st, |ui| {
            let p = &mut self.config.profiles[pidx];
            ui.horizontal(|ui| {
                ui.label(RichText::new(&p.name).font(font_semi(st.fs(16.0))).color(pal.label_primary));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if !p.is_global() {
                        if ui.add(egui::Button::new(RichText::new("Delete").color(pal.danger_text)).fill(Color32::TRANSPARENT)).clicked() {
                            remove_idx = Some(pidx);
                        }
                        if toggle_switch(ui, pal, &mut p.enabled) {
                            changed = true;
                        }
                    }
                    if p.is_resolve() && secondary_btn(ui, pal, st, "Open Resolve Hub").clicked() {
                        self.page = Page::Resolve;
                    }
                });
            });

            if !p.is_global() {
                ui.add_space(6.0);
                let mut exes = p.exe_patterns.join(", ");
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Match processes:").font(font_reg(st.fs(12.0))).color(pal.label_secondary));
                    if ui.add(egui::TextEdit::singleline(&mut exes).desired_width(300.0)).changed() {
                        p.exe_patterns = exes
                            .split(',')
                            .map(|s| s.trim().to_string())
                            .filter(|s| !s.is_empty())
                            .collect();
                        changed = true;
                    }
                });
            }

            ui.add_space(12.0);
            ui.label(RichText::new("Edge zone modes").font(font_semi(st.fs(13.0))).color(pal.label_primary));
            ui.add_space(6.0);
            ui.columns(3, |cols| {
                cols[0].label(RichText::new("Left edge").font(font_reg(st.fs(11.5))).color(pal.label_tertiary));
                egui::ComboBox::from_id_salt(("left-mode", pidx))
                    .selected_text(p.left_mode.label())
                    .width(cols[0].available_width() - 8.0)
                    .show_ui(&mut cols[0], |ui| {
                        for m in SideMode::ALL {
                            if ui.selectable_label(p.left_mode == m, m.label()).clicked() {
                                p.left_mode = m;
                                changed = true;
                            }
                        }
                    });
                cols[1].label(RichText::new("Right edge").font(font_reg(st.fs(11.5))).color(pal.label_tertiary));
                egui::ComboBox::from_id_salt(("right-mode", pidx))
                    .selected_text(p.right_mode.label())
                    .width(cols[1].available_width() - 8.0)
                    .show_ui(&mut cols[1], |ui| {
                        for m in SideMode::ALL {
                            if ui.selectable_label(p.right_mode == m, m.label()).clicked() {
                                p.right_mode = m;
                                changed = true;
                            }
                        }
                    });
                cols[2].label(RichText::new("Bottom edge").font(font_reg(st.fs(11.5))).color(pal.label_tertiary));
                egui::ComboBox::from_id_salt(("bot-mode", pidx))
                    .selected_text(p.bottom_mode.label())
                    .width(cols[2].available_width() - 8.0)
                    .show_ui(&mut cols[2], |ui| {
                        for m in BottomMode::ALL {
                            if ui.selectable_label(p.bottom_mode == m, m.label()).clicked() {
                                p.bottom_mode = m;
                                changed = true;
                            }
                        }
                    });
            });

            ui.add_space(14.0);
            egui::Frame::new()
                .fill(pal.card_alt_bg)
                .stroke(Stroke::new(1.0_f32, pal.border_subtle))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::symmetric(12, 10))
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        let (ir, _) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::hover());
                        draw_egui_icon(ui.painter(), IconId::Lock, ir.center(), 15.0, pal.accent_text);
                        ui.label(
                            RichText::new("Top dock (Alt + 1 finger) stays locked globally: Screenshot · Mute · Play/Pause · Antigravity.")
                                .font(font_reg(st.fs(12.0)))
                                .color(pal.label_secondary),
                        );
                        if secondary_btn(ui, pal, st, "Edit 2-finger Roulette").clicked() {
                            self.page = Page::Roulette;
                        }
                    });
                });
        });

        if let Some(ri) = remove_idx {
            self.config.profiles.remove(ri);
            self.selected_profile_idx = 0;
            changed = true;
        }
        if changed {
            self.commit(ui.ctx());
        }
    }

    fn page_automations(&mut self, ui: &mut egui::Ui, pal: Palette) {
        let st = self.ui_cfg();
        let gap = self.config.ui_density.gap();
        let mut changed = false;
        let mut run_wf: Option<Workflow> = None;

        card(ui, pal, st, |ui| {
            ui.horizontal_wrapped(|ui| {
                if primary_btn(ui, pal, st, "+ New workflow").clicked() {
                    let id = format!("wf-{}", self.config.workflows.len() + 1);
                    self.config.workflows.push(Workflow {
                        id,
                        name: format!("Workflow {}", self.config.workflows.len() + 1),
                        description: "Custom automation chain".into(),
                        steps: vec![WorkflowStep::Notify("Workflow ran".into())],
                    });
                    self.selected_workflow_idx = self.config.workflows.len() - 1;
                    changed = true;
                }
                if secondary_btn(ui, pal, st, "Export .fluxpad").clicked() {
                    if let Some(path) = actions::save_file_dialog(
                        self.root_hwnd,
                        "FluxPad Pack (*.fluxpad)\0*.fluxpad\0JSON (*.json)\0*.json\0\0",
                        "fluxpad-pack.fluxpad",
                        "Export profiles & workflows",
                    ) {
                        match export_pack(&self.config).and_then(|j| std::fs::write(&path, j).map_err(|e| e.to_string())) {
                            Ok(()) => self.set_notice("Exported .fluxpad pack.", true),
                            Err(e) => self.set_notice(e, false),
                        }
                    }
                }
                if secondary_btn(ui, pal, st, "Import .fluxpad").clicked() {
                    if let Some(path) = actions::open_file_dialog(
                        self.root_hwnd,
                        "FluxPad Pack (*.fluxpad;*.json)\0*.fluxpad;*.json\0All (*.*)\0*.*\0\0",
                        "Import profiles & workflows",
                    ) {
                        match std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|raw| import_pack(&raw, &mut self.config)) {
                            Ok((pc, wc)) => {
                                changed = true;
                                self.set_notice(format!("Imported {pc} profiles & {wc} workflows."), true);
                            }
                            Err(e) => self.set_notice(e, false),
                        }
                    }
                }
            });
        });

        ui.add_space(gap);

        if self.config.workflows.is_empty() {
            card(ui, pal, st, |ui| {
                ui.label(RichText::new("No workflows yet. Create one above.").color(pal.label_secondary));
            });
            return;
        }
        if self.selected_workflow_idx >= self.config.workflows.len() {
            self.selected_workflow_idx = 0;
        }

        ui.horizontal_wrapped(|ui| {
            for (i, w) in self.config.workflows.iter().enumerate() {
                let sel = i == self.selected_workflow_idx;
                let btn = egui::Button::new(
                    RichText::new(&w.name)
                        .font(font_semi(st.fs(12.2)))
                        .color(if sel { pal.on_accent } else { pal.label_primary }),
                )
                .fill(if sel { pal.accent_fill } else { pal.card_bg })
                .stroke(Stroke::new(1.0_f32, pal.border_subtle))
                .corner_radius(CornerRadius::same(16))
                .min_size(Vec2::new(0.0, 28.0));
                if ui.add(btn).clicked() {
                    self.selected_workflow_idx = i;
                }
            }
        });

        ui.add_space(gap);

        let wf_list_clone = self.config.workflows.clone();
        let sigs = self.signatures.clone();
        let mut del_wf = false;
        let wi = self.selected_workflow_idx;

        card(ui, pal, st, |ui| {
            let wf = &mut self.config.workflows[wi];
            ui.horizontal(|ui| {
                if ui.add(egui::TextEdit::singleline(&mut wf.name).desired_width(220.0)).changed() {
                    changed = true;
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.add(egui::Button::new(RichText::new("Delete").color(pal.danger_text)).fill(Color32::TRANSPARENT)).clicked() {
                        del_wf = true;
                    }
                    if primary_btn(ui, pal, st, "Run now").clicked() {
                        run_wf = Some(wf.clone());
                    }
                });
            });
            ui.add_space(4.0);
            if ui.add(egui::TextEdit::singleline(&mut wf.description).desired_width(ui.available_width().min(480.0)).hint_text("Short description")).changed() {
                changed = true;
            }
            ui.add_space(10.0);

            let mut remove_step: Option<usize> = None;
            let mut move_up: Option<usize> = None;
            for (si, step) in wf.steps.iter_mut().enumerate() {
                egui::Frame::new()
                    .fill(pal.card_alt_bg)
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::symmetric(12, 8))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let badge = match step {
                                WorkflowStep::Do(_) => "DO",
                                WorkflowStep::DelayMs(_) => "WAIT",
                                WorkflowStep::Notify(_) => "TOAST",
                                WorkflowStep::SetFlag { .. } => "FLAG",
                                WorkflowStep::ToggleFlag(_) => "TOGGLE",
                                WorkflowStep::If { .. } => "IF / ELSE",
                            };
                            ui.label(RichText::new(format!("{}. {badge}", si + 1)).font(font_semi(st.fs(11.5))).color(pal.accent_text));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.small_button("×").clicked() {
                                    remove_step = Some(si);
                                }
                                if si > 0 && ui.small_button("↑").clicked() {
                                    move_up = Some(si);
                                }
                            });
                        });
                        match step {
                            WorkflowStep::Do(a) => {
                                if action_editor(ui, pal, st, &format!("wf-{wi}-{si}"), a, &wf_list_clone, &sigs) {
                                    changed = true;
                                }
                            }
                            WorkflowStep::DelayMs(ms) => {
                                let mut f = *ms as f32;
                                let txt = format!("{ms} ms");
                                if slider_f32(ui, pal, st, &mut f, 20.0..=5000.0, &txt) {
                                    *ms = f.round() as u64;
                                    changed = true;
                                }
                            }
                            WorkflowStep::Notify(msg) => {
                                if ui.add(egui::TextEdit::singleline(msg).desired_width(300.0)).changed() {
                                    changed = true;
                                }
                            }
                            WorkflowStep::SetFlag { name, value } => {
                                ui.horizontal(|ui| {
                                    if ui.add(egui::TextEdit::singleline(name).desired_width(140.0)).changed() {
                                        changed = true;
                                    }
                                    if ui.checkbox(value, "Set ON").changed() {
                                        changed = true;
                                    }
                                });
                            }
                            WorkflowStep::ToggleFlag(name) => {
                                if ui.add(egui::TextEdit::singleline(name).desired_width(160.0)).changed() {
                                    changed = true;
                                }
                            }
                            WorkflowStep::If { condition, then_steps, else_steps } => {
                                ui.label(RichText::new(condition.summary()).font(font_semi(st.fs(12.0))).color(pal.label_primary));
                                ui.label(
                                    RichText::new(format!("THEN: {} step(s)   ·   ELSE: {} step(s)", then_steps.len(), else_steps.len()))
                                        .font(font_reg(st.fs(11.5)))
                                        .color(pal.label_tertiary),
                                );
                            }
                        }
                    });
                ui.add_space(6.0);
            }
            if let Some(ri) = remove_step {
                wf.steps.remove(ri);
                changed = true;
            } else if let Some(mi) = move_up {
                wf.steps.swap(mi, mi - 1);
                changed = true;
            }

            ui.horizontal_wrapped(|ui| {
                if secondary_btn(ui, pal, st, "+ Action").clicked() {
                    wf.steps.push(WorkflowStep::Do(Action::Hotkey { combo: "Ctrl+B".into(), name: "Split".into() }));
                    changed = true;
                }
                if secondary_btn(ui, pal, st, "+ Delay").clicked() {
                    wf.steps.push(WorkflowStep::DelayMs(150));
                    changed = true;
                }
                if secondary_btn(ui, pal, st, "+ Toast").clicked() {
                    wf.steps.push(WorkflowStep::Notify("Done!".into()));
                    changed = true;
                }
                if secondary_btn(ui, pal, st, "+ Toggle flag").clicked() {
                    wf.steps.push(WorkflowStep::ToggleFlag("focus".into()));
                    changed = true;
                }
            });
        });

        if del_wf {
            self.config.workflows.remove(wi);
            self.selected_workflow_idx = 0;
            changed = true;
        }
        if let Some(wf) = run_wf {
            let _ = self.engine.cmd_tx.send(EngineCmd::RunWorkflow(wf));
        }
        if changed {
            self.commit(ui.ctx());
        }
    }

    fn page_signatures(&mut self, ui: &mut egui::Ui, pal: Palette) {
        let st = self.ui_cfg();
        let gap = self.config.ui_density.gap();
        card(ui, pal, st, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Name:").font(font_semi(st.fs(12.0))).color(pal.label_secondary));
                ui.add(egui::TextEdit::singleline(&mut self.sig_name).desired_width(180.0));
                ui.add_space(10.0);
                for col in InkColor::ALL {
                    let [r, g, b] = col.rgb();
                    let sel = self.sig_color == col;
                    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::click());
                    ui.painter().circle_filled(rect.center(), 9.0, Color32::from_rgb(r, g, b));
                    if sel {
                        ui.painter().circle_stroke(rect.center(), 11.5, Stroke::new(2.0_f32, pal.accent_fill));
                    } else {
                        ui.painter().circle_stroke(rect.center(), 9.0, Stroke::new(1.0_f32, pal.border_subtle));
                    }
                    if resp.clicked() {
                        self.sig_color = col;
                    }
                }
                ui.add_space(8.0);
                ui.checkbox(&mut self.sig_dark_paper, "Dark paper preview");
            });

            ui.add_space(10.0);
            let pad_w = ui.available_width().max(260.0);
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(pad_w, 190.0), Sense::click_and_drag());
            let paper = if self.sig_dark_paper {
                Color32::from_rgb(24, 24, 28)
            } else {
                Color32::from_rgb(252, 252, 253)
            };
            let painter = ui.painter_at(rect);
            painter.rect_filled(rect, CornerRadius::same(12), paper);
            painter.rect_stroke(rect, CornerRadius::same(12), Stroke::new(1.0_f32, pal.border_subtle), StrokeKind::Inside);

            let base_y = rect.bottom() - 42.0;
            painter.line_segment(
                [Pos2::new(rect.left() + 28.0, base_y), Pos2::new(rect.right() - 28.0, base_y)],
                Stroke::new(1.0_f32, if self.sig_dark_paper { Color32::from_rgba_unmultiplied(255, 255, 255, 32) } else { Color32::from_rgba_unmultiplied(0, 0, 0, 26) }),
            );

            if resp.dragged() {
                if let Some(pos) = resp.interact_pointer_pos() {
                    let p = Point {
                        x: ((pos.x - rect.left()) / rect.width()).clamp(0.0, 1.0),
                        y: ((pos.y - rect.top()) / rect.height()).clamp(0.0, 1.0),
                    };
                    if self.sig_active.last().map(|q| distance(*q, p) > 0.002).unwrap_or(true) {
                        self.sig_active.push(p);
                    }
                }
            } else if resp.drag_stopped() && !self.sig_active.is_empty() {
                let stk = std::mem::take(&mut self.sig_active);
                if stk.len() >= 2 {
                    self.sig_strokes.push(stk);
                }
            }

            let [ir, ig, ib] = self.sig_color.rgb();
            let ink = Color32::from_rgb(ir, ig, ib);
            let draw_vec = |pts: &[Point]| {
                for win in pts.windows(2) {
                    let a = Pos2::new(rect.left() + win[0].x * rect.width(), rect.top() + win[0].y * rect.height());
                    let b = Pos2::new(rect.left() + win[1].x * rect.width(), rect.top() + win[1].y * rect.height());
                    let spd = (b - a).length();
                    let w = (self.sig_thickness * (1.28 - (spd / 22.0).clamp(0.0, 0.72))).clamp(1.2, self.sig_thickness * 1.35);
                    painter.line_segment([a, b], Stroke::new(w, ink));
                }
            };
            for stk in &self.sig_strokes {
                draw_vec(stk);
            }
            draw_vec(&self.sig_active);

            if self.sig_strokes.is_empty() && self.sig_active.is_empty() {
                painter.text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    "Sign here with your trackpad or mouse",
                    font_reg(st.fs(13.0)),
                    if self.sig_dark_paper { Color32::from_rgb(132, 134, 146) } else { Color32::from_rgb(138, 140, 152) },
                );
            }

            ui.add_space(10.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Ink width:").font(font_reg(st.fs(12.0))).color(pal.label_secondary));
                let wt = format!("{:.1} px", self.sig_thickness);
                slider_f32(ui, pal, st, &mut self.sig_thickness, 1.5..=8.0, &wt);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if primary_btn(ui, pal, st, "Save signature PNG").clicked() {
                        let asset = SignatureAsset {
                            name: self.sig_name.clone(),
                            strokes: self.sig_strokes.clone(),
                            color: self.sig_color,
                            thickness: self.sig_thickness,
                        };
                        match signature::save_signature(&asset) {
                            Ok(_) => {
                                self.signatures = signature::list_signatures();
                                self.set_notice(format!("Saved \"{}\" locally as transparent PNG.", self.sig_name), true);
                            }
                            Err(e) => self.set_notice(e, false),
                        }
                    }
                    if secondary_btn(ui, pal, st, "Undo").clicked() {
                        self.sig_strokes.pop();
                    }
                    if secondary_btn(ui, pal, st, "Clear").clicked() {
                        self.sig_strokes.clear();
                        self.sig_active.clear();
                    }
                });
            });
        });

        ui.add_space(gap);

        card(ui, pal, st, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Saved signatures (100% local)").font(font_semi(st.fs(13.5))).color(pal.label_primary));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if secondary_btn(ui, pal, st, "Open folder").clicked() {
                        actions::open_path_in_explorer(&signature::signatures_dir());
                    }
                    ui.checkbox(&mut self.sig_auto_paste, "Auto Ctrl+V");
                });
            });
            ui.add_space(8.0);
            if self.signatures.is_empty() {
                ui.label(RichText::new("No saved signatures yet.").color(pal.label_tertiary));
            } else {
                let mut del_name: Option<String> = None;
                for asset in &self.signatures {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&asset.name).font(font_semi(st.fs(13.0))).color(pal.label_primary));
                        ui.label(RichText::new(asset.color.label()).font(font_reg(st.fs(11.5))).color(pal.label_tertiary));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.add(egui::Button::new(RichText::new("Delete").color(pal.danger_text)).fill(Color32::TRANSPARENT)).clicked() {
                                del_name = Some(asset.name.clone());
                            }
                            if secondary_btn(ui, pal, st, if self.sig_auto_paste { "Paste now" } else { "Copy PNG" }).clicked() {
                                let name = asset.name.clone();
                                let auto_p = self.sig_auto_paste;
                                let _ = self.engine.cmd_tx.send(EngineCmd::Execute(Action::PasteSignature { name, auto_paste: auto_p }));
                            }
                        });
                    });
                    ui.separator();
                }
                if let Some(dn) = del_name {
                    signature::delete_signature(&dn);
                    self.signatures = signature::list_signatures();
                    self.set_notice(format!("Deleted \"{dn}\"."), true);
                }
            }
        });
    }

    fn page_write_words(&mut self, ui: &mut egui::Ui, pal: Palette, snap: &UiSnapshot) {
        let st = self.ui_cfg();
        let gap = self.config.ui_density.gap();
        let mut changed = false;

        card(ui, pal, st, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new("Offline Windows Handwriting").font(font_semi(st.fs(14.0))).color(pal.label_primary));
                    let eng = handwriting::recognizer_name()
                        .unwrap_or_else(|| "Windows InkRecognizerContainer (built-in, 100% offline)".into());
                    ui.label(RichText::new(eng).font(font_reg(st.fs(11.5))).color(pal.label_tertiary));
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if snap.writing_active {
                        if secondary_btn(ui, pal, st, "Exit live pad").clicked() {
                            let _ = self.engine.cmd_tx.send(EngineCmd::ExitWriteWords);
                        }
                    } else if primary_btn(ui, pal, st, "Launch live overlay").clicked() {
                        let _ = self.engine.cmd_tx.send(EngineCmd::EnterWriteWords);
                    }
                });
            });

            ui.add_space(10.0);
            let pad_w = ui.available_width().max(260.0);
            let pad_h = 176.0_f32;
            self.ink_pad_aspect = (pad_w / pad_h).clamp(0.5, 8.0);
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(pad_w, pad_h), Sense::click_and_drag());
            let painter = ui.painter_at(rect);
            painter.rect_filled(rect, CornerRadius::same(12), pal.input_bg);
            painter.rect_stroke(rect, CornerRadius::same(12), Stroke::new(1.0_f32, pal.border_subtle), StrokeKind::Inside);

            // Subtle baseline dots so words stay level left-to-right.
            let base_y = rect.top() + rect.height() * 0.72;
            let dot_col = Color32::from_rgba_unmultiplied(pal.label_tertiary.r(), pal.label_tertiary.g(), pal.label_tertiary.b(), 65);
            let mut bx = rect.left() + 24.0;
            while bx < rect.right() - 24.0 {
                painter.circle_filled(Pos2::new(bx, base_y), 1.3, dot_col);
                bx += 12.0;
            }

            if resp.dragged() {
                if let Some(pos) = resp.interact_pointer_pos() {
                    let p = Point {
                        x: ((pos.x - rect.left()) / rect.width()).clamp(0.0, 1.0),
                        y: ((pos.y - rect.top()) / rect.height()).clamp(0.0, 1.0),
                    };
                    if self.ink_active.last().map(|q| distance(*q, p) > 0.002).unwrap_or(true) {
                        self.ink_active.push(p);
                    }
                }
            } else if resp.drag_stopped() && !self.ink_active.is_empty() {
                self.ink_strokes.push(std::mem::take(&mut self.ink_active));
            } else if resp.clicked() {
                if let Some(pos) = resp.interact_pointer_pos() {
                    let p = Point {
                        x: ((pos.x - rect.left()) / rect.width()).clamp(0.0, 1.0),
                        y: ((pos.y - rect.top()) / rect.height()).clamp(0.0, 1.0),
                    };
                    self.ink_strokes.push(vec![p]);
                }
            }

            let draw_st = |pts: &[Point]| {
                if pts.len() == 1 {
                    let a = Pos2::new(rect.left() + pts[0].x * rect.width(), rect.top() + pts[0].y * rect.height());
                    painter.circle_filled(a, 2.2, pal.accent_text);
                    return;
                }
                for win in pts.windows(2) {
                    let a = Pos2::new(rect.left() + win[0].x * rect.width(), rect.top() + win[0].y * rect.height());
                    let b = Pos2::new(rect.left() + win[1].x * rect.width(), rect.top() + win[1].y * rect.height());
                    painter.line_segment([a, b], Stroke::new(3.0_f32, pal.accent_text));
                }
            };
            for stk in &self.ink_strokes {
                draw_st(stk);
            }
            draw_st(&self.ink_active);

            if self.ink_strokes.is_empty() && self.ink_active.is_empty() {
                painter.text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    "Write clearly left-to-right (hold Alt + drag on live pad, pause 1.8 s to commit)",
                    font_reg(st.fs(12.2)),
                    pal.label_tertiary,
                );
            }

            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                let rec_lbl = if self.ink_busy { "Recognizing…" } else { "Recognize" };
                if !self.ink_busy && primary_btn(ui, pal, st, rec_lbl).clicked() && !self.ink_strokes.is_empty() {
                    self.ink_busy = true;
                    self.ink_error = None;
                    let strokes = self.ink_strokes.clone();
                    // Use the actual on-screen pad W:H ratio so drawn letters are never squished!
                    let aspect_x = self.ink_pad_aspect;
                    let slot = self.ink_pending.clone();
                    let ctx = ui.ctx().clone();
                    thread::spawn(move || {
                        let res = handwriting::recognize_candidates(&strokes, aspect_x);
                        *slot.lock().unwrap() = Some(res);
                        ctx.request_repaint();
                    });
                } else if self.ink_busy {
                    ui.label(RichText::new("Recognizing…").font(font_semi(st.fs(12.5))).color(pal.accent_text));
                }
                if secondary_btn(ui, pal, st, "Undo stroke").clicked() {
                    self.ink_strokes.pop();
                    self.ink_active.clear();
                }
                if secondary_btn(ui, pal, st, "Clear pad").clicked() {
                    self.ink_strokes.clear();
                    self.ink_active.clear();
                    self.ink_result.clear();
                    self.ink_candidates.clear();
                    self.ink_error = None;
                }
                if !self.ink_result.is_empty() {
                    ui.label(
                        RichText::new(format!("Result: \"{}\"", self.ink_result))
                            .font(font_semi(st.fs(13.0)))
                            .color(pal.success_text),
                    );
                }
                if let Some(err) = &self.ink_error {
                    ui.label(RichText::new(err).font(font_reg(st.fs(12.0))).color(pal.danger_text));
                }
            });

            if !self.ink_candidates.is_empty() {
                ui.add_space(6.0);
                let cands = self.ink_candidates.clone();
                let mut picked: Option<String> = None;
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Candidates:").font(font_reg(st.fs(11.5))).color(pal.label_tertiary));
                    for c in &cands {
                        let sel = self.ink_result == *c;
                        let btn = egui::Button::new(
                            RichText::new(c)
                                .font(font_semi(st.fs(11.8)))
                                .color(if sel { pal.on_accent } else { pal.label_primary }),
                        )
                        .fill(if sel { pal.accent_fill } else { pal.card_alt_bg })
                        .stroke(Stroke::new(1.0_f32, pal.border_subtle))
                        .corner_radius(CornerRadius::same(14))
                        .min_size(Vec2::new(0.0, 26.0));
                        if ui.add(btn).clicked() {
                            picked = Some(c.clone());
                        }
                    }
                });
                if let Some(txt) = picked {
                    self.ink_result = txt.clone();
                    input::copy_to_clipboard(&txt);
                    self.set_notice(format!("Copied \"{txt}\""), true);
                }
            }

            ui.add_space(10.0);
            ui.separator();
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Auto-commit delay:").font(font_reg(st.fs(12.0))).color(pal.label_secondary));
                let mut f = self.config.handwriting_commit_ms as f32;
                let txt = format!("{} ms", self.config.handwriting_commit_ms);
                if slider_f32(ui, pal, st, &mut f, 450.0..=3000.0, &txt) {
                    self.config.handwriting_commit_ms = f.round() as u64;
                    changed = true;
                }
            });
            ui.horizontal_wrapped(|ui| {
                if ui.checkbox(&mut self.config.handwriting_auto_type, "Auto-type into active app").changed() {
                    changed = true;
                }
                if ui.checkbox(&mut self.config.handwriting_copy_clipboard, "Also copy to clipboard").changed() {
                    changed = true;
                }
            });
        });

        ui.add_space(gap);

        card(ui, pal, st, |ui| {
            ui.label(RichText::new("Quick text snippets").font(font_semi(st.fs(13.5))).color(pal.label_primary));
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.new_snippet_label).desired_width(130.0).hint_text("Label"));
                ui.add(egui::TextEdit::singleline(&mut self.new_snippet_text).desired_width(240.0).hint_text("Phrase to copy or type"));
                if secondary_btn(ui, pal, st, "+ Add").clicked() && !self.new_snippet_text.trim().is_empty() {
                    self.config.snippets.push(TextSnippet {
                        label: if self.new_snippet_label.trim().is_empty() {
                            "Snippet".into()
                        } else {
                            self.new_snippet_label.trim().to_string()
                        },
                        text: self.new_snippet_text.trim().to_string(),
                    });
                    self.new_snippet_label.clear();
                    self.new_snippet_text.clear();
                    changed = true;
                }
            });
            ui.add_space(8.0);
            let mut rem = None;
            let mut copied_lbl: Option<String> = None;
            for (i, sn) in self.config.snippets.iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&sn.label).font(font_semi(st.fs(12.5))).color(pal.label_primary));
                    ui.label(RichText::new(&sn.text).font(font_reg(st.fs(12.0))).color(pal.label_secondary));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.small_button("×").clicked() {
                            rem = Some(i);
                        }
                        if secondary_btn(ui, pal, st, "Copy").clicked() {
                            input::copy_to_clipboard(&sn.text);
                            copied_lbl = Some(sn.label.clone());
                        }
                    });
                });
            }
            if let Some(lbl) = copied_lbl {
                self.set_notice(format!("Copied \"{lbl}\""), true);
            }
            if let Some(ri) = rem {
                self.config.snippets.remove(ri);
                changed = true;
            }
        });

        if changed {
            self.commit(ui.ctx());
        }
    }

    fn page_trackpad(&mut self, ui: &mut egui::Ui, pal: Palette, snap: &UiSnapshot) {
        let st = self.ui_cfg();
        let gap = self.config.ui_density.gap();
        let pidx = self.profile_idx();
        let mut changed = false;

        card(ui, pal, st, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!("Zone layout · {}", self.config.profiles[pidx].name))
                        .font(font_semi(st.fs(14.0)))
                        .color(pal.label_primary),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if secondary_btn(ui, pal, st, "Reset zones").clicked() {
                        self.config.profiles[pidx].zones = Zones::default();
                        changed = true;
                    }
                });
            });
            ui.add_space(6.0);
            let mut z = self.config.profiles[pidx].zones;
            if self.draw_draggable_zones(ui, pal, &mut z, snap) {
                self.config.profiles[pidx].zones = z;
                changed = true;
            }
            let z = &mut self.config.profiles[pidx].zones;
            ui.add_space(8.0);
            ui.columns(2, |cols| {
                let lt = format!("Left {:.0}%", z.left * 100.0);
                let rt = format!("Right {:.0}%", z.right * 100.0);
                let tt = format!("Top {:.0}%", z.top * 100.0);
                let bt = format!("Bottom {:.0}%", z.bottom * 100.0);
                if slider_f32(&mut cols[0], pal, st, &mut z.left, 0.05..=0.40, &lt) {
                    changed = true;
                }
                if slider_f32(&mut cols[0], pal, st, &mut z.right, 0.05..=0.40, &rt) {
                    changed = true;
                }
                if slider_f32(&mut cols[1], pal, st, &mut z.top, 0.08..=0.45, &tt) {
                    changed = true;
                }
                if slider_f32(&mut cols[1], pal, st, &mut z.bottom, 0.08..=0.40, &bt) {
                    changed = true;
                }
            });
        });

        ui.add_space(gap);

        card(ui, pal, st, |ui| {
            ui.label(RichText::new("Tuning & sensitivity").font(font_semi(st.fs(13.5))).color(pal.label_primary));
            ui.add_space(6.0);
            ui.columns(2, |cols| {
                let mut d = self.config.dwell_ms as f32;
                let dt = format!("Dwell {} ms", self.config.dwell_ms);
                if slider_f32(&mut cols[0], pal, st, &mut d, 0.0..=250.0, &dt) {
                    self.config.dwell_ms = d.round() as u64;
                    changed = true;
                }
                let smooth_txt = format!("Smooth {:.2}", self.config.smoothing);
                if slider_f32(&mut cols[0], pal, st, &mut self.config.smoothing, 0.1..=1.0, &smooth_txt) {
                    changed = true;
                }
                let mt = format!("Swipe {:.3}", self.config.movement);
                if slider_f32(&mut cols[1], pal, st, &mut self.config.movement, 0.015..=0.20, &mt) {
                    changed = true;
                }
                if cols[1].checkbox(&mut self.config.auto_bounds, "Auto-calibrate per trackpad").changed() {
                    changed = true;
                }
            });
        });

        ui.add_space(gap);

        card(ui, pal, st, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Connected touchpads").font(font_semi(st.fs(13.5))).color(pal.label_primary));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if secondary_btn(ui, pal, st, "Copy diagnostics").clicked() {
                        let report = input::format_diagnostics(&snap.devices, snap.raw_ok, snap.hook_ok);
                        input::copy_to_clipboard(&report);
                        self.set_notice("Copied device diagnostics to clipboard.", true);
                    }
                    if secondary_btn(ui, pal, st, "Re-scan").clicked() {
                        let _ = self.engine.cmd_tx.send(EngineCmd::RestartInput);
                    }
                });
            });
            ui.add_space(6.0);
            if snap.devices.is_empty() {
                ui.label(RichText::new("No Precision Touchpad detected yet.").color(pal.label_tertiary));
            } else {
                for d in &snap.devices {
                    let btxt = d
                        .bounds
                        .map(|b| format!("X {}..{} · Y {}..{}", b.x_min, b.x_max, b.y_min, b.y_max))
                        .unwrap_or_else(|| "auto".into());
                    ui.horizontal_wrapped(|ui| {
                        let col = if d.supported { pal.success_text } else { pal.amber_text };
                        ui.label(RichText::new(if d.supported { "●" } else { "○" }).color(col));
                        ui.label(RichText::new(&d.label).font(font_semi(st.fs(12.5))).color(pal.label_primary));
                        ui.label(RichText::new(format!("{} · {btxt}", d.mode)).font(font_reg(st.fs(11.5))).color(pal.label_tertiary));
                    });
                }
            }
        });

        ui.add_space(gap);

        card(ui, pal, st, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new("Custom drawn gestures (Alt + Shift)").font(font_semi(st.fs(13.5))).color(pal.label_primary));
                    ui.label(
                        RichText::new("Train 8-sample strokes with live overlay, thumbnails, and tolerance controls on the dedicated page.")
                            .font(font_reg(st.fs(11.5)))
                            .color(pal.label_tertiary),
                    );
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if primary_btn(ui, pal, st, "Open Custom gestures").clicked() {
                        self.page = Page::Gestures;
                    }
                });
            });
        });

        if changed {
            self.commit(ui.ctx());
        }
    }

    fn page_gestures(&mut self, ui: &mut egui::Ui, pal: Palette, snap: &UiSnapshot) {
        let st = self.ui_cfg();
        let wfs = self.config.workflows.clone();
        let sigs = self.signatures.clone();

        if !self
            .config
            .profiles
            .iter()
            .any(|p| p.id == self.new_gesture_profile_id)
        {
            self.new_gesture_profile_id = "global".into();
        }

        let mut changed = false;
        let mut test_act: Option<Action> = None;

        enum GestureOp {
            DeleteProfile { pidx: usize, gidx: usize },
            DeleteLegacy { gidx: usize },
            MoveToGlobal { pidx: usize, gidx: usize },
        }
        let mut pending_op: Option<GestureOp> = None;

        ui.columns(2, |cols| {
            // --- Left card: Record new gesture (faithful v1.1.0 layout + scope + live diag) ---
            card(&mut cols[0], pal, st, |ui| {
                ui.label(RichText::new("Record new gesture").font(font_semi(st.fs(14.0))).color(pal.label_primary));
                ui.label(
                    RichText::new("Hold Alt + Shift, draw on your trackpad, and lift 8 times.")
                        .font(font_reg(st.fs(12.0)))
                        .color(pal.label_secondary),
                );
                ui.add_space(10.0);

                ui.label(RichText::new("Name").font(font_reg(st.fs(11.5))).color(pal.label_secondary));
                ui.add(egui::TextEdit::singleline(&mut self.new_gesture_name).desired_width(f32::INFINITY));
                ui.add_space(6.0);

                ui.label(RichText::new("Scope").font(font_reg(st.fs(11.5))).color(pal.label_secondary));
                let scope_label = self
                    .config
                    .profiles
                    .iter()
                    .find(|p| p.id == self.new_gesture_profile_id)
                    .map(|p| {
                        if p.is_global() {
                            "Global (all apps)".to_string()
                        } else {
                            p.name.clone()
                        }
                    })
                    .unwrap_or_else(|| "Global (all apps)".into());
                egui::ComboBox::from_id_salt("gesture-train-scope")
                    .selected_text(scope_label)
                    .width(ui.available_width().min(280.0))
                    .show_ui(ui, |ui| {
                        for p in &self.config.profiles {
                            let lbl = if p.is_global() {
                                "Global (all apps)".to_string()
                            } else {
                                p.name.clone()
                            };
                            if ui.selectable_label(self.new_gesture_profile_id == p.id, lbl).clicked() {
                                self.new_gesture_profile_id = p.id.clone();
                            }
                        }
                    });
                ui.add_space(6.0);

                ui.label(RichText::new("Action").font(font_reg(st.fs(11.5))).color(pal.label_secondary));
                action_editor(ui, pal, st, "gestures-new-act", &mut self.new_gesture_action, &wfs, &sigs);
                ui.add_space(10.0);

                let w = ui.available_width().max(180.0);
                let (pad_r, _) = ui.allocate_exact_size(Vec2::new(w, 176.0), Sense::hover());
                let paint = ui.painter_at(pad_r);
                paint.rect_filled(pad_r, CornerRadius::same(14), pal.input_bg);
                paint.rect_stroke(
                    pad_r,
                    CornerRadius::same(14),
                    Stroke::new(
                        if snap.training { 1.4_f32 } else { 1.0_f32 },
                        if snap.training { pal.accent_fill } else { pal.border_subtle },
                    ),
                    StrokeKind::Inside,
                );

                // Subtle 3x3 reference dots
                let dot_c = Color32::from_rgba_unmultiplied(
                    pal.label_tertiary.r(),
                    pal.label_tertiary.g(),
                    pal.label_tertiary.b(),
                    65,
                );
                for ri in 0..3 {
                    for ci in 0..3 {
                        let dx = pad_r.left() + pad_r.width() * (0.2 + ci as f32 * 0.3);
                        let dy = pad_r.top() + pad_r.height() * (0.2 + ri as f32 * 0.3);
                        paint.circle_filled(Pos2::new(dx, dy), 2.0, dot_c);
                    }
                }

                let draw_norm = |stroke: &[Point], col: Color32, width: f32| {
                    if let Some(pts) = normalize_stroke(stroke) {
                        let mapped: Vec<Pos2> = pts
                            .iter()
                            .map(|pt| {
                                Pos2::new(
                                    pad_r.center().x + pt.x * pad_r.height() * 0.36,
                                    pad_r.center().y + pt.y * pad_r.height() * 0.36,
                                )
                            })
                            .collect();
                        paint.add(Shape::line(mapped, Stroke::new(width, col)));
                    }
                };
                for (i, s) in snap.samples.iter().enumerate() {
                    let a = (70 + i * 22).min(210) as u8;
                    draw_norm(
                        s,
                        Color32::from_rgba_unmultiplied(
                            pal.accent_fill.r(),
                            pal.accent_fill.g(),
                            pal.accent_fill.b(),
                            a,
                        ),
                        1.6_f32,
                    );
                }
                if !snap.drawing.is_empty() {
                    draw_norm(&snap.drawing, pal.accent_fill, 2.6_f32);
                } else if snap.samples.is_empty() {
                    paint.text(
                        pad_r.center(),
                        Align2::CENTER_CENTER,
                        if snap.training {
                            "Hold Alt + Shift and draw…"
                        } else {
                            "Stroke preview"
                        },
                        font_reg(st.fs(12.0)),
                        pal.label_tertiary,
                    );
                }

                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    for i in 0..8 {
                        let done = i < snap.samples.len();
                        let (pr, _) = ui.allocate_exact_size(Vec2::new(18.0, 6.0), Sense::hover());
                        ui.painter().rect_filled(
                            pr,
                            CornerRadius::same(3),
                            if done { pal.accent_fill } else { pal.switch_off },
                        );
                    }
                    ui.label(
                        RichText::new(format!("{}/8", snap.samples.len()))
                            .font(font_semi(st.fs(11.5)))
                            .color(pal.label_secondary),
                    );
                });

                ui.add_space(10.0);
                if snap.training {
                    if secondary_btn(ui, pal, st, "Cancel training").clicked() {
                        let _ = self.engine.cmd_tx.send(EngineCmd::CancelTraining);
                    }
                } else if primary_btn(ui, pal, st, "Record 8 samples").clicked() {
                    let name = if self.new_gesture_name.trim().is_empty() {
                        "Custom".into()
                    } else {
                        self.new_gesture_name.trim().to_string()
                    };
                    let _ = self.engine.cmd_tx.send(EngineCmd::StartTraining {
                        profile_id: self.new_gesture_profile_id.clone(),
                        name,
                        action: self.new_gesture_action.clone(),
                    });
                }

                if let Some((gname, score, tol, matched)) = &snap.last_gesture_diag {
                    ui.add_space(10.0);
                    let (txt, fg, bg) = if *matched {
                        (
                            format!("Matched \"{gname}\" · {score:.2} ≤ {tol:.2}"),
                            pal.success_text,
                            Color32::from_rgba_unmultiplied(pal.success_text.r(), pal.success_text.g(), pal.success_text.b(), if pal.dark { 28 } else { 20 }),
                        )
                    } else if score.is_finite() {
                        (
                            format!("Closest \"{gname}\" · {score:.2} > {tol:.2} (raise tolerance)"),
                            pal.amber_text,
                            Color32::from_rgba_unmultiplied(pal.amber_text.r(), pal.amber_text.g(), pal.amber_text.b(), if pal.dark { 28 } else { 20 }),
                        )
                    } else {
                        (
                            "Last stroke was too short to score.".into(),
                            pal.label_secondary,
                            pal.card_alt_bg,
                        )
                    };
                    egui::Frame::new()
                        .fill(bg)
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::symmetric(10, 6))
                        .show(ui, |ui| {
                            ui.label(RichText::new(txt).font(font_semi(st.fs(11.5))).color(fg));
                        });
                }
            });

            // --- Right card: Saved gestures across ALL profiles + Move to Global ---
            card(&mut cols[1], pal, st, |ui| {
                let total_count: usize = self
                    .config
                    .profiles
                    .iter()
                    .map(|p| p.gestures.len())
                    .sum::<usize>()
                    + self.config.gestures.len();

                ui.horizontal(|ui| {
                    ui.label(RichText::new("Saved gestures").font(font_semi(st.fs(14.0))).color(pal.label_primary));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        egui::Frame::new()
                            .fill(pal.card_alt_bg)
                            .corner_radius(CornerRadius::same(10))
                            .inner_margin(Margin::symmetric(8, 2))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(format!("{total_count}"))
                                        .font(font_semi(st.fs(11.5)))
                                        .color(pal.label_secondary),
                                );
                            });
                    });
                });
                ui.add_space(8.0);

                if total_count == 0 {
                    ui.label(
                        RichText::new("No custom gestures yet. Record your first 8-sample stroke on the left.")
                            .font(font_reg(st.fs(12.0)))
                            .color(pal.label_tertiary),
                    );
                }

                // Profile-owned gestures (Global first, then app profiles)
                let mut order: Vec<usize> = (0..self.config.profiles.len()).collect();
                order.sort_by_key(|i| !self.config.profiles[*i].is_global());

                for pidx in order {
                    let scope_is_global = self.config.profiles[pidx].is_global();
                    let scope_name = if scope_is_global {
                        "Global".to_string()
                    } else {
                        self.config.profiles[pidx].name.clone()
                    };
                    let gcount = self.config.profiles[pidx].gestures.len();
                    for gidx in 0..gcount {
                        ui.push_id(("saved_g_prof", pidx, gidx), |ui| {
                            let g = &mut self.config.profiles[pidx].gestures[gidx];
                            egui::Frame::new()
                                .fill(pal.card_alt_bg)
                                .stroke(Stroke::new(1.0_f32, pal.border_subtle))
                                .corner_radius(CornerRadius::same(10))
                                .inner_margin(Margin::same(10))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        let (tr, _) = ui.allocate_exact_size(Vec2::splat(44.0), Sense::hover());
                                        let tp = ui.painter_at(tr);
                                        tp.rect_filled(tr, CornerRadius::same(9), pal.card_bg);
                                        if g.points.len() >= 2 {
                                            let pts: Vec<Pos2> = g
                                                .points
                                                .iter()
                                                .map(|pt| Pos2::new(tr.center().x + pt.x * 16.0, tr.center().y + pt.y * 16.0))
                                                .collect();
                                            tp.add(Shape::line(pts, Stroke::new(1.8_f32, pal.accent_text)));
                                        }
                                        ui.vertical(|ui| {
                                            if ui.add(egui::TextEdit::singleline(&mut g.name).desired_width(126.0)).changed() {
                                                changed = true;
                                            }
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    RichText::new(g.action.label())
                                                        .font(font_reg(st.fs(11.2)))
                                                        .color(pal.label_tertiary),
                                                );
                                                let pill_bg = if scope_is_global {
                                                    pal.accent_soft
                                                } else {
                                                    Color32::from_rgba_unmultiplied(pal.amber_text.r(), pal.amber_text.g(), pal.amber_text.b(), if pal.dark { 36 } else { 24 })
                                                };
                                                let pill_fg = if scope_is_global {
                                                    pal.accent_text
                                                } else {
                                                    pal.amber_text
                                                };
                                                egui::Frame::new()
                                                    .fill(pill_bg)
                                                    .corner_radius(CornerRadius::same(8))
                                                    .inner_margin(Margin::symmetric(6, 1))
                                                    .show(ui, |ui| {
                                                        ui.label(RichText::new(&scope_name).font(font_semi(st.fs(10.2))).color(pill_fg));
                                                    });
                                            });
                                        });
                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            if ui
                                                .add(
                                                    egui::Button::new(
                                                        RichText::new("Delete")
                                                            .font(font_semi(st.fs(11.5)))
                                                            .color(pal.danger_text),
                                                    )
                                                    .fill(Color32::TRANSPARENT)
                                                    .min_size(Vec2::new(48.0, 28.0)),
                                                )
                                                .clicked()
                                            {
                                                pending_op = Some(GestureOp::DeleteProfile { pidx, gidx });
                                            }
                                            if secondary_btn(ui, pal, st, "Test").clicked() {
                                                test_act = Some(g.action.clone());
                                            }
                                        });
                                    });
                                    if !scope_is_global {
                                        ui.add_space(6.0);
                                        ui.horizontal_wrapped(|ui| {
                                            ui.label(
                                                RichText::new(format!("Only active in {scope_name}"))
                                                    .font(font_reg(st.fs(11.2)))
                                                    .color(pal.amber_text),
                                            );
                                            if secondary_btn(ui, pal, st, "Move to Global").clicked() {
                                                pending_op = Some(GestureOp::MoveToGlobal { pidx, gidx });
                                            }
                                        });
                                    }
                                    ui.add_space(6.0);
                                    let tol_txt = format!("Match tolerance {:.2}", g.tolerance);
                                    if slider_f32(ui, pal, st, &mut g.tolerance, 0.08..=0.55, &tol_txt) {
                                        changed = true;
                                    }
                                    egui::CollapsingHeader::new(
                                        RichText::new("Edit action")
                                            .font(font_reg(st.fs(11.5)))
                                            .color(pal.label_secondary),
                                    )
                                    .show(ui, |ui| {
                                        if action_editor(ui, pal, st, &format!("eg-{pidx}-{gidx}"), &mut g.action, &wfs, &sigs) {
                                            changed = true;
                                        }
                                    });
                                });
                            ui.add_space(8.0);
                        });
                    }
                }

                // Any legacy top-level gestures
                for gidx in 0..self.config.gestures.len() {
                    ui.push_id(("saved_g_legacy", gidx), |ui| {
                        let g = &mut self.config.gestures[gidx];
                        egui::Frame::new()
                            .fill(pal.card_alt_bg)
                            .stroke(Stroke::new(1.0_f32, pal.border_subtle))
                            .corner_radius(CornerRadius::same(10))
                            .inner_margin(Margin::same(10))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    let (tr, _) = ui.allocate_exact_size(Vec2::splat(44.0), Sense::hover());
                                    let tp = ui.painter_at(tr);
                                    tp.rect_filled(tr, CornerRadius::same(9), pal.card_bg);
                                    if g.points.len() >= 2 {
                                        let pts: Vec<Pos2> = g
                                            .points
                                            .iter()
                                            .map(|pt| Pos2::new(tr.center().x + pt.x * 16.0, tr.center().y + pt.y * 16.0))
                                            .collect();
                                        tp.add(Shape::line(pts, Stroke::new(1.8_f32, pal.accent_text)));
                                    }
                                    ui.vertical(|ui| {
                                        if ui.add(egui::TextEdit::singleline(&mut g.name).desired_width(126.0)).changed() {
                                            changed = true;
                                        }
                                        ui.label(
                                            RichText::new(format!("{} · Global", g.action.label()))
                                                .font(font_reg(st.fs(11.2)))
                                                .color(pal.label_tertiary),
                                        );
                                    });
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new("Delete")
                                                        .font(font_semi(st.fs(11.5)))
                                                        .color(pal.danger_text),
                                                )
                                                .fill(Color32::TRANSPARENT)
                                                .min_size(Vec2::new(48.0, 28.0)),
                                            )
                                            .clicked()
                                        {
                                            pending_op = Some(GestureOp::DeleteLegacy { gidx });
                                        }
                                        if secondary_btn(ui, pal, st, "Test").clicked() {
                                            test_act = Some(g.action.clone());
                                        }
                                    });
                                });
                                ui.add_space(6.0);
                                let tol_txt = format!("Match tolerance {:.2}", g.tolerance);
                                if slider_f32(ui, pal, st, &mut g.tolerance, 0.08..=0.55, &tol_txt) {
                                    changed = true;
                                }
                                egui::CollapsingHeader::new(
                                    RichText::new("Edit action")
                                        .font(font_reg(st.fs(11.5)))
                                        .color(pal.label_secondary),
                                )
                                .show(ui, |ui| {
                                    if action_editor(ui, pal, st, &format!("eg-leg-{gidx}"), &mut g.action, &wfs, &sigs) {
                                        changed = true;
                                    }
                                });
                            });
                        ui.add_space(8.0);
                    });
                }
            });
        });

        if let Some(op) = pending_op {
            match op {
                GestureOp::DeleteProfile { pidx, gidx } => {
                    if pidx < self.config.profiles.len() && gidx < self.config.profiles[pidx].gestures.len() {
                        let name = self.config.profiles[pidx].gestures.remove(gidx).name;
                        self.set_notice(format!("Deleted gesture \"{name}\"."), true);
                        changed = true;
                    }
                }
                GestureOp::DeleteLegacy { gidx } => {
                    if gidx < self.config.gestures.len() {
                        let name = self.config.gestures.remove(gidx).name;
                        self.set_notice(format!("Deleted gesture \"{name}\"."), true);
                        changed = true;
                    }
                }
                GestureOp::MoveToGlobal { pidx, gidx } => {
                    if pidx < self.config.profiles.len() && gidx < self.config.profiles[pidx].gestures.len() {
                        let tpl = self.config.profiles[pidx].gestures.remove(gidx);
                        let name = tpl.name.clone();
                        if let Some(gp) = self.config.profiles.iter_mut().find(|p| p.is_global()) {
                            gp.gestures.push(tpl);
                        } else {
                            self.config.gestures.push(tpl);
                        }
                        self.set_notice(format!("Moved \"{name}\" to Global — now works in every app!"), true);
                        changed = true;
                    }
                }
            }
        }
        if let Some(act) = test_act {
            let _ = self.engine.cmd_tx.send(EngineCmd::Execute(act));
        }
        if changed {
            self.commit(ui.ctx());
        }
    }

    fn page_settings(&mut self, ui: &mut egui::Ui, pal: Palette) {
        let st = self.ui_cfg();
        let gap = self.config.ui_density.gap();
        let mut changed = false;

        card(ui, pal, st, |ui| {
            ui.label(RichText::new("Appearance & theme").font(font_semi(st.fs(14.0))).color(pal.label_primary));
            ui.label(
                RichText::new(format!(
                    "Following Windows {} mode automatically.",
                    if self.prefs.dark { "Dark" } else { "Light" }
                ))
                .font(font_reg(st.fs(11.5)))
                .color(pal.label_tertiary),
            );
            ui.add_space(10.0);

            ui.label(RichText::new("Accent color").font(font_semi(st.fs(12.0))).color(pal.label_secondary));
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
                for theme in AccentTheme::ALL {
                    let [r, g, b] = theme.rgb(self.prefs.dark);
                    let sel = self.config.accent_theme == theme;
                    let fill = Color32::from_rgb(r, g, b);
                    let btn_txt = if rel_lum(fill) > 0.34 { Color32::from_rgb(18, 18, 22) } else { Color32::WHITE };
                    let btn = egui::Button::new(
                        RichText::new(theme.label())
                            .font(font_semi(st.fs(11.8)))
                            .color(if sel { btn_txt } else { pal.label_primary }),
                    )
                    .fill(if sel { fill } else { pal.card_alt_bg })
                    .stroke(Stroke::new(if sel { 2.0_f32 } else { 1.0_f32 }, fill))
                    .corner_radius(CornerRadius::same(16))
                    .min_size(Vec2::new(0.0, 28.0));
                    if ui.add(btn).clicked() {
                        self.config.accent_theme = theme;
                        changed = true;
                    }
                }
            });

            ui.add_space(12.0);
            ui.label(RichText::new("Liquid Glass material").font(font_semi(st.fs(12.0))).color(pal.label_secondary));
            ui.add_space(4.0);
            ui.columns(4, |cols| {
                for (i, gs) in GlassStyle::ALL.iter().enumerate() {
                    let sel = self.config.glass_style == *gs;
                    let resp = egui::Frame::new()
                        .fill(if sel { pal.accent_soft } else { pal.card_alt_bg })
                        .stroke(Stroke::new(
                            if sel { 1.5_f32 } else { 1.0_f32 },
                            if sel { pal.accent_fill } else { pal.border_subtle },
                        ))
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(Margin::same(10))
                        .show(&mut cols[i], |ui| {
                            ui.label(RichText::new(gs.label()).font(font_semi(st.fs(12.0))).color(pal.label_primary));
                            ui.label(RichText::new(gs.description()).font(font_reg(st.fs(10.5))).color(pal.label_tertiary));
                        })
                        .response
                        .interact(Sense::click());
                    if resp.clicked() {
                        self.config.glass_style = *gs;
                        changed = true;
                    }
                }
            });

            ui.add_space(12.0);
            ui.columns(2, |cols| {
                cols[0].label(RichText::new("Overlay opacity").font(font_semi(st.fs(12.0))).color(pal.label_secondary));
                let ot = format!("{:.0}%", self.config.overlay_opacity * 100.0);
                if slider_f32(&mut cols[0], pal, st, &mut self.config.overlay_opacity, 0.50..=1.0, &ot) {
                    changed = true;
                }
                cols[1].label(RichText::new("Font scale").font(font_semi(st.fs(12.0))).color(pal.label_secondary));
                let ft = format!("{:.0}%", self.config.font_scale * 100.0);
                if slider_f32(&mut cols[1], pal, st, &mut self.config.font_scale, 0.90..=1.25, &ft) {
                    changed = true;
                }
            });

            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Density:").font(font_semi(st.fs(12.0))).color(pal.label_secondary));
                for d in UiDensity::ALL {
                    if ui.selectable_label(self.config.ui_density == d, d.label()).clicked() {
                        self.config.ui_density = d;
                        changed = true;
                    }
                }
            });
        });

        ui.add_space(gap);

        card(ui, pal, st, |ui| {
            ui.label(RichText::new("Roulette & behavior").font(font_semi(st.fs(14.0))).color(pal.label_primary));
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                if ui.checkbox(&mut self.config.roulette_enabled, "Enable Roulette wheel").changed() {
                    changed = true;
                }
                if ui.checkbox(&mut self.config.roulette_show_labels, "Show labels in wheel").changed() {
                    changed = true;
                }
                if ui.checkbox(&mut self.config.freeze_cursor_on_alt, "Lock cursor during Alt gesture").changed() {
                    changed = true;
                }
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Trigger:").font(font_reg(st.fs(12.0))).color(pal.label_secondary));
                egui::ComboBox::from_id_salt("roulette-trigger")
                    .selected_text(self.config.roulette_trigger.label())
                    .width(230.0)
                    .show_ui(ui, |ui| {
                        for tr in RouletteTrigger::ALL {
                            if ui.selectable_label(self.config.roulette_trigger == tr, tr.label()).clicked() {
                                self.config.roulette_trigger = tr;
                                changed = true;
                            }
                        }
                    });
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Wheel radius:").font(font_reg(st.fs(12.0))).color(pal.label_secondary));
                let rt = format!("{:.0} px", self.config.roulette_radius);
                if slider_f32(ui, pal, st, &mut self.config.roulette_radius, 100.0..=185.0, &rt) {
                    changed = true;
                }
            });
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if ui.checkbox(&mut self.config.overlay_enabled, "Show glass overlays").changed() {
                    changed = true;
                }
                if ui.checkbox(&mut self.config.toast_enabled, "Show action toasts").changed() {
                    changed = true;
                }
                if ui.checkbox(&mut self.config.profile_toast_enabled, "Profile switch badge").changed() {
                    changed = true;
                }
            });
        });

        ui.add_space(gap);

        card(ui, pal, st, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new("Global Top Dock (Alt + 1 finger · All apps)").font(font_semi(st.fs(14.0))).color(pal.label_primary));
                    ui.label(
                        RichText::new("Always identical regardless of active app. App-specific shortcuts live on the 2-finger Roulette.")
                            .font(font_reg(st.fs(11.5)))
                            .color(pal.label_tertiary),
                    );
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if secondary_btn(ui, pal, st, "Reset defaults").clicked() {
                        self.config.shortcuts = AppProfile::default_top_dock();
                        changed = true;
                    }
                });
            });
            ui.add_space(8.0);
            let wfs = self.config.workflows.clone();
            let sigs = self.signatures.clone();
            egui::CollapsingHeader::new(
                RichText::new("Customize the 4 global slots")
                    .font(font_semi(st.fs(12.0)))
                    .color(pal.label_secondary),
            )
            .show(ui, |ui| {
                for slot in 0..4 {
                    ui.push_id(("global-top-slot", slot), |ui| {
                        let ic = IconId::for_action(&self.config.shortcuts[slot], false);
                        ui.horizontal(|ui| {
                            let (ir, _) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
                            draw_egui_icon(ui.painter(), ic, ir.center(), 16.0, pal.accent_text);
                            ui.label(RichText::new(format!("Slot {}", slot + 1)).font(font_semi(st.fs(12.0))).color(pal.accent_text));
                        });
                        if action_editor(ui, pal, st, &format!("gdock-{slot}"), &mut self.config.shortcuts[slot], &wfs, &sigs) {
                            changed = true;
                        }
                        if slot < 3 {
                            ui.add_space(4.0);
                            ui.separator();
                            ui.add_space(4.0);
                        }
                    });
                }
            });
        });

        ui.add_space(gap);

        card(ui, pal, st, |ui| {
            ui.label(RichText::new("Preview overlays").font(font_semi(st.fs(13.5))).color(pal.label_primary));
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                for (lbl, kind) in [
                    ("Roulette", OverlayKind::Roulette),
                    ("Top dock", OverlayKind::TopDock),
                    ("Brightness", OverlayKind::Brightness),
                    ("Volume", OverlayKind::Volume),
                    ("Seek", OverlayKind::Seek),
                    ("Write pad", OverlayKind::Handwriting),
                    ("Profile badge", OverlayKind::ProfileBadge),
                    ("Toast", OverlayKind::Toast),
                ] {
                    if secondary_btn(ui, pal, st, lbl).clicked() {
                        let _ = self.engine.cmd_tx.send(EngineCmd::PreviewOverlay(kind));
                    }
                }
            });
        });

        ui.add_space(gap);

        card(ui, pal, st, |ui| {
            ui.label(RichText::new("Windows integration").font(font_semi(st.fs(13.5))).color(pal.label_primary));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new("Start FluxPad with Windows (in tray)").font(font_semi(st.fs(12.5))).color(pal.label_primary));
                    ui.label(
                        RichText::new("Closing this window hides FluxPad to the system tray with zero taskbar icon.")
                            .font(font_reg(st.fs(11.5)))
                            .color(pal.label_tertiary),
                    );
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let mut st_on = self.startup_on;
                    if toggle_switch(ui, pal, &mut st_on) {
                        match startup::set(st_on) {
                            Ok(()) => {
                                self.startup_on = st_on;
                                self.set_notice(if st_on { "Startup enabled." } else { "Startup disabled." }, true);
                            }
                            Err(e) => self.set_notice(e, false),
                        }
                    }
                });
            });
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if secondary_btn(ui, pal, st, "Hide to tray").clicked() {
                    self.hide_to_tray();
                }
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new("Exit FluxPad")
                                .font(font_semi(st.fs(12.2)))
                                .color(Color32::WHITE),
                        )
                        .fill(pal.danger_fill)
                        .corner_radius(CornerRadius::same(8))
                        .min_size(Vec2::new(0.0, 28.0)),
                    )
                    .clicked()
                {
                    let _ = save_config(&self.config);
                    input::remove_tray();
                    std::process::exit(0);
                }
            });
        });

        if changed {
            self.commit(ui.ctx());
        }
    }

    fn draw_draggable_zones(
        &mut self,
        ui: &mut egui::Ui,
        pal: Palette,
        z: &mut Zones,
        snap: &UiSnapshot,
    ) -> bool {
        let mut changed = false;
        let w = ui.available_width().min(540.0);
        let h = w * 0.56;
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click_and_drag());
        let p = ui.painter_at(rect);

        p.rect_filled(rect, CornerRadius::same(14), pal.input_bg);
        p.rect_stroke(rect, CornerRadius::same(14), Stroke::new(1.0_f32, pal.border_subtle), StrokeKind::Inside);

        let lx = rect.left() + z.left * rect.width();
        let rx = rect.right() - z.right * rect.width();
        let ty = rect.top() + z.top * rect.height();
        let by = rect.bottom() - z.bottom * rect.height();

        let fill_a = if pal.dark { 34 } else { 22 };
        let zcol = Color32::from_rgba_unmultiplied(pal.accent_fill.r(), pal.accent_fill.g(), pal.accent_fill.b(), fill_a);
        p.rect_filled(
            Rect::from_min_max(rect.min, Pos2::new(lx, rect.max.y)),
            CornerRadius { nw: 14, sw: 14, ne: 0, se: 0 },
            zcol,
        );
        p.rect_filled(
            Rect::from_min_max(Pos2::new(rx, rect.top()), rect.max),
            CornerRadius { nw: 0, sw: 0, ne: 14, se: 14 },
            zcol,
        );
        p.rect_filled(
            Rect::from_min_max(Pos2::new(lx, rect.top()), Pos2::new(rx, ty)),
            CornerRadius::ZERO,
            Color32::from_rgba_unmultiplied(pal.accent_fill.r(), pal.accent_fill.g(), pal.accent_fill.b(), fill_a / 2),
        );
        p.rect_filled(
            Rect::from_min_max(Pos2::new(lx, by), Pos2::new(rx, rect.bottom())),
            CornerRadius::ZERO,
            Color32::from_rgba_unmultiplied(pal.accent_fill.r(), pal.accent_fill.g(), pal.accent_fill.b(), fill_a / 2),
        );

        let line = Stroke::new(1.2_f32, pal.accent_fill);
        p.line_segment([Pos2::new(lx, rect.top()), Pos2::new(lx, rect.bottom())], line);
        p.line_segment([Pos2::new(rx, rect.top()), Pos2::new(rx, rect.bottom())], line);
        p.line_segment([Pos2::new(lx, ty), Pos2::new(rx, ty)], line);
        p.line_segment([Pos2::new(lx, by), Pos2::new(rx, by)], line);

        p.text(Pos2::new((rect.left() + lx) * 0.5, rect.center().y), Align2::CENTER_CENTER, "L", font_semi(11.5), pal.label_secondary);
        p.text(Pos2::new((rx + rect.right()) * 0.5, rect.center().y), Align2::CENTER_CENTER, "R", font_semi(11.5), pal.label_secondary);
        p.text(Pos2::new(rect.center().x, (rect.top() + ty) * 0.5), Align2::CENTER_CENTER, "Top dock", font_semi(11.0), pal.label_secondary);
        p.text(Pos2::new(rect.center().x, (by + rect.bottom()) * 0.5), Align2::CENTER_CENTER, "Bottom edge", font_semi(11.0), pal.label_secondary);
        p.text(rect.center(), Align2::CENTER_CENTER, "Roulette (2 fingers)", font_reg(11.5), pal.label_tertiary);

        if resp.drag_started() {
            if let Some(pos) = resp.interact_pointer_pos() {
                let d_l = (pos.x - lx).abs();
                let d_r = (pos.x - rx).abs();
                let d_t = (pos.y - ty).abs();
                let d_b = (pos.y - by).abs();
                let best = d_l.min(d_r).min(d_t).min(d_b);
                self.drag_edge = if best > 24.0 {
                    None
                } else if best == d_l {
                    Some(0)
                } else if best == d_r {
                    Some(1)
                } else if best == d_t {
                    Some(2)
                } else {
                    Some(3)
                };
            }
        } else if resp.dragged() {
            if let (Some(edge), Some(pos)) = (self.drag_edge, resp.interact_pointer_pos()) {
                match edge {
                    0 => z.left = ((pos.x - rect.left()) / rect.width()).clamp(0.05, 0.40),
                    1 => z.right = ((rect.right() - pos.x) / rect.width()).clamp(0.05, 0.40),
                    2 => z.top = ((pos.y - rect.top()) / rect.height()).clamp(0.08, 0.45),
                    _ => z.bottom = ((rect.bottom() - pos.y) / rect.height()).clamp(0.08, 0.40),
                }
                z.sanitize();
                changed = true;
            }
        } else if resp.drag_stopped() {
            self.drag_edge = None;
        }

        if let Some(pt) = snap.live_point {
            let dp = Pos2::new(rect.left() + pt.x * rect.width(), rect.top() + pt.y * rect.height());
            p.circle_filled(dp, 5.5, pal.accent_fill);
        }
        changed
    }
}

impl eframe::App for FluxPadApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if input::take_exit() {
            let _ = save_config(&self.config);
            input::remove_tray();
            std::process::exit(0);
        }
        if input::take_show() {
            self.show_from_tray(ctx);
        }

        if ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.hide_to_tray();
            return;
        }

        if !self.hidden_to_tray && ctx.input(|i| i.viewport().minimized == Some(true)) {
            self.hide_to_tray();
            return;
        }

        if self.last_prefs_check.elapsed() > Duration::from_millis(1200) {
            let next = win_theme::read_system_prefs();
            if next != self.prefs {
                self.prefs = next;
                win_theme::apply_dwm_main_window(self.root_hwnd, next.dark);
                let pal = Palette::build(next.dark, self.config.accent_theme);
                apply_visuals(ctx, pal, self.config.font_scale, self.config.ui_density);
                let _ = self.engine.cmd_tx.send(EngineCmd::UpdateConfig(self.config.clone()));
            }
            self.last_prefs_check = Instant::now();
        }

        if self.hidden_to_tray {
            if input::is_root_visible() {
                input::hide_root_window();
            }
            return;
        }

        // Poll async Write words tester result (never blocks UI thread!)
        let ink_done = self.ink_pending.lock().unwrap().take();
        if let Some(res) = ink_done {
            self.ink_busy = false;
            match res {
                Ok(cands) => {
                    self.ink_candidates = cands.clone();
                    let top = cands.first().cloned().unwrap_or_default();
                    self.ink_result = top.clone();
                    self.ink_error = None;
                    if !top.is_empty() {
                        input::copy_to_clipboard(&top);
                        self.set_notice(format!("Recognized & copied \"{top}\""), true);
                    }
                }
                Err(e) => {
                    self.ink_candidates.clear();
                    self.ink_error = Some(e.clone());
                    self.set_notice(e, false);
                }
            }
        }

        let snap = self.engine.snapshot.lock().unwrap().clone();
        if let Some((pid, tpl)) = snap.trained_gesture.clone() {
            let mut added = false;
            if let Some(p) = self.config.profiles.iter_mut().find(|p| p.id == pid) {
                if !p.gestures.iter().any(|x| x.name == tpl.name && x.points == tpl.points) {
                    p.gestures.push(tpl.clone());
                    added = true;
                }
            } else if !self.config.gestures.iter().any(|x| x.name == tpl.name && x.points == tpl.points) {
                self.config.gestures.push(tpl.clone());
                added = true;
            }
            self.engine.snapshot.lock().unwrap().trained_gesture = None;
            if added {
                let _ = save_config(&self.config);
                self.set_notice(format!("Saved custom gesture \"{}\".", tpl.name), true);
            }
        }

        if let Some((_, _, exp)) = &self.notice {
            if Instant::now() >= *exp {
                self.notice = None;
            }
        }

        let st = self.ui_cfg();
        let pal = Palette::build(self.prefs.dark, self.config.accent_theme);

        egui::SidePanel::left("fluxpad-sidebar")
            .resizable(false)
            .exact_width(210.0)
            .frame(
                egui::Frame::new()
                    .fill(pal.sidebar_bg)
                    .inner_margin(Margin::symmetric(12, 16)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let (ir, _) = ui.allocate_exact_size(Vec2::splat(28.0), Sense::hover());
                    draw_brand_mark(ui.painter(), ir, pal);
                    ui.vertical(|ui| {
                        ui.label(RichText::new("FluxPad").font(font_semi(st.fs(15.0))).color(pal.label_primary));
                        ui.label(RichText::new("v2.2").font(font_reg(st.fs(10.5))).color(pal.label_tertiary));
                    });
                });

                ui.add_space(16.0);

                for pg in Page::ALL {
                    let active = self.page == pg;
                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 32.0), Sense::click());
                    let bg = if active {
                        pal.nav_active_bg
                    } else if resp.hovered() {
                        pal.nav_hover_bg
                    } else {
                        Color32::TRANSPARENT
                    };
                    if bg != Color32::TRANSPARENT {
                        ui.painter().rect_filled(rect, CornerRadius::same(8), bg);
                    }
                    if active {
                        let bar = Rect::from_min_max(
                            Pos2::new(rect.left() + 4.0, rect.top() + 8.0),
                            Pos2::new(rect.left() + 7.0, rect.bottom() - 8.0),
                        );
                        ui.painter().rect_filled(bar, CornerRadius::same(2), pal.accent_fill);
                    }
                    draw_egui_icon(
                        ui.painter(),
                        pg.icon(),
                        Pos2::new(rect.left() + 21.0, rect.center().y),
                        15.0,
                        if active { pal.accent_text } else { pal.label_secondary },
                    );
                    ui.painter().text(
                        Pos2::new(rect.left() + 36.0, rect.center().y),
                        Align2::LEFT_CENTER,
                        pg.label(),
                        if active { font_semi(st.fs(12.8)) } else { font_reg(st.fs(12.8)) },
                        if active { pal.label_primary } else { pal.label_secondary },
                    );
                    if resp.clicked() {
                        if self.page != pg && pg == Page::WriteWords {
                            handwriting::warm_async();
                        }
                        self.page = pg;
                    }
                    ui.add_space(2.0);
                }
            });

        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(pal.window_bg)
                    .inner_margin(Margin::symmetric(24, 18)),
            )
            .show(ctx, |ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new(self.page.label()).font(font_semi(st.fs(22.0))).color(pal.label_primary));
                    ui.label(RichText::new(self.page.subtitle()).font(font_reg(st.fs(12.2))).color(pal.label_secondary));
                });
                ui.add_space(14.0);

                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    if let Some((msg, ok, _)) = self.notice.clone() {
                        egui::Frame::new()
                            .fill(if ok { pal.accent_soft } else { Color32::from_rgba_unmultiplied(220, 60, 50, 34) })
                            .corner_radius(CornerRadius::same(10))
                            .inner_margin(Margin::symmetric(12, 8))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(msg)
                                        .font(font_semi(st.fs(12.2)))
                                        .color(if ok { pal.label_primary } else { pal.danger_text }),
                                );
                            });
                        ui.add_space(10.0);
                    }

                    match self.page {
                        Page::Home => self.page_home(ui, pal, &snap),
                        Page::Roulette => self.page_roulette(ui, pal),
                        Page::Resolve => self.page_resolve(ui, pal, &snap),
                        Page::Profiles => self.page_profiles(ui, pal, &snap),
                        Page::Automations => self.page_automations(ui, pal),
                        Page::Signatures => self.page_signatures(ui, pal),
                        Page::WriteWords => self.page_write_words(ui, pal, &snap),
                        Page::Trackpad => self.page_trackpad(ui, pal, &snap),
                        Page::Gestures => self.page_gestures(ui, pal, &snap),
                        Page::Settings => self.page_settings(ui, pal),
                    }
                    ui.add_space(20.0);
                });
            });
    }
}

impl Drop for FluxPadApp {
    fn drop(&mut self) {
        if self.dirty {
            let _ = save_config(&self.config);
        }
        crate::overlay::hide();
        input::remove_tray();
    }
}

// ---------- Free UI Helpers ----------
#[derive(Clone, Copy)]
struct UiCfg {
    pad: i8,
    fscale: f32,
    root_hwnd: isize,
}

impl UiCfg {
    fn fs(self, base: f32) -> f32 {
        (base * self.fscale).max(10.0)
    }
}

fn card(ui: &mut egui::Ui, pal: Palette, st: UiCfg, body: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .fill(pal.card_bg)
        .stroke(Stroke::new(1.0_f32, pal.border_subtle))
        .corner_radius(CornerRadius::same(12))
        .shadow(pal.card_shadow)
        .inner_margin(Margin::symmetric(st.pad + 2, st.pad))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            body(ui);
        });
}

fn primary_btn(ui: &mut egui::Ui, pal: Palette, st: UiCfg, label: &str) -> egui::Response {
    let btn = egui::Button::new(
        RichText::new(label)
            .font(font_semi(st.fs(12.5)))
            .color(pal.on_accent),
    )
    .fill(pal.accent_fill)
    .stroke(Stroke::NONE)
    .corner_radius(CornerRadius::same(8))
    .min_size(Vec2::new(0.0, 29.0));
    ui.add(btn)
}

fn secondary_btn(ui: &mut egui::Ui, pal: Palette, st: UiCfg, label: &str) -> egui::Response {
    let btn = egui::Button::new(
        RichText::new(label)
            .font(font_semi(st.fs(12.2)))
            .color(pal.label_primary),
    )
    .fill(pal.card_alt_bg)
    .stroke(Stroke::new(1.0_f32, pal.border_subtle))
    .corner_radius(CornerRadius::same(8))
    .min_size(Vec2::new(0.0, 28.0));
    ui.add(btn)
}

fn toggle_switch(ui: &mut egui::Ui, pal: Palette, val: &mut bool) -> bool {
    let desired = Vec2::new(40.0, 22.0);
    let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());
    let mut changed = false;
    if resp.clicked() {
        *val = !*val;
        changed = true;
    }
    let t = ui.ctx().animate_bool(resp.id, *val);
    let bg = lerp_col(pal.switch_off, pal.accent_fill, t);
    ui.painter().rect_filled(rect, CornerRadius::same(11), bg);
    let kx = egui::lerp((rect.left() + 11.0)..=(rect.right() - 11.0), t);
    ui.painter().circle_filled(Pos2::new(kx, rect.center().y), 8.5, Color32::WHITE);
    changed
}

fn slider_f32(
    ui: &mut egui::Ui,
    pal: Palette,
    st: UiCfg,
    val: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    fmt: &str,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        let (rect, resp) = ui.allocate_exact_size(
            Vec2::new(ui.available_width().min(210.0), 22.0),
            Sense::click_and_drag(),
        );
        let min = *range.start();
        let max = *range.end();
        let span = (max - min).max(1e-5);
        if resp.dragged() || resp.clicked() {
            if let Some(p) = resp.interact_pointer_pos() {
                let frac = ((p.x - rect.left() - 8.0) / (rect.width() - 16.0)).clamp(0.0, 1.0);
                *val = min + frac * span;
                changed = true;
            }
        }
        let frac = ((*val - min) / span).clamp(0.0, 1.0);
        let track = Rect::from_center_size(rect.center(), Vec2::new(rect.width() - 16.0, 4.0));
        ui.painter().rect_filled(track, CornerRadius::same(2), pal.switch_off);
        let fill = Rect::from_min_max(track.min, Pos2::new(track.left() + track.width() * frac, track.max.y));
        ui.painter().rect_filled(fill, CornerRadius::same(2), pal.accent_fill);
        let knob_x = track.left() + track.width() * frac;
        ui.painter().circle_filled(Pos2::new(knob_x, rect.center().y), 7.5, Color32::WHITE);
        ui.painter().circle_stroke(
            Pos2::new(knob_x, rect.center().y),
            7.5,
            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(0, 0, 0, 42)),
        );
        ui.add_space(6.0);
        ui.label(RichText::new(fmt).font(font_semi(st.fs(12.0))).color(pal.label_secondary));
    });
    changed
}

fn action_editor(
    ui: &mut egui::Ui,
    pal: Palette,
    st: UiCfg,
    id_salt: &str,
    action: &mut Action,
    workflows: &[Workflow],
    sigs: &[SignatureAsset],
) -> bool {
    let mut changed = false;
    let cur_kind = ActionKind::from_action(action);
    ui.horizontal_wrapped(|ui| {
        egui::ComboBox::from_id_salt((id_salt, "kind"))
            .selected_text(cur_kind.label())
            .width(230.0)
            .show_ui(ui, |ui| {
                for k in ActionKind::ALL {
                    if ui.selectable_label(cur_kind == k, k.label()).clicked() && cur_kind != k {
                        *action = k.default_action();
                        changed = true;
                    }
                }
            });
    });

    match action {
        Action::Hotkey { combo, name } => {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Keys:").font(font_reg(st.fs(12.0))).color(pal.label_secondary));
                if ui.add(egui::TextEdit::singleline(combo).desired_width(130.0).hint_text("Ctrl+B")).changed() {
                    changed = true;
                }
                ui.label(RichText::new("Name:").font(font_reg(st.fs(12.0))).color(pal.label_secondary));
                if ui.add(egui::TextEdit::singleline(name).desired_width(120.0).hint_text("Optional")).changed() {
                    changed = true;
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                for (lbl, c) in [
                    ("Blade", "B"),
                    ("Split", "Ctrl+B"),
                    ("Ripple Del", "Shift+Delete"),
                    ("Marker", "M"),
                    ("Serial", "Alt+S"),
                    ("Grab still", "Ctrl+Alt+G"),
                    ("Bypass", "Shift+D"),
                    ("Add tool", "Shift+Space"),
                ] {
                    if ui.small_button(RichText::new(lbl).font(font_reg(st.fs(11.0)))).clicked() {
                        *combo = c.into();
                        *name = lbl.into();
                        changed = true;
                    }
                }
            });
        }
        Action::SwitchResolvePage(pg) => {
            ui.add_space(4.0);
            egui::ComboBox::from_id_salt((id_salt, "res-pg"))
                .selected_text(pg.label())
                .width(180.0)
                .show_ui(ui, |ui| {
                    for p in ResolvePage::ALL {
                        if ui.selectable_label(*pg == p, p.label()).clicked() {
                            *pg = p;
                            changed = true;
                        }
                    }
                });
        }
        Action::Launch { program, .. } => {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if ui.add(egui::TextEdit::singleline(program).desired_width(240.0).hint_text(r"C:\Program Files\...\app.exe")).changed() {
                    changed = true;
                }
                if secondary_btn(ui, pal, st, "Browse…").clicked() {
                    if let Some(p) = actions::open_exe_dialog(st.root_hwnd) {
                        *program = p;
                        changed = true;
                    }
                }
            });
        }
        Action::TypeText { text, name } => {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Label:").font(font_reg(st.fs(12.0))).color(pal.label_secondary));
                if ui.add(egui::TextEdit::singleline(name).desired_width(120.0)).changed() {
                    changed = true;
                }
            });
            if ui.add(egui::TextEdit::singleline(text).desired_width(ui.available_width().min(320.0)).hint_text("Text to type")).changed() {
                changed = true;
            }
        }
        Action::OpenUrl { url, name } => {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if ui.add(egui::TextEdit::singleline(url).desired_width(200.0).hint_text("https://...")).changed() {
                    changed = true;
                }
                if ui.add(egui::TextEdit::singleline(name).desired_width(110.0).hint_text("Label")).changed() {
                    changed = true;
                }
            });
        }
        Action::Seek(secs) => {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Seconds:").font(font_reg(st.fs(12.0))).color(pal.label_secondary));
                let s_txt = format!("{secs:+}s");
                let mut f = *secs as f32;
                if slider_f32(ui, pal, st, &mut f, -60.0..=60.0, &s_txt) {
                    *secs = f.round() as i32;
                    changed = true;
                }
            });
        }
        Action::RunWorkflow { id, name } => {
            ui.add_space(4.0);
            egui::ComboBox::from_id_salt((id_salt, "wf"))
                .selected_text(if name.is_empty() { "Select workflow" } else { name.as_str() })
                .width(210.0)
                .show_ui(ui, |ui| {
                    for w in workflows {
                        if ui.selectable_label(*id == w.id, &w.name).clicked() {
                            *id = w.id.clone();
                            *name = w.name.clone();
                            changed = true;
                        }
                    }
                });
        }
        Action::PasteSignature { name, auto_paste } => {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt((id_salt, "sig"))
                    .selected_text(if name.is_empty() { "Select signature" } else { name.as_str() })
                    .width(180.0)
                    .show_ui(ui, |ui| {
                        for sg in sigs {
                            if ui.selectable_label(*name == sg.name, &sg.name).clicked() {
                                *name = sg.name.clone();
                                changed = true;
                            }
                        }
                    });
                if ui.checkbox(auto_paste, "Auto Ctrl+V").changed() {
                    changed = true;
                }
            });
        }
        _ => {}
    }
    changed
}

fn font_reg(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}
fn font_semi(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(Arc::from("semibold")))
}
fn lerp_col(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()), m(a.a(), b.a()))
}
fn short_str(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let mut o: String = s.chars().take(max.saturating_sub(1)).collect();
        o.push('…');
        o
    }
}

fn status_chip(ui: &mut egui::Ui, pal: Palette, label: &str, ok: bool, fsz: f32) {
    let col = if ok { pal.success_text } else { pal.amber_text };
    egui::Frame::new()
        .fill(pal.card_alt_bg)
        .corner_radius(CornerRadius::same(14))
        .inner_margin(Margin::symmetric(10, 4))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(if ok { "●" } else { "○" }).font(font_semi(fsz - 1.0)).color(col));
                ui.label(RichText::new(label).font(font_semi(fsz)).color(pal.label_primary));
            });
        });
}

fn draw_zone_preview(ui: &mut egui::Ui, pal: Palette, z: &Zones, snap: &UiSnapshot, h: f32, fsz: f32) {
    let w = ui.available_width().max(160.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, CornerRadius::same(12), pal.input_bg);
    p.rect_stroke(rect, CornerRadius::same(12), Stroke::new(1.0_f32, pal.border_subtle), StrokeKind::Inside);

    let lx = rect.left() + z.left * rect.width();
    let rx = rect.right() - z.right * rect.width();
    let ty = rect.top() + z.top * rect.height();
    let by = rect.bottom() - z.bottom * rect.height();
    let line = Stroke::new(1.0_f32, pal.separator);
    p.line_segment([Pos2::new(lx, rect.top()), Pos2::new(lx, rect.bottom())], line);
    p.line_segment([Pos2::new(rx, rect.top()), Pos2::new(rx, rect.bottom())], line);
    p.line_segment([Pos2::new(lx, ty), Pos2::new(rx, ty)], line);
    p.line_segment([Pos2::new(lx, by), Pos2::new(rx, by)], line);

    p.text(rect.center(), Align2::CENTER_CENTER, "Roulette", font_reg(fsz), pal.label_tertiary);
    for win in snap.live_trail.windows(2) {
        let a = Pos2::new(rect.left() + win[0].x * rect.width(), rect.top() + win[0].y * rect.height());
        let b = Pos2::new(rect.left() + win[1].x * rect.width(), rect.top() + win[1].y * rect.height());
        p.line_segment([a, b], Stroke::new(2.0_f32, pal.accent_text));
    }
    if let Some(pt) = snap.live_point {
        let dp = Pos2::new(rect.left() + pt.x * rect.width(), rect.top() + pt.y * rect.height());
        p.circle_filled(dp, 5.0, pal.accent_fill);
    }
}

fn draw_egui_icon(painter: &egui::Painter, icon: IconId, center: Pos2, sz: f32, color: Color32) {
    struct EguiIconAdapter<'a> {
        p: &'a egui::Painter,
        col: Color32,
    }
    impl EguiIconAdapter<'_> {
        fn c(&self, alpha: f32) -> Color32 {
            let a = (self.col.a() as f32 * alpha.clamp(0.0, 1.0)).round() as u8;
            Color32::from_rgba_unmultiplied(self.col.r(), self.col.g(), self.col.b(), a)
        }
    }
    impl IconDraw for EguiIconAdapter<'_> {
        fn line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, width: f32, alpha: f32) {
            self.p.line_segment([Pos2::new(x0, y0), Pos2::new(x1, y1)], Stroke::new(width, self.c(alpha)));
        }
        fn fill_rr(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, r: f32, alpha: f32) {
            let rect = Rect::from_min_max(Pos2::new(x0, y0), Pos2::new(x1, y1));
            self.p.rect_filled(rect, CornerRadius::same(r.round().clamp(0.0, 255.0) as u8), self.c(alpha));
        }
        fn stroke_rr(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, r: f32, width: f32, alpha: f32) {
            let rect = Rect::from_min_max(Pos2::new(x0, y0), Pos2::new(x1, y1));
            self.p.rect_stroke(
                rect,
                CornerRadius::same(r.round().clamp(0.0, 255.0) as u8),
                Stroke::new(width, self.c(alpha)),
                StrokeKind::Middle,
            );
        }
        fn fill_circle(&mut self, cx: f32, cy: f32, r: f32, alpha: f32) {
            self.p.circle_filled(Pos2::new(cx, cy), r, self.c(alpha));
        }
        fn stroke_circle(&mut self, cx: f32, cy: f32, r: f32, width: f32, alpha: f32) {
            self.p.circle_stroke(Pos2::new(cx, cy), r, Stroke::new(width, self.c(alpha)));
        }
        fn fill_tri(&mut self, ax: f32, ay: f32, bx: f32, by: f32, cx: f32, cy: f32, alpha: f32) {
            self.p.add(Shape::convex_polygon(
                vec![Pos2::new(ax, ay), Pos2::new(bx, by), Pos2::new(cx, cy)],
                self.c(alpha),
                Stroke::NONE,
            ));
        }
    }
    let mut ad = EguiIconAdapter { p: painter, col: color };
    icons::draw_icon(&mut ad, icon, center.x, center.y, sz);
}

/// Cohesive squircle brand emblem matching `assets/fluxpad.ico` and the system tray icon.
fn draw_brand_mark(painter: &egui::Painter, rect: Rect, pal: Palette) {
    painter.rect_filled(rect, CornerRadius::same(8), pal.accent_fill);
    let pad = Rect::from_center_size(rect.center(), Vec2::new(rect.width() * 0.64, rect.height() * 0.48));
    painter.rect_filled(
        pad,
        CornerRadius::same(3),
        Color32::from_rgba_unmultiplied(255, 255, 255, 42),
    );
    painter.rect_stroke(
        pad,
        CornerRadius::same(3),
        Stroke::new(1.1_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 210)),
        StrokeKind::Inside,
    );
    let c = pad.center();
    let pts = vec![
        Pos2::new(c.x - pad.width() * 0.30, c.y + pad.height() * 0.16),
        Pos2::new(c.x - pad.width() * 0.08, c.y - pad.height() * 0.18),
        Pos2::new(c.x + pad.width() * 0.10, c.y + pad.height() * 0.18),
        Pos2::new(c.x + pad.width() * 0.30, c.y - pad.height() * 0.14),
    ];
    painter.add(Shape::line(pts, Stroke::new(1.5_f32, pal.on_accent)));
    painter.circle_filled(
        Pos2::new(c.x + pad.width() * 0.30, c.y - pad.height() * 0.14),
        1.7,
        pal.on_accent,
    );
}

fn install_windows_fonts(ctx: &egui::Context) {
    let mut defs = FontDefinitions::default();
    if let Ok(bytes) = std::fs::read(r"C:\Windows\Fonts\segoeui.ttf") {
        defs.font_data.insert("segoe".into(), Arc::new(FontData::from_owned(bytes)));
        defs.families.entry(FontFamily::Proportional).or_default().insert(0, "segoe".into());
    }
    let semi_path = if std::path::Path::new(r"C:\Windows\Fonts\seguisb.ttf").exists() {
        r"C:\Windows\Fonts\seguisb.ttf"
    } else {
        r"C:\Windows\Fonts\segoeuib.ttf"
    };
    if let Ok(bytes) = std::fs::read(semi_path) {
        defs.font_data.insert("semibold".into(), Arc::new(FontData::from_owned(bytes)));
        let mut fam = vec!["semibold".into()];
        if let Some(prop) = defs.families.get(&FontFamily::Proportional) {
            fam.extend(prop.iter().cloned());
        }
        defs.families.insert(FontFamily::Name(Arc::from("semibold")), fam);
    } else {
        let prop = defs.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
        defs.families.insert(FontFamily::Name(Arc::from("semibold")), prop);
    }
    ctx.set_fonts(defs);
}

fn apply_visuals(ctx: &egui::Context, pal: Palette, font_scale: f32, density: UiDensity) {
    let mut v = if pal.dark { egui::Visuals::dark() } else { egui::Visuals::light() };
    v.panel_fill = pal.window_bg;
    v.window_fill = pal.window_bg;
    v.extreme_bg_color = pal.input_bg;
    v.override_text_color = Some(pal.label_primary);
    v.selection.bg_fill = pal.accent_soft;
    v.selection.stroke = Stroke::new(1.0_f32, pal.accent_fill);
    v.widgets.noninteractive.bg_fill = pal.card_bg;
    v.widgets.noninteractive.bg_stroke = Stroke::NONE;
    v.widgets.inactive.bg_fill = pal.card_alt_bg;
    v.widgets.inactive.weak_bg_fill = pal.card_alt_bg;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, pal.border_subtle);
    v.widgets.inactive.corner_radius = CornerRadius::same(8);
    v.widgets.hovered.bg_fill = pal.nav_hover_bg;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, pal.accent_fill);
    v.widgets.hovered.corner_radius = CornerRadius::same(8);
    v.widgets.active.bg_fill = pal.accent_soft;
    v.widgets.active.bg_stroke = Stroke::new(1.0_f32, pal.accent_fill);
    v.widgets.active.corner_radius = CornerRadius::same(8);
    ctx.set_visuals(v);

    ctx.style_mut(|s| {
        s.spacing.item_spacing = Vec2::new(density.gap(), density.gap() * 0.8);
        s.spacing.button_padding = Vec2::new(12.0, 5.0);
        s.spacing.interact_size.y = 28.0;
        s.text_styles.insert(egui::TextStyle::Body, font_reg(13.0 * font_scale));
        s.text_styles.insert(egui::TextStyle::Button, font_semi(12.5 * font_scale));
        s.text_styles.insert(egui::TextStyle::Small, font_reg(11.0 * font_scale));
        s.text_styles.insert(egui::TextStyle::Heading, font_semi(18.0 * font_scale));
    });

    ctx.tessellation_options_mut(|t| {
        t.bezier_tolerance = 0.08;
        t.round_rects_to_pixels = false;
    });
}

pub fn run() {
    let start_hidden = std::env::args().any(|a| a == "--tray");
    let prefs = win_theme::read_system_prefs();
    let cfg = load_config();
    let options = eframe::NativeOptions {
        multisampling: 4,
        viewport: egui::ViewportBuilder::default()
            .with_title("FluxPad")
            .with_inner_size([1080.0, 740.0])
            .with_min_inner_size([800.0, 560.0])
            .with_visible(!start_hidden)
            .with_icon(crate::icon::window_icon()),
        ..Default::default()
    };
    let _ = eframe::run_native(
        "FluxPad",
        options,
        Box::new(move |cc| {
            use raw_window_handle::{HasWindowHandle, RawWindowHandle};
            let mut root_hwnd = 0isize;
            if let Ok(handle) = cc.window_handle() {
                if let RawWindowHandle::Win32(win) = handle.as_raw() {
                    root_hwnd = win.hwnd.get();
                    input::set_root_window(root_hwnd);
                    win_theme::apply_dwm_main_window(root_hwnd, prefs.dark);
                    if start_hidden {
                        input::hide_root_window();
                    }
                }
            }
            input::set_context(cc.egui_ctx.clone());
            install_windows_fonts(&cc.egui_ctx);
            apply_visuals(
                &cc.egui_ctx,
                Palette::build(prefs.dark, cfg.accent_theme),
                cfg.font_scale,
                cfg.ui_density,
            );
            Ok(Box::new(FluxPadApp::new(root_hwnd, prefs, start_hidden)))
        }),
    );
}
