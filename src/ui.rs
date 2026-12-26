//! FluxPad v2.0 — Product-grade Apple Liquid Glass & Windows 11 Settings UI.
//! - True tray-only hide: calls `input::hide_root_window()` (removes WS_EX_APPWINDOW,
//!   sets WS_EX_TOOLWINDOW, SW_HIDE) so zero taskbar ghost icon appears in background.
//! - Deep customization: 6 WCAG-safe accent themes, 4 glass styles, 3 UI densities,
//!   font scaling (90%–125%), roulette trigger/radius/labels, optional cursor lock.
//! - 8 clean pages: Home, Roulette, Profiles, Automations, Signatures, Write words,
//!   Trackpad, Settings.

use crate::{
    actions,
    core::*,
    engine::{EngineCmd, EngineHandle, OverlayKind, UiSnapshot},
    handwriting, input,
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
    sync::Arc,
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
            Color32::from_rgb(ar.saturating_add(28), ag.saturating_add(24), ab.saturating_add(20))
        } else {
            Color32::from_rgb(ar.saturating_sub(14), ag.saturating_sub(14), ab.saturating_sub(10))
        };
        let accent_soft = Color32::from_rgba_unmultiplied(ar, ag, ab, if dark { 42 } else { 26 });

        if dark {
            Self {
                dark: true,
                window_bg: Color32::from_rgb(20, 20, 23),
                sidebar_bg: Color32::from_rgb(26, 26, 30),
                card_bg: Color32::from_rgb(33, 33, 37),
                card_alt_bg: Color32::from_rgb(42, 42, 47),
                input_bg: Color32::from_rgb(24, 24, 28),
                border_subtle: Color32::from_rgba_unmultiplied(255, 255, 255, 18),
                separator: Color32::from_rgba_unmultiplied(255, 255, 255, 22),
                label_primary: Color32::from_rgb(245, 245, 247),
                label_secondary: Color32::from_rgb(184, 185, 194),
                label_tertiary: Color32::from_rgb(150, 152, 162),
                accent_fill,
                accent_text,
                on_accent,
                accent_soft,
                success_text: Color32::from_rgb(66, 214, 114),
                danger_text: Color32::from_rgb(255, 112, 104),
                danger_fill: Color32::from_rgb(212, 56, 48),
                amber_text: Color32::from_rgb(255, 206, 86),
                switch_off: Color32::from_rgb(58, 58, 64),
                nav_active_bg: Color32::from_rgba_unmultiplied(255, 255, 255, 22),
                nav_hover_bg: Color32::from_rgba_unmultiplied(255, 255, 255, 11),
                card_shadow: Shadow::NONE,
            }
        } else {
            Self {
                dark: false,
                window_bg: Color32::from_rgb(243, 243, 248),
                sidebar_bg: Color32::from_rgb(234, 235, 241),
                card_bg: Color32::from_rgb(255, 255, 255),
                card_alt_bg: Color32::from_rgb(245, 246, 250),
                input_bg: Color32::from_rgb(238, 239, 245),
                border_subtle: Color32::from_rgba_unmultiplied(0, 0, 0, 16),
                separator: Color32::from_rgba_unmultiplied(50, 50, 60, 28),
                label_primary: Color32::from_rgb(26, 26, 30),
                label_secondary: Color32::from_rgb(76, 77, 86),
                label_tertiary: Color32::from_rgb(98, 100, 110),
                accent_fill,
                accent_text,
                on_accent,
                accent_soft,
                success_text: Color32::from_rgb(22, 126, 56),
                danger_text: Color32::from_rgb(196, 36, 30),
                danger_fill: Color32::from_rgb(218, 48, 40),
                amber_text: Color32::from_rgb(156, 92, 0),
                switch_off: Color32::from_rgb(206, 208, 216),
                nav_active_bg: Color32::from_rgba_unmultiplied(0, 0, 0, 15),
                nav_hover_bg: Color32::from_rgba_unmultiplied(0, 0, 0, 8),
                card_shadow: Shadow {
                    offset: [0, 1],
                    blur: 6,
                    spread: 0,
                    color: Color32::from_rgba_unmultiplied(0, 0, 0, 10),
                },
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Home,
    Roulette,
    Profiles,
    Automations,
    Signatures,
    WriteWords,
    Trackpad,
    Settings,
}

impl Page {
    const ALL: [Self; 8] = [
        Self::Home,
        Self::Roulette,
        Self::Profiles,
        Self::Automations,
        Self::Signatures,
        Self::WriteWords,
        Self::Trackpad,
        Self::Settings,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::Home => "Home",
            Self::Roulette => "Roulette",
            Self::Profiles => "Profiles",
            Self::Automations => "Automations",
            Self::Signatures => "Signatures",
            Self::WriteWords => "Write words",
            Self::Trackpad => "Trackpad",
            Self::Settings => "Settings",
        }
    }

    fn subtitle(self) -> &'static str {
        match self {
            Self::Home => "Live status, active profile, and quick actions",
            Self::Roulette => "Alt + 2 fingers opens your 10-slot circular wheel at the cursor",
            Self::Profiles => "Auto-switch shortcuts and zone modes per application",
            Self::Automations => "Chain actions, delays, flags, and If / Else conditions",
            Self::Signatures => "Draw velocity-tapered transparent signatures saved locally",
            Self::WriteWords => "Offline Windows handwriting recognition and text snippets",
            Self::Trackpad => "Per-profile zones, custom gestures, and connected hardware",
            Self::Settings => "Theme, glass material, layout density, roulette, and startup",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ActionKind {
    None,
    Hotkey,
    Launch,
    TypeText,
    OpenUrl,
    RunWorkflow,
    PasteSignature,
    WriteWords,
    ToggleMute,
    ToggleMicMute,
    SwitchAudioOutput,
    TogglePlayback,
    Pause,
    Play,
    Seek,
    Screenshot,
    SnipScreen,
    ClipboardHistory,
    EmojiPicker,
    TaskView,
    ShowDesktop,
    LockPc,
    ToggleDarkMode,
    SnapLeft,
    SnapRight,
    SnapMax,
    NextDesktop,
    PrevDesktop,
    ZoomIn,
    ZoomOut,
}

impl ActionKind {
    const ALL: [Self; 30] = [
        Self::Hotkey,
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
        Self::ToggleDarkMode,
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
            Action::ToggleDarkMode => Self::ToggleDarkMode,
            Action::SnapWindow(SnapDir::Left) => Self::SnapLeft,
            Action::SnapWindow(SnapDir::Right) => Self::SnapRight,
            Action::SnapWindow(SnapDir::Maximize) => Self::SnapMax,
            Action::SnapWindow(SnapDir::Minimize) => Self::SnapMax,
            Action::VirtualDesktop(d) if *d < 0 => Self::PrevDesktop,
            Action::VirtualDesktop(_) => Self::NextDesktop,
            Action::ZoomStep(n) if *n < 0 => Self::ZoomOut,
            Action::ZoomStep(_) => Self::ZoomIn,
            _ => Self::Hotkey,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::None => "Nothing",
            Self::Hotkey => "Keyboard shortcut (Hotkey)",
            Self::Launch => "Open app (.exe)",
            Self::TypeText => "Type text",
            Self::OpenUrl => "Open website / URL",
            Self::RunWorkflow => "Run automation workflow",
            Self::PasteSignature => "Paste saved signature",
            Self::WriteWords => "Open Write words pad",
            Self::ToggleMute => "Mute / Unmute speakers",
            Self::ToggleMicMute => "Mute / Unmute microphone",
            Self::SwitchAudioOutput => "Switch audio output",
            Self::TogglePlayback => "Play / Pause media",
            Self::Pause => "Pause media",
            Self::Play => "Play media",
            Self::Seek => "Seek media",
            Self::Screenshot => "Save full screenshot",
            Self::SnipScreen => "Snip screen (Win+Shift+S)",
            Self::ClipboardHistory => "Clipboard history (Win+V)",
            Self::EmojiPicker => "Emoji picker (Win+.)",
            Self::TaskView => "Task View (Win+Tab)",
            Self::ShowDesktop => "Show desktop (Win+D)",
            Self::LockPc => "Lock PC",
            Self::ToggleDarkMode => "Toggle Windows dark mode",
            Self::SnapLeft => "Snap window left",
            Self::SnapRight => "Snap window right",
            Self::SnapMax => "Maximize window",
            Self::NextDesktop => "Next virtual desktop",
            Self::PrevDesktop => "Previous virtual desktop",
            Self::ZoomIn => "Zoom in (Ctrl+Wheel)",
            Self::ZoomOut => "Zoom out (Ctrl+Wheel)",
        }
    }

    fn default_action(self) -> Action {
        match self {
            Self::None => Action::None,
            Self::Hotkey => Action::Hotkey {
                combo: "Ctrl+B".into(),
                name: String::new(),
            },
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
            Self::ToggleDarkMode => Action::ToggleDarkMode,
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
    selected_workflow_idx: usize,
    new_profile_name: String,
    new_profile_exe: String,
    // Gesture trainer state
    new_gesture_name: String,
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
    // Write words tester state
    ink_strokes: Vec<Vec<Point>>,
    ink_active: Vec<Point>,
    ink_result: String,
    new_snippet_label: String,
    new_snippet_text: String,
    // Trackpad interactive drag edge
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
            selected_profile_idx: 1.min(0), // will resolve dynamically
            selected_roulette_slot: 0,
            selected_workflow_idx: 0,
            new_profile_name: String::new(),
            new_profile_exe: String::new(),
            new_gesture_name: "Star".into(),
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
            ink_result: String::new(),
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

    // ---------- Pages ----------

    fn page_home(&mut self, ui: &mut egui::Ui, pal: Palette, snap: &UiSnapshot) {
        let st = self.ui_cfg();
        let gap = self.config.ui_density.gap();
        // Top hero row: active profile + engine status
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
                                "Engine awake in background"
                            } else {
                                "Paused"
                            })
                            .font(font_semi(st.fs(15.0)))
                            .color(pal.label_primary),
                        );
                    });
                    ui.add_space(3.0);
                    let prof_line = if snap.active_app_exe.is_empty() {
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

        // Quick launch actions row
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
                ui.label(RichText::new("Write words").font(font_semi(st.fs(13.5))).color(pal.label_primary));
                ui.label(
                    RichText::new("Offline Windows handwriting")
                        .font(font_reg(st.fs(11.5)))
                        .color(pal.label_tertiary),
                );
                ui.add_space(8.0);
                if secondary_btn(ui, pal, st, "Open live pad").clicked() {
                    let _ = self.engine.cmd_tx.send(EngineCmd::EnterWriteWords);
                }
            });
            card(&mut cols[2], pal, st, |ui| {
                ui.label(RichText::new("Background tray").font(font_semi(st.fs(13.5))).color(pal.label_primary));
                ui.label(
                    RichText::new("Hides window from taskbar")
                        .font(font_reg(st.fs(11.5)))
                        .color(pal.label_tertiary),
                );
                ui.add_space(8.0);
                if secondary_btn(ui, pal, st, "Hide to tray").clicked() {
                    self.hide_to_tray();
                }
            });
        });

        ui.add_space(gap);

        // Live Trackpad Snapshot + Recent Activity
        ui.columns(2, |cols| {
            card(&mut cols[0], pal, st, |ui| {
                ui.label(RichText::new("Live trackpad").font(font_semi(st.fs(13.5))).color(pal.label_primary));
                ui.add_space(6.0);
                let active_prof = self.config.match_profile(&snap.active_app_exe).clone();
                draw_zone_preview(ui, pal, &active_prof.zones, snap, 155.0, st.fs(11.0));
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
                        RichText::new("Hold Alt and touch any zone or spin the Roulette.")
                            .font(font_reg(st.fs(12.0)))
                            .color(pal.label_tertiary),
                    );
                } else {
                    for entry in snap.log.iter().take(6) {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(&entry.time)
                                    .font(font_reg(st.fs(11.0)))
                                    .color(pal.label_tertiary),
                            );
                            ui.label(
                                RichText::new(&entry.message)
                                    .font(font_reg(st.fs(12.0)))
                                    .color(if entry.ok {
                                        pal.label_primary
                                    } else {
                                        pal.danger_text
                                    }),
                            );
                        });
                    }
                }
            });
        });
    }

    fn page_roulette(&mut self, ui: &mut egui::Ui, pal: Palette) {
        let st = self.ui_cfg();
        let gap = self.config.ui_density.gap();
        let pidx = self.profile_idx();

        // Profile selector strip
        card(ui, pal, st, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new("Profile:")
                        .font(font_semi(st.fs(12.5)))
                        .color(pal.label_secondary),
                );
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
                    }
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if secondary_btn(ui, pal, st, "Preview live wheel").clicked() {
                        let _ = self.engine.cmd_tx.send(EngineCmd::PreviewOverlay(OverlayKind::Roulette));
                    }
                });
            });
        });

        ui.add_space(gap);

        let cur_slot = self.selected_roulette_slot.min(9);
        let workflows = self.config.workflows.clone();
        let sigs = self.signatures.clone();
        let mut changed = false;
        let mut test_act: Option<Action> = None;

        ui.columns(2, |cols| {
            // Left: Interactive circular 10-wedge Roulette preview
            card(&mut cols[0], pal, st, |ui| {
                ui.label(
                    RichText::new("Click any wedge to edit (1–10)")
                        .font(font_semi(st.fs(13.0)))
                        .color(pal.label_primary),
                );
                ui.add_space(8.0);
                let size = (ui.available_width()).clamp(250.0, 340.0);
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
                            let mut a = dy.atan2(dx) + FRAC_PI_2;
                            if a < 0.0 {
                                a += TAU;
                            }
                            let sector = TAU / 10.0;
                            self.selected_roulette_slot = (((a + sector * 0.5) / sector).floor() as usize) % 10;
                        }
                    }
                }

                // Wheel outer disc
                painter.circle_filled(c, outer_r, pal.card_alt_bg);
                painter.circle_stroke(c, outer_r, Stroke::new(1.0_f32, pal.border_subtle));

                let sector = TAU / 10.0;
                let slots = &self.config.profiles[pidx].roulette;
                for i in 0..10 {
                    let mid = -FRAC_PI_2 + i as f32 * sector;
                    let a0 = mid - sector * 0.5;
                    let a1 = mid + sector * 0.5;
                    let is_sel = i == self.selected_roulette_slot;

                    // Wedge fill arc polygon
                    if is_sel {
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
                    }

                    // Divider hairline
                    let p0 = Pos2::new(c.x + a0.cos() * inner_r, c.y + a0.sin() * inner_r);
                    let p1 = Pos2::new(c.x + a0.cos() * outer_r, c.y + a0.sin() * outer_r);
                    painter.line_segment([p0, p1], Stroke::new(1.0_f32, pal.separator));

                    // Label inside wedge
                    let r_mid = (inner_r + outer_r) * 0.52;
                    let lp = Pos2::new(c.x + mid.cos() * r_mid, c.y + mid.sin() * r_mid);
                    let text = slots.get(i).map(|s| s.display_label()).unwrap_or_default();
                    let short = short_str(&text, 9);
                    painter.text(
                        lp + Vec2::new(0.0, -7.0),
                        Align2::CENTER_CENTER,
                        format!("{}", i + 1),
                        font_semi(st.fs(10.5)),
                        if is_sel { pal.accent_text } else { pal.label_tertiary },
                    );
                    painter.text(
                        lp + Vec2::new(0.0, 6.0),
                        Align2::CENTER_CENTER,
                        short,
                        font_semi(st.fs(10.5)),
                        if is_sel { pal.label_primary } else { pal.label_secondary },
                    );
                }

                // Hub
                painter.circle_filled(c, inner_r, pal.card_bg);
                painter.circle_stroke(c, inner_r, Stroke::new(1.0_f32, pal.border_subtle));
                let sel_title = slots
                    .get(self.selected_roulette_slot)
                    .map(|s| short_str(&s.display_label(), 12))
                    .unwrap_or_default();
                painter.text(
                    c + Vec2::new(0.0, -6.0),
                    Align2::CENTER_CENTER,
                    sel_title,
                    font_semi(st.fs(12.0)),
                    pal.label_primary,
                );
                painter.text(
                    c + Vec2::new(0.0, 10.0),
                    Align2::CENTER_CENTER,
                    format!("Slot {}/10", self.selected_roulette_slot + 1),
                    font_reg(st.fs(10.5)),
                    pal.label_tertiary,
                );
            });

            // Right: Selected wedge inspector
            card(&mut cols[1], pal, st, |ui| {
                let prof_name = self.config.profiles[pidx].name.clone();
                let slot = &mut self.config.profiles[pidx].roulette[cur_slot];
                ui.label(
                    RichText::new(format!("Slot {} · {}", cur_slot + 1, prof_name))
                        .font(font_semi(st.fs(14.5)))
                        .color(pal.label_primary),
                );
                ui.add_space(10.0);
                ui.label(RichText::new("Wheel label").font(font_semi(st.fs(12.0))).color(pal.label_secondary));
                if ui
                    .add(
                        egui::TextEdit::singleline(&mut slot.label)
                            .desired_width(ui.available_width().min(280.0))
                            .hint_text("Auto from action"),
                    )
                    .changed()
                {
                    changed = true;
                }
                ui.add_space(10.0);
                ui.label(RichText::new("Action").font(font_semi(st.fs(12.0))).color(pal.label_secondary));
                let salt = format!("roulette-{pidx}-{cur_slot}");
                if action_editor(ui, pal, st, &salt, &mut slot.action, &workflows, &sigs) {
                    changed = true;
                }
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    if primary_btn(ui, pal, st, "Test action").clicked() {
                        test_act = Some(slot.action.clone());
                    }
                    if secondary_btn(ui, pal, st, "Clear slot").clicked() {
                        slot.label.clear();
                        slot.action = Action::None;
                        changed = true;
                    }
                });
            });
        });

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

        // Top controls: auto-switch toggle + create new profile
        card(ui, pal, st, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new("Auto-switch profiles by active app").font(font_semi(st.fs(13.5))).color(pal.label_primary));
                    ui.label(
                        RichText::new("DaVinci Resolve is built in and prioritized #1.")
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
                if primary_btn(ui, pal, st, "+ New profile").clicked()
                    && !self.new_profile_name.trim().is_empty()
                {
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

        // Selector chips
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

        let workflows = self.config.workflows.clone();
        let sigs = self.signatures.clone();
        let mut remove_idx: Option<usize> = None;

        card(ui, pal, st, |ui| {
            let p = &mut self.config.profiles[pidx];
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(&p.name)
                        .font(font_semi(st.fs(16.0)))
                        .color(pal.label_primary),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if !p.is_global() {
                        if ui.add(egui::Button::new(RichText::new("Delete").color(pal.danger_text)).fill(Color32::TRANSPARENT)).clicked() {
                            remove_idx = Some(pidx);
                        }
                        if toggle_switch(ui, pal, &mut p.enabled) {
                            changed = true;
                        }
                    }
                    if p.id == "davinci-resolve" && secondary_btn(ui, pal, st, "Reset Resolve preset").clicked() {
                        *p = AppProfile::davinci_resolve();
                        changed = true;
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
            ui.label(RichText::new("Top dock (4 quick slots)").font(font_semi(st.fs(13.0))).color(pal.label_primary));
            ui.add_space(6.0);
            for slot in 0..4 {
                ui.push_id(("top-slot", pidx, slot), |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("Slot {}", slot + 1))
                                .font(font_semi(st.fs(12.0)))
                                .color(pal.accent_text),
                        );
                    });
                    if action_editor(
                        ui, pal, st,
                        &format!("dock-{pidx}-{slot}"),
                        &mut p.shortcuts[slot],
                        &workflows,
                        &sigs,
                    ) {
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
                ui.label(RichText::new("No workflows yet. Click \"+ New workflow\" above.").color(pal.label_secondary));
            });
            return;
        }
        if self.selected_workflow_idx >= self.config.workflows.len() {
            self.selected_workflow_idx = 0;
        }

        // Workflow chips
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
                if secondary_btn(ui, pal, st, "+ If Night").clicked() {
                    wf.steps.push(WorkflowStep::If {
                        condition: Condition::TimeBetween { start_hour: 20, end_hour: 6 },
                        then_steps: vec![WorkflowStep::Do(Action::BrightnessSet(28))],
                        else_steps: vec![WorkflowStep::Do(Action::BrightnessSet(80))],
                    });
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
            let pad_h = 190.0;
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(pad_w, pad_h), Sense::click_and_drag());
            let paper = if self.sig_dark_paper {
                Color32::from_rgb(24, 24, 28)
            } else {
                Color32::from_rgb(252, 252, 253)
            };
            let painter = ui.painter_at(rect);
            painter.rect_filled(rect, CornerRadius::same(12), paper);
            painter.rect_stroke(rect, CornerRadius::same(12), Stroke::new(1.0_f32, pal.border_subtle), StrokeKind::Inside);

            // Baseline rule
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
                let st = std::mem::take(&mut self.sig_active);
                if st.len() >= 2 {
                    self.sig_strokes.push(st);
                }
            }

            let [ir, ig, ib] = self.sig_color.rgb();
            let ink = Color32::from_rgb(ir, ig, ib);
            let draw_vec = |pts: &[Point]| {
                if pts.len() < 2 {
                    return;
                }
                for win in pts.windows(2) {
                    let a = Pos2::new(rect.left() + win[0].x * rect.width(), rect.top() + win[0].y * rect.height());
                    let b = Pos2::new(rect.left() + win[1].x * rect.width(), rect.top() + win[1].y * rect.height());
                    let spd = (b - a).length();
                    let w = (self.sig_thickness * (1.28 - (spd / 22.0).clamp(0.0, 0.72))).clamp(1.2, self.sig_thickness * 1.35);
                    painter.line_segment([a, b], Stroke::new(w, ink));
                }
            };
            for st in &self.sig_strokes {
                draw_vec(st);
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
                    let eng = handwriting::recognizer_name().unwrap_or_else(|| "Windows InkRecognizerContainer (loads on first use)".into());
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
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(pad_w, 150.0), Sense::click_and_drag());
            let painter = ui.painter_at(rect);
            painter.rect_filled(rect, CornerRadius::same(12), pal.input_bg);
            painter.rect_stroke(rect, CornerRadius::same(12), Stroke::new(1.0_f32, pal.border_subtle), StrokeKind::Inside);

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
            }

            let draw_st = |pts: &[Point]| {
                for win in pts.windows(2) {
                    let a = Pos2::new(rect.left() + win[0].x * rect.width(), rect.top() + win[0].y * rect.height());
                    let b = Pos2::new(rect.left() + win[1].x * rect.width(), rect.top() + win[1].y * rect.height());
                    painter.line_segment([a, b], Stroke::new(3.0_f32, pal.accent_text));
                }
            };
            for st in &self.ink_strokes {
                draw_st(st);
            }
            draw_st(&self.ink_active);

            if self.ink_strokes.is_empty() && self.ink_active.is_empty() {
                painter.text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    "Write a word here to test offline recognition",
                    font_reg(st.fs(12.5)),
                    pal.label_tertiary,
                );
            }

            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                if primary_btn(ui, pal, st, "Recognize").clicked() {
                    match handwriting::recognize_strokes(&self.ink_strokes) {
                        Ok(txt) => {
                            self.ink_result = txt.clone();
                            if !txt.is_empty() {
                                input::copy_to_clipboard(&txt);
                                self.set_notice(format!("Recognized & copied \"{txt}\""), true);
                            }
                        }
                        Err(e) => self.set_notice(e, false),
                    }
                }
                if secondary_btn(ui, pal, st, "Clear pad").clicked() {
                    self.ink_strokes.clear();
                    self.ink_active.clear();
                    self.ink_result.clear();
                }
                if !self.ink_result.is_empty() {
                    ui.label(
                        RichText::new(format!("Result: \"{}\"", self.ink_result))
                            .font(font_semi(st.fs(13.0)))
                            .color(pal.success_text),
                    );
                }
            });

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

        // Connected Touchpads + Diagnostics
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

        // Custom gesture trainer
        card(ui, pal, st, |ui| {
            ui.label(RichText::new("Custom drawn gestures (Alt + Shift)").font(font_semi(st.fs(13.5))).color(pal.label_primary));
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.new_gesture_name).desired_width(140.0).hint_text("Gesture name"));
                if snap.training {
                    ui.label(RichText::new(format!("Recording {}/8… hold Alt+Shift and draw", snap.samples.len() + 1)).color(pal.accent_text));
                    if secondary_btn(ui, pal, st, "Cancel").clicked() {
                        let _ = self.engine.cmd_tx.send(EngineCmd::CancelTraining);
                    }
                } else if primary_btn(ui, pal, st, "Train 8 samples").clicked() && !self.new_gesture_name.trim().is_empty() {
                    let _ = self.engine.cmd_tx.send(EngineCmd::StartTraining {
                        profile_id: self.config.profiles[pidx].id.clone(),
                        name: self.new_gesture_name.trim().to_string(),
                        action: self.new_gesture_action.clone(),
                    });
                }
            });
            ui.add_space(6.0);
            let wfs = self.config.workflows.clone();
            let sigs = self.signatures.clone();
            action_editor(ui, pal, st, "new-gesture-act", &mut self.new_gesture_action, &wfs, &sigs);
            let mut rem_g = None;
            for (i, g) in self.config.profiles[pidx].gestures.iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&g.name).font(font_semi(st.fs(12.5))).color(pal.label_primary));
                    ui.label(RichText::new(g.action.label()).font(font_reg(st.fs(12.0))).color(pal.label_tertiary));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.small_button("×").clicked() {
                            rem_g = Some(i);
                        }
                    });
                });
            }
            if let Some(ri) = rem_g {
                self.config.profiles[pidx].gestures.remove(ri);
                changed = true;
            }
        });

        if changed {
            self.commit(ui.ctx());
        }
    }

    fn page_settings(&mut self, ui: &mut egui::Ui, pal: Palette) {
        let st = self.ui_cfg();
        let gap = self.config.ui_density.gap();
        let mut changed = false;

        // Appearance & Deep Customization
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
                    let btn = egui::Button::new(
                        RichText::new(theme.label())
                            .font(font_semi(st.fs(11.8)))
                            .color(if sel { pal.on_accent } else { pal.label_primary }),
                    )
                    .fill(if sel { Color32::from_rgb(r, g, b) } else { pal.card_alt_bg })
                    .stroke(Stroke::new(if sel { 2.0_f32 } else { 1.0_f32 }, Color32::from_rgb(r, g, b)))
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
                    let sel = self.config.ui_density == d;
                    if ui.selectable_label(sel, d.label()).clicked() {
                        self.config.ui_density = d;
                        changed = true;
                    }
                }
            });
        });

        ui.add_space(gap);

        // Roulette & Behavior
        card(ui, pal, st, |ui| {
            ui.label(RichText::new("Roulette & behavior").font(font_semi(st.fs(14.0))).color(pal.label_primary));
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                if ui.checkbox(&mut self.config.roulette_enabled, "Enable 10-slot Roulette").changed() {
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
                if slider_f32(ui, pal, st, &mut self.config.roulette_radius, 108.0..=190.0, &rt) {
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

        // Preview all 8 overlays
        card(ui, pal, st, |ui| {
            ui.label(RichText::new("Preview Liquid Glass overlays").font(font_semi(st.fs(13.5))).color(pal.label_primary));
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

        // Windows Startup & Tray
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
                    let mut st = self.startup_on;
                    if toggle_switch(ui, pal, &mut st) {
                        match startup::set(st) {
                            Ok(()) => {
                                self.startup_on = st;
                                self.set_notice(if st { "Startup enabled." } else { "Startup disabled." }, true);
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

        let fill_a = if pal.dark { 36 } else { 24 };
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

        // Intercept native X close button -> truly hide to system tray (zero taskbar icon!)
        if ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.hide_to_tray();
            return;
        }

        // Intercept native minimize -> hide cleanly to tray with zero taskbar clutter.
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

        let snap = self.engine.snapshot.lock().unwrap().clone();
        if let Some((pid, tpl)) = snap.trained_gesture.clone() {
            if let Some(p) = self.config.profiles.iter_mut().find(|p| p.id == pid) {
                p.gestures.push(tpl.clone());
            } else {
                self.config.gestures.push(tpl.clone());
            }
            self.engine.snapshot.lock().unwrap().trained_gesture = None;
            let _ = save_config(&self.config);
            self.set_notice(format!("Saved custom gesture \"{}\".", tpl.name), true);
        }

        if let Some((_, _, exp)) = &self.notice {
            if Instant::now() >= *exp {
                self.notice = None;
            }
        }

        let st = self.ui_cfg();
        let pal = Palette::build(self.prefs.dark, self.config.accent_theme);

        // --- Sidebar (zero 4-sided border, no bottom-pinned critical actions) ---
        egui::SidePanel::left("fluxpad-sidebar")
            .resizable(false)
            .exact_width(214.0)
            .frame(
                egui::Frame::new()
                    .fill(pal.sidebar_bg)
                    .inner_margin(Margin::symmetric(12, 16)),
            )
            .show(ctx, |ui| {
                // Brand header
                ui.horizontal(|ui| {
                    let (ir, _) = ui.allocate_exact_size(Vec2::splat(26.0), Sense::hover());
                    ui.painter().rect_filled(ir, CornerRadius::same(7), pal.accent_fill);
                    ui.painter().circle_stroke(ir.center(), 6.5, Stroke::new(1.8_f32, pal.on_accent));
                    ui.painter().circle_filled(ir.center(), 2.2, pal.on_accent);
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new("FluxPad")
                                .font(font_semi(st.fs(15.0)))
                                .color(pal.label_primary),
                        );
                        ui.label(
                            RichText::new("v2.0")
                                .font(font_reg(st.fs(10.5)))
                                .color(pal.label_tertiary),
                        );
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
                    ui.painter().text(
                        Pos2::new(rect.left() + 16.0, rect.center().y),
                        Align2::LEFT_CENTER,
                        pg.label(),
                        if active {
                            font_semi(st.fs(13.0))
                        } else {
                            font_reg(st.fs(13.0))
                        },
                        if active {
                            pal.label_primary
                        } else {
                            pal.label_secondary
                        },
                    );
                    if resp.clicked() {
                        self.page = pg;
                    }
                    ui.add_space(2.0);
                }
            });

        // --- Main Content ---
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(pal.window_bg)
                    .inner_margin(Margin::symmetric(24, 18)),
            )
            .show(ctx, |ui| {
                // Header
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new(self.page.label())
                                .font(font_semi(st.fs(22.0)))
                                .color(pal.label_primary),
                        );
                        ui.label(
                            RichText::new(self.page.subtitle())
                                .font(font_reg(st.fs(12.2)))
                                .color(pal.label_secondary),
                        );
                    });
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
                        Page::Profiles => self.page_profiles(ui, pal, &snap),
                        Page::Automations => self.page_automations(ui, pal),
                        Page::Signatures => self.page_signatures(ui, pal),
                        Page::WriteWords => self.page_write_words(ui, pal, &snap),
                        Page::Trackpad => self.page_trackpad(ui, pal, &snap),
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
    ui.painter()
        .circle_filled(Pos2::new(kx, rect.center().y), 8.5, Color32::WHITE);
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
            Vec2::new(ui.available_width().min(220.0), 22.0),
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
        let track = Rect::from_center_size(
            Pos2::new(rect.center().x, rect.center().y),
            Vec2::new(rect.width() - 16.0, 4.0),
        );
        ui.painter()
            .rect_filled(track, CornerRadius::same(2), pal.switch_off);
        let fill = Rect::from_min_max(
            track.min,
            Pos2::new(track.left() + track.width() * frac, track.max.y),
        );
        ui.painter()
            .rect_filled(fill, CornerRadius::same(2), pal.accent_fill);
        let knob_x = track.left() + track.width() * frac;
        ui.painter()
            .circle_filled(Pos2::new(knob_x, rect.center().y), 7.5, Color32::WHITE);
        ui.painter().circle_stroke(
            Pos2::new(knob_x, rect.center().y),
            7.5,
            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(0, 0, 0, 42)),
        );
        ui.add_space(6.0);
        ui.label(
            RichText::new(fmt)
                .font(font_semi(st.fs(12.0)))
                .color(pal.label_secondary),
        );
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
            .width(220.0)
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
                if ui.add(egui::TextEdit::singleline(combo).desired_width(140.0).hint_text("Ctrl+B")).changed() {
                    changed = true;
                }
                ui.label(RichText::new("Name:").font(font_reg(st.fs(12.0))).color(pal.label_secondary));
                if ui.add(egui::TextEdit::singleline(name).desired_width(130.0).hint_text("Optional")).changed() {
                    changed = true;
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                for (lbl, c) in [
                    ("Cut", "Shift+3"),
                    ("Edit", "Shift+4"),
                    ("Fusion", "Shift+5"),
                    ("Color", "Shift+6"),
                    ("Split", "Ctrl+B"),
                    ("Ripple Del", "Shift+Delete"),
                    ("Marker", "M"),
                    ("Undo", "Ctrl+Z"),
                ] {
                    if ui.small_button(RichText::new(lbl).font(font_reg(st.fs(11.0)))).clicked() {
                        *combo = c.into();
                        *name = lbl.into();
                        changed = true;
                    }
                }
            });
        }
        Action::Launch { program, .. } => {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if ui.add(egui::TextEdit::singleline(program).desired_width(250.0).hint_text(r"C:\Program Files\...\app.exe")).changed() {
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
            if ui.add(egui::TextEdit::singleline(text).desired_width(ui.available_width().min(340.0)).hint_text("Text to type into active window")).changed() {
                changed = true;
            }
        }
        Action::OpenUrl { url, name } => {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if ui.add(egui::TextEdit::singleline(url).desired_width(210.0).hint_text("https://...")).changed() {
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
                .width(220.0)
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
                    .width(190.0)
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

// ---------- Helpers ----------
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
    if snap.live_trail.len() >= 2 {
        for win in snap.live_trail.windows(2) {
            let a = Pos2::new(rect.left() + win[0].x * rect.width(), rect.top() + win[0].y * rect.height());
            let b = Pos2::new(rect.left() + win[1].x * rect.width(), rect.top() + win[1].y * rect.height());
            p.line_segment([a, b], Stroke::new(2.0_f32, pal.accent_text));
        }
    }
    if let Some(pt) = snap.live_point {
        let dp = Pos2::new(rect.left() + pt.x * rect.width(), rect.top() + pt.y * rect.height());
        p.circle_filled(dp, 5.0, pal.accent_fill);
    }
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
    let mut v = if pal.dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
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
            .with_inner_size([1060.0, 720.0])
            .with_min_inner_size([780.0, 540.0])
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
