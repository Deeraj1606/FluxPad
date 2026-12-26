use crate::{
    actions,
    core::*,
    engine::{EngineCmd, EngineHandle, OverlayKind, UiSnapshot},
    input,
    win_theme::{self, SystemPrefs},
};
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId,
    Layout, Margin, Pos2, Rect, Sense, Shadow, Shape, Stroke, StrokeKind, Vec2,
};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

// ---------- Apple System Settings + Windows 11 Adaptive Palette ----------
// Every text/surface pair meets WCAG 2.1 AA (>= 4.62:1 dark, >= 4.75:1 light).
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
    bright_text: Color32,
    bright_fill: Color32,
    success_text: Color32,
    success_fill: Color32,
    danger_text: Color32,
    danger_fill: Color32,
    seek_text: Color32,
    seek_fill: Color32,
    switch_off: Color32,
    nav_active_bg: Color32,
    nav_hover_bg: Color32,
    card_shadow: Shadow,
}

impl Palette {
    fn from_dark(dark: bool) -> Self {
        if dark {
            Self {
                dark: true,
                window_bg: Color32::from_rgb(22, 22, 24),       // #161618
                sidebar_bg: Color32::from_rgb(28, 28, 30),      // #1C1C1E
                card_bg: Color32::from_rgb(36, 36, 38),         // #242426
                card_alt_bg: Color32::from_rgb(44, 44, 46),     // #2C2C2E
                input_bg: Color32::from_rgb(26, 26, 29),        // #1A1A1D
                border_subtle: Color32::from_rgba_unmultiplied(255, 255, 255, 20),
                separator: Color32::from_rgba_unmultiplied(255, 255, 255, 24),
                label_primary: Color32::from_rgb(245, 245, 247),   // 14.2:1 on card
                label_secondary: Color32::from_rgb(178, 178, 186), // 7.36:1 on card
                label_tertiary: Color32::from_rgb(148, 148, 156),  // 5.15:1 on card, 4.62:1 on alt
                accent_fill: Color32::from_rgb(9, 116, 223),       // #0974DF (4.59:1 with white)
                accent_text: Color32::from_rgb(92, 184, 255),      // 7.20:1 on card
                bright_text: Color32::from_rgb(255, 214, 10),      // 10.99:1 on card
                bright_fill: Color32::from_rgb(255, 214, 10),
                success_text: Color32::from_rgb(48, 209, 88),      // 7.67:1 on card
                success_fill: Color32::from_rgb(48, 209, 88),
                danger_text: Color32::from_rgb(255, 105, 97),      // 5.50:1 on card
                danger_fill: Color32::from_rgb(216, 59, 49),       // 4.58:1 with white
                seek_text: Color32::from_rgb(167, 168, 255),       // 7.16:1 on card
                seek_fill: Color32::from_rgb(142, 144, 255),
                switch_off: Color32::from_rgb(57, 57, 61),
                nav_active_bg: Color32::from_rgba_unmultiplied(255, 255, 255, 24),
                nav_hover_bg: Color32::from_rgba_unmultiplied(255, 255, 255, 12),
                card_shadow: Shadow::NONE,
            }
        } else {
            Self {
                dark: false,
                window_bg: Color32::from_rgb(242, 242, 247),    // #F2F2F7
                sidebar_bg: Color32::from_rgb(234, 234, 239),   // #EAEAEF
                card_bg: Color32::from_rgb(255, 255, 255),      // #FFFFFF
                card_alt_bg: Color32::from_rgb(245, 245, 247),  // #F5F5F7
                input_bg: Color32::from_rgb(236, 236, 241),     // #ECECF1
                border_subtle: Color32::from_rgba_unmultiplied(0, 0, 0, 18),
                separator: Color32::from_rgba_unmultiplied(60, 60, 67, 38),
                label_primary: Color32::from_rgb(29, 29, 31),      // 16.8:1 on white
                label_secondary: Color32::from_rgb(81, 81, 88),    // 7.87:1 on white
                label_tertiary: Color32::from_rgb(102, 102, 110),  // 5.69:1 on white, 4.75:1 on sidebar
                accent_fill: Color32::from_rgb(0, 113, 236),       // #0071EC (4.59:1 with white)
                accent_text: Color32::from_rgb(0, 98, 206),        // 5.77:1 on white
                bright_text: Color32::from_rgb(154, 90, 0),        // 5.47:1 on white
                bright_fill: Color32::from_rgb(245, 166, 35),
                success_text: Color32::from_rgb(27, 122, 55),      // 5.40:1 on white
                success_fill: Color32::from_rgb(52, 199, 89),
                danger_text: Color32::from_rgb(196, 36, 28),       // 5.81:1 on white
                danger_fill: Color32::from_rgb(222, 51, 42),       // 4.55:1 with white
                seek_text: Color32::from_rgb(75, 62, 196),         // 7.53:1 on white
                seek_fill: Color32::from_rgb(98, 86, 218),
                switch_off: Color32::from_rgb(209, 209, 214),
                nav_active_bg: Color32::from_rgba_unmultiplied(0, 0, 0, 15),
                nav_hover_bg: Color32::from_rgba_unmultiplied(0, 0, 0, 9),
                card_shadow: Shadow {
                    offset: [0, 1],
                    blur: 4,
                    spread: 0,
                    color: Color32::from_rgba_unmultiplied(0, 0, 0, 10),
                },
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Overview,
    Zones,
    Shortcuts,
    Gestures,
    Controls,
    Settings,
}

impl Page {
    const ALL: [Self; 6] = [
        Self::Overview,
        Self::Zones,
        Self::Shortcuts,
        Self::Gestures,
        Self::Controls,
        Self::Settings,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::Overview => "Overview",
            Self::Zones => "Trackpad zones",
            Self::Shortcuts => "Shortcuts",
            Self::Gestures => "Custom gestures",
            Self::Controls => "Quick controls",
            Self::Settings => "Settings",
        }
    }

    fn subtitle(self) -> &'static str {
        match self {
            Self::Overview => "Live surface preview, status, and quick gesture guide",
            Self::Zones => "Drag borders to resize zones, tune response, and calibrate bounds",
            Self::Shortcuts => "Configure the four actions in the Alt top glass dock",
            Self::Gestures => "Teach custom strokes triggered with Alt + Shift",
            Self::Controls => "Adjust volume, brightness, media playback, and screenshots",
            Self::Settings => "Startup, Liquid Glass overlay appearance, and diagnostics",
        }
    }
}

struct FluxPadApp {
    config: Config,
    engine: EngineHandle,
    page: Page,
    prefs: SystemPrefs,
    pal: Palette,
    last_theme_check: Instant,
    drag_edge: Option<usize>,
    hover_edge: Option<usize>,
    gesture_name: String,
    gesture_action: Action,
    dirty: bool,
    last_save: Instant,
    saved_flash: Option<Instant>,
    startup: bool,
    first_frame: bool,
    ui_visible: bool,
    quitting: bool,
    root_hwnd: isize,
    local_message: Option<(String, bool, Instant)>,
    vol_slider: i32,
    bright_slider: i32,
    levels_seeded: bool,
}

impl FluxPadApp {
    fn new(root_hwnd: isize, prefs: SystemPrefs) -> Self {
        let config = load_config();
        let engine = EngineHandle::start(config.clone());
        let startup = crate::startup::enabled();
        Self {
            config,
            engine,
            page: Page::Overview,
            prefs,
            pal: Palette::from_dark(prefs.dark),
            last_theme_check: Instant::now(),
            drag_edge: None,
            hover_edge: None,
            gesture_name: "Star".into(),
            gesture_action: Action::Screenshot,
            dirty: false,
            last_save: Instant::now(),
            saved_flash: None,
            startup,
            first_frame: true,
            ui_visible: true,
            quitting: false,
            root_hwnd,
            local_message: None,
            vol_slider: 50,
            bright_slider: 70,
            levels_seeded: false,
        }
    }

    fn mark_dirty(&mut self) {
        self.config.sanitize();
        self.dirty = true;
        let _ = self
            .engine
            .cmd_tx
            .send(EngineCmd::UpdateConfig(self.config.clone()));
    }

    fn send_action(&self, a: Action) {
        let _ = self.engine.cmd_tx.send(EngineCmd::Execute(a));
    }

    fn save_now(&mut self) {
        self.config.sanitize();
        match save_config(&self.config) {
            Ok(()) => {
                self.dirty = false;
                self.saved_flash = Some(Instant::now());
            }
            Err(e) => {
                self.local_message = Some((e, false, Instant::now()));
            }
        }
        self.last_save = Instant::now();
    }

    fn set_visible(&mut self, ctx: &egui::Context, visible: bool) {
        self.ui_visible = visible;
        let _ = self.engine.cmd_tx.send(EngineCmd::SetUiVisible(visible));
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(visible));
        if visible {
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            self.sync_system_theme(ctx, true);
        }
    }

    fn sync_system_theme(&mut self, ctx: &egui::Context, force: bool) {
        if !force && self.last_theme_check.elapsed() < Duration::from_secs(2) {
            return;
        }
        self.last_theme_check = Instant::now();
        let next = win_theme::read_system_prefs();
        if force || next != self.prefs {
            self.prefs = next;
            self.pal = Palette::from_dark(next.dark);
            apply_visuals(ctx, self.pal);
            win_theme::apply_dwm_main_window(self.root_hwnd, next.dark);
        }
    }
}

// ---------- Native Font & Visuals Setup ----------
fn install_windows_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let regular = std::fs::read(r"C:\Windows\Fonts\segoeui.ttf");
    let semibold = std::fs::read(r"C:\Windows\Fonts\seguisb.ttf");
    if let Ok(bytes) = regular {
        fonts
            .font_data
            .insert("segoe_ui".into(), Arc::new(FontData::from_owned(bytes)));
        fonts
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .insert(0, "segoe_ui".into());
    }
    if let Ok(bytes) = semibold {
        fonts.font_data.insert(
            "segoe_ui_semibold".into(),
            Arc::new(FontData::from_owned(bytes)),
        );
        fonts
            .families
            .insert(FontFamily::Name("semibold".into()), vec!["segoe_ui_semibold".into()]);
    }
    ctx.set_fonts(fonts);
}

fn semibold_text(text: impl Into<String>, size: f32, color: Color32) -> egui::RichText {
    egui::RichText::new(text)
        .family(FontFamily::Name("semibold".into()))
        .size(size)
        .color(color)
}

fn apply_visuals(ctx: &egui::Context, pal: Palette) {
    let mut visuals = if pal.dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    visuals.panel_fill = pal.window_bg;
    visuals.window_fill = pal.card_bg;
    visuals.extreme_bg_color = pal.input_bg;
    visuals.faint_bg_color = pal.card_alt_bg;
    visuals.override_text_color = Some(pal.label_primary);
    // Crucial: zero 4-sided strokes on noninteractive widgets so curved frames never show box outlines!
    visuals.widgets.noninteractive.bg_fill = pal.card_bg;
    visuals.widgets.noninteractive.bg_stroke = Stroke::NONE;
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(8);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, pal.label_secondary);

    visuals.widgets.inactive.bg_fill = pal.card_alt_bg;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, pal.border_subtle);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(8);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, pal.label_primary);

    visuals.widgets.hovered.bg_fill = if pal.dark {
        Color32::from_rgb(56, 56, 60)
    } else {
        Color32::from_rgb(232, 232, 237)
    };
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, pal.border_subtle);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(8);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, pal.label_primary);

    visuals.widgets.active.bg_fill = if pal.dark {
        Color32::from_rgb(66, 66, 72)
    } else {
        Color32::from_rgb(220, 220, 226)
    };
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, pal.accent_fill);
    visuals.widgets.active.corner_radius = CornerRadius::same(8);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, pal.label_primary);

    visuals.selection.bg_fill = pal.accent_fill;
    visuals.selection.stroke = Stroke::NONE;
    visuals.hyperlink_color = pal.accent_text;
    visuals.window_shadow = Shadow::NONE;
    visuals.popup_shadow = Shadow {
        offset: [0, 6],
        blur: 18,
        spread: 0,
        color: Color32::from_rgba_unmultiplied(0, 0, 0, if pal.dark { 100 } else { 36 }),
    };
    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = Vec2::new(8.0, 8.0);
    style.spacing.button_padding = Vec2::new(12.0, 6.0);
    style.spacing.slider_width = 190.0;
    style.spacing.interact_size = Vec2::new(36.0, 28.0);
    ctx.set_style(style);

    // Crisp anti-aliased curves on every rounded corner, pill, circle, and icon.
    ctx.tessellation_options_mut(|opts| {
        opts.feathering = true;
        opts.feathering_size_in_pixels = 1.0;
        opts.bezier_tolerance = 0.08;
        opts.round_rects_to_pixels = false;
    });
}

// ---------- Calm Apple-Style Helpers ----------
fn card_frame(pal: Palette) -> egui::Frame {
    egui::Frame::new()
        .fill(pal.card_bg)
        .stroke(Stroke::new(1.0_f32, pal.border_subtle))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(16))
        .shadow(pal.card_shadow)
}

fn sub_card_frame(pal: Palette) -> egui::Frame {
    egui::Frame::new()
        .fill(pal.card_alt_bg)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(12))
}

fn overview_metric(
    ui: &mut egui::Ui,
    icon_action: &Action,
    muted: bool,
    value: &str,
    label: &str,
    tint: Color32,
    pal: Palette,
) {
    ui.horizontal(|ui| {
        let (ir, _) = ui.allocate_exact_size(Vec2::splat(34.0), Sense::hover());
        ui.painter().circle_filled(
            ir.center(),
            17.0,
            Color32::from_rgba_unmultiplied(tint.r(), tint.g(), tint.b(), if pal.dark { 32 } else { 22 }),
        );
        draw_action_icon(ui.painter(), ir.center(), icon_action, muted, tint);
        ui.vertical(|ui| {
            ui.label(semibold_text(value, 16.0, pal.label_primary));
            ui.label(egui::RichText::new(label).size(11.5).color(pal.label_tertiary));
        });
    });
}

fn icon_transport_btn(
    ui: &mut egui::Ui,
    action: &Action,
    primary: bool,
    pal: Palette,
) -> egui::Response {
    let sz = if primary { 40.0 } else { 34.0 };
    let (r, resp) = ui.allocate_exact_size(Vec2::splat(sz), Sense::click());
    let bg = if primary {
        if resp.hovered() {
            lerp_color(pal.accent_fill, Color32::WHITE, 0.12)
        } else {
            pal.accent_fill
        }
    } else if resp.hovered() {
        pal.nav_active_bg
    } else {
        pal.card_alt_bg
    };
    let fg = if primary { Color32::WHITE } else { pal.label_primary };
    ui.painter().circle_filled(r.center(), sz * 0.5, bg);
    if !primary && !pal.dark {
        ui.painter().circle_stroke(r.center(), sz * 0.5, Stroke::new(1.0_f32, pal.border_subtle));
    }
    draw_action_icon(ui.painter(), r.center(), action, false, fg);
    resp
}

fn inset_divider(ui: &mut egui::Ui, pal: Palette, left_inset: f32) {
    let w = ui.available_width();
    let (r, _) = ui.allocate_exact_size(Vec2::new(w, 1.0), Sense::hover());
    ui.painter().line_segment(
        [Pos2::new(r.left() + left_inset, r.center().y), Pos2::new(r.right(), r.center().y)],
        Stroke::new(1.0_f32, pal.separator),
    );
}

fn pill_badge(ui: &mut egui::Ui, text: &str, fg: Color32, bg: Color32) {
    egui::Frame::new()
        .fill(bg)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(99))
        .inner_margin(Margin::symmetric(9, 3))
        .show(ui, |ui| {
            ui.label(semibold_text(text, 11.0, fg));
        });
}

fn keycap(ui: &mut egui::Ui, text: &str, pal: Palette) {
    egui::Frame::new()
        .fill(pal.card_alt_bg)
        .stroke(Stroke::new(1.0_f32, pal.border_subtle))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::symmetric(7, 2))
        .show(ui, |ui| {
            ui.label(semibold_text(text, 11.0, pal.label_primary));
        });
}

/// Silky Apple-style slider with a 4px pill track, accent fill, and soft-shadow elevated white thumb.
fn apple_slider_f32(
    ui: &mut egui::Ui,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    label: &str,
    value_text: &str,
    pal: Palette,
    fill_color: Color32,
) -> bool {
    let mut changed = false;
    if !label.is_empty() {
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(label).size(12.5).color(pal.label_primary));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(semibold_text(value_text, 12.0, pal.label_secondary));
            });
        });
    }
    let w = ui.available_width().max(80.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 24.0), Sense::click_and_drag());
    let min = *range.start();
    let max = *range.end();
    let span = (max - min).max(1e-6);

    if (resp.clicked() || resp.dragged()) && span > 0.0 {
        if let Some(pos) = resp.interact_pointer_pos() {
            let pad = 9.0;
            let t = ((pos.x - (rect.left() + pad)) / (rect.width() - pad * 2.0).max(1.0))
                .clamp(0.0, 1.0);
            let next = min + t * span;
            if (next - *value).abs() > 1e-5 {
                *value = next;
                changed = true;
            }
        }
    }

    let t = ((*value - min) / span).clamp(0.0, 1.0);
    let pad = 9.0;
    let x0 = rect.left() + pad;
    let x1 = rect.right() - pad;
    let cy = rect.center().y;
    let track_h = 4.0;
    let track = Rect::from_min_max(
        Pos2::new(x0, cy - track_h * 0.5),
        Pos2::new(x1, cy + track_h * 0.5),
    );
    let p = ui.painter();
    p.rect_filled(track, CornerRadius::same(2), pal.switch_off);
    let kx = x0 + t * (x1 - x0);
    if kx > x0 + 1.0 {
        let fill_r = Rect::from_min_max(
            Pos2::new(x0, cy - track_h * 0.5),
            Pos2::new(kx, cy + track_h * 0.5),
        );
        p.rect_filled(fill_r, CornerRadius::same(2), fill_color);
    }

    let active = resp.hovered() || resp.dragged();
    let knob_r = if resp.dragged() {
        9.0
    } else if active {
        8.5
    } else {
        7.8
    };
    let kc = Pos2::new(kx, cy);
    if active {
        p.circle_filled(
            kc,
            knob_r + 4.0,
            Color32::from_rgba_unmultiplied(fill_color.r(), fill_color.g(), fill_color.b(), 36),
        );
    }
    p.circle_filled(
        Pos2::new(kc.x, kc.y + 1.0),
        knob_r,
        Color32::from_rgba_unmultiplied(0, 0, 0, if pal.dark { 75 } else { 38 }),
    );
    p.circle_filled(kc, knob_r, Color32::WHITE);
    if !pal.dark {
        p.circle_stroke(kc, knob_r, Stroke::new(0.8_f32, Color32::from_rgba_unmultiplied(0, 0, 0, 22)));
    }
    changed
}

fn apple_slider_i32(
    ui: &mut egui::Ui,
    value: &mut i32,
    range: std::ops::RangeInclusive<i32>,
    label: &str,
    suffix: &str,
    pal: Palette,
    fill_color: Color32,
) -> bool {
    let mut f = *value as f32;
    let txt = format!("{}{}", *value, suffix);
    if apple_slider_f32(
        ui,
        &mut f,
        *range.start() as f32..=*range.end() as f32,
        label,
        &txt,
        pal,
        fill_color,
    ) {
        let next = f.round() as i32;
        if next != *value {
            *value = next;
            return true;
        }
    }
    false
}

/// Apple-style toggle switch with 38x22 visual pill inside a full 44x28 desktop hit rect.
fn toggle_switch(ui: &mut egui::Ui, on: &mut bool, pal: Palette, animations: bool) -> egui::Response {
    let hit_size = Vec2::new(44.0, 28.0);
    let (hit, mut response) = ui.allocate_exact_size(hit_size, Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    let dur = if animations { 0.14 } else { 0.0 };
    let t = ui.ctx().animate_bool_with_time(response.id, *on, dur);
    let track = Rect::from_center_size(hit.center(), Vec2::new(38.0, 22.0));
    let bg = lerp_color(pal.switch_off, pal.success_fill, t);
    let p = ui.painter();
    p.rect_filled(track, CornerRadius::same(11), bg);
    let knob_x = track.left() + 11.0 + t * (track.width() - 22.0);
    let knob_c = Pos2::new(knob_x, track.center().y);
    p.circle_filled(
        Pos2::new(knob_c.x, knob_c.y + 1.0),
        9.0,
        Color32::from_rgba_unmultiplied(0, 0, 0, 32),
    );
    p.circle_filled(knob_c, 9.0, Color32::WHITE);
    response
}

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let mix = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(mix(a.r(), b.r()), mix(a.g(), b.g()), mix(a.b(), b.b()))
}

fn primary_button(ui: &mut egui::Ui, label: &str, pal: Palette) -> egui::Response {
    ui.add(
        egui::Button::new(semibold_text(label, 12.5, Color32::WHITE))
            .fill(pal.accent_fill)
            .stroke(Stroke::NONE)
            .corner_radius(CornerRadius::same(8))
            .min_size(Vec2::new(0.0, 30.0)),
    )
}

fn secondary_button(ui: &mut egui::Ui, label: &str, pal: Palette) -> egui::Response {
    ui.add(
        egui::Button::new(egui::RichText::new(label).size(12.5).color(pal.label_primary))
            .fill(pal.card_alt_bg)
            .stroke(Stroke::new(1.0_f32, pal.border_subtle))
            .corner_radius(CornerRadius::same(8))
            .min_size(Vec2::new(0.0, 30.0)),
    )
}

fn destructive_button(ui: &mut egui::Ui, label: &str, pal: Palette) -> egui::Response {
    ui.add(
        egui::Button::new(semibold_text(label, 12.0, pal.danger_text))
            .fill(Color32::from_rgba_unmultiplied(
                pal.danger_fill.r(),
                pal.danger_fill.g(),
                pal.danger_fill.b(),
                if pal.dark { 36 } else { 22 },
            ))
            .stroke(Stroke::NONE)
            .corner_radius(CornerRadius::same(8))
            .min_size(Vec2::new(56.0, 28.0)),
    )
}

fn draw_brand_logo(p: &egui::Painter, rect: Rect, pal: Palette) {
    let top = if pal.dark {
        Color32::from_rgb(38, 108, 224)
    } else {
        Color32::from_rgb(32, 118, 240)
    };
    p.rect_filled(rect, CornerRadius::same(8), top);
    let pad = rect.shrink(6.5);
    p.rect_stroke(
        pad,
        CornerRadius::same(3),
        Stroke::new(1.3_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 215)),
        StrokeKind::Inside,
    );
    let cx = pad.center().x;
    let cy = pad.center().y;
    let w = pad.width() * 0.34;
    let h = pad.height() * 0.24;
    p.add(Shape::line(
        vec![
            Pos2::new(cx - w, cy + h * 0.35),
            Pos2::new(cx - w * 0.25, cy - h * 0.85),
            Pos2::new(cx + w * 0.25, cy + h * 0.65),
            Pos2::new(cx + w, cy - h * 0.55),
        ],
        Stroke::new(1.6_f32, Color32::WHITE),
    ));
    p.circle_filled(Pos2::new(cx + w, cy - h * 0.55), 2.0, Color32::WHITE);
}

fn draw_nav_icon(p: &egui::Painter, c: Pos2, page: Page, color: Color32) {
    let s = Stroke::new(1.5_f32, color);
    let q = |x: f32, y: f32| Pos2::new(c.x + x, c.y + y);
    match page {
        Page::Overview => {
            for (ox, oy) in [(-3.8, -3.8), (3.8, -3.8), (-3.8, 3.8), (3.8, 3.8)] {
                p.rect_stroke(
                    Rect::from_center_size(q(ox, oy), Vec2::splat(5.2)),
                    CornerRadius::same(1),
                    s,
                    StrokeKind::Inside,
                );
            }
        }
        Page::Zones => {
            p.rect_stroke(
                Rect::from_center_size(c, Vec2::new(14.0, 11.0)),
                CornerRadius::same(2),
                s,
                StrokeKind::Inside,
            );
            p.line_segment([q(-6.5, -1.5), q(6.5, -1.5)], s);
            p.line_segment([q(-3.5, -1.5), q(-3.5, 5.0)], s);
            p.line_segment([q(3.5, -1.5), q(3.5, 5.0)], s);
        }
        Page::Shortcuts => {
            p.rect_stroke(
                Rect::from_center_size(q(0.0, -3.0), Vec2::new(15.0, 6.2)),
                CornerRadius::same(3),
                s,
                StrokeKind::Inside,
            );
            for ox in [-4.5, -1.5, 1.5, 4.5] {
                p.circle_filled(q(ox, -3.0), 1.0, color);
            }
            p.line_segment([q(-4.5, 4.2), q(4.5, 4.2)], s);
        }
        Page::Gestures => {
            p.add(Shape::line(
                vec![q(-5.8, 4.0), q(-1.8, -4.8), q(2.0, 3.0), q(5.8, -2.8)],
                s,
            ));
            p.circle_filled(q(5.8, -2.8), 1.8, color);
        }
        Page::Controls => {
            p.line_segment([q(-6.2, -3.5), q(6.2, -3.5)], s);
            p.circle_filled(q(2.2, -3.5), 2.2, color);
            p.line_segment([q(-6.2, 3.5), q(6.2, 3.5)], s);
            p.circle_filled(q(-2.2, 3.5), 2.2, color);
        }
        Page::Settings => {
            p.circle_stroke(c, 3.0, s);
            p.circle_stroke(c, 6.0, Stroke::new(1.3_f32, color));
        }
    }
}

fn draw_action_icon(p: &egui::Painter, c: Pos2, a: &Action, muted: bool, color: Color32) {
    let s = Stroke::new(1.75_f32, color);
    let q = |x: f32, y: f32| Pos2::new(c.x + x, c.y + y);
    match a {
        Action::Launch { .. } => {
            p.add(Shape::line(vec![q(-6.5, 6.2), q(0.0, -7.0), q(6.5, 6.2)], s));
            p.line_segment([q(-3.6, 1.8), q(3.6, 1.8)], s);
        }
        Action::Pause => {
            p.rect_filled(Rect::from_center_size(q(-3.6, 0.0), Vec2::new(2.8, 13.0)), CornerRadius::same(1), color);
            p.rect_filled(Rect::from_center_size(q(3.6, 0.0), Vec2::new(2.8, 13.0)), CornerRadius::same(1), color);
        }
        Action::Play => {
            p.add(Shape::convex_polygon(
                vec![q(-4.2, -6.0), q(-4.2, 6.0), q(6.0, 0.0)],
                color,
                Stroke::NONE,
            ));
        }
        Action::TogglePlayback => {
            p.add(Shape::convex_polygon(
                vec![q(-6.6, -4.8), q(-6.6, 4.8), q(0.4, 0.0)],
                color,
                Stroke::NONE,
            ));
            p.rect_filled(Rect::from_center_size(q(3.5, 0.0), Vec2::new(2.0, 9.6)), CornerRadius::same(1), color);
            p.rect_filled(Rect::from_center_size(q(6.8, 0.0), Vec2::new(2.0, 9.6)), CornerRadius::same(1), color);
        }
        Action::ToggleMute | Action::Volume(_) | Action::VolumeSet(_) => {
            let is_muted = matches!(a, Action::ToggleMute) && muted;
            p.add(Shape::line(
                vec![
                    q(-7.6, -2.6),
                    q(-4.0, -2.6),
                    q(0.0, -6.4),
                    q(0.0, 6.4),
                    q(-4.0, 2.6),
                    q(-7.6, 2.6),
                    q(-7.6, -2.6),
                ],
                s,
            ));
            if is_muted {
                p.line_segment([q(3.0, -3.2), q(8.0, 3.2)], s);
                p.line_segment([q(8.0, -3.2), q(3.0, 3.2)], s);
            } else {
                p.line_segment([q(3.0, -2.8), q(3.0, 2.8)], s);
                p.line_segment([q(6.0, -4.8), q(6.0, 4.8)], s);
            }
        }
        Action::Brightness(_) | Action::BrightnessSet(_) => {
            p.circle_filled(c, 3.5, color);
            for i in 0..8 {
                let ang = i as f32 * std::f32::consts::FRAC_PI_4;
                p.line_segment(
                    [
                        q(ang.cos() * 5.6, ang.sin() * 5.6),
                        q(ang.cos() * 8.0, ang.sin() * 8.0),
                    ],
                    s,
                );
            }
        }
        Action::Screenshot => {
            p.rect_stroke(
                Rect::from_center_size(q(0.0, 0.6), Vec2::new(16.0, 11.4)),
                CornerRadius::same(2),
                s,
                StrokeKind::Inside,
            );
            p.rect_filled(Rect::from_center_size(q(0.0, -5.8), Vec2::new(5.6, 2.4)), CornerRadius::same(1), color);
            p.circle_stroke(q(0.0, 0.6), 3.1, s);
        }
        Action::Seek(v) => {
            let dir = if *v < 0 { -1.0 } else { 1.0 };
            for off in [-3.2, 3.2] {
                p.add(Shape::convex_polygon(
                    vec![
                        q(off - dir * 2.4, -4.2),
                        q(off - dir * 2.4, 4.2),
                        q(off + dir * 3.2, 0.0),
                    ],
                    color,
                    Stroke::NONE,
                ));
            }
        }
    }
}

fn action_editor(ui: &mut egui::Ui, a: &mut Action, owner_hwnd: isize, pal: Palette) -> bool {
    let mut changed = false;
    let names = [
        "Open app",
        "Pause video",
        "Play",
        "Play / pause",
        "Mute / unmute",
        "Screenshot",
        "Volume up",
        "Volume down",
        "Brightness up",
        "Brightness down",
        "Seek forward",
        "Seek backward",
    ];
    let selected = match a {
        Action::Launch { .. } => 0,
        Action::Pause => 1,
        Action::Play => 2,
        Action::TogglePlayback => 3,
        Action::ToggleMute => 4,
        Action::Screenshot => 5,
        Action::VolumeSet(_) => 6,
        Action::BrightnessSet(_) => 8,
        Action::Volume(v) if *v >= 0 => 6,
        Action::Volume(_) => 7,
        Action::Brightness(v) if *v >= 0 => 8,
        Action::Brightness(_) => 9,
        Action::Seek(v) if *v >= 0 => 10,
        Action::Seek(_) => 11,
    };
    let mut index = selected;
    egui::ComboBox::from_id_salt(ui.next_auto_id())
        .width(170.0)
        .selected_text(names[index])
        .show_ui(ui, |ui| {
            for (i, n) in names.iter().enumerate() {
                ui.selectable_value(&mut index, i, *n);
            }
        });
    if index != selected {
        *a = match index {
            0 => Action::Launch {
                program: String::new(),
                args: vec![],
            },
            1 => Action::Pause,
            2 => Action::Play,
            3 => Action::TogglePlayback,
            4 => Action::ToggleMute,
            5 => Action::Screenshot,
            6 => Action::Volume(4),
            7 => Action::Volume(-4),
            8 => Action::Brightness(5),
            9 => Action::Brightness(-5),
            10 => Action::Seek(10),
            _ => Action::Seek(-10),
        };
        changed = true;
    }
    match a {
        Action::Launch { program, args } => {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let edit = egui::TextEdit::singleline(program)
                    .hint_text("C:\\Path\\To\\App.exe")
                    .desired_width((ui.available_width() - 92.0).max(120.0));
                if ui.add(edit).changed() {
                    changed = true;
                }
                if secondary_button(ui, "Browse…", pal).clicked() {
                    if let Some(picked) = actions::open_exe_dialog(owner_hwnd) {
                        *program = picked;
                        changed = true;
                    }
                }
            });
            ui.add_space(4.0);
            ui.label(egui::RichText::new("Arguments (one per line)").size(11.5).color(pal.label_tertiary));
            let mut text = args.join("\n");
            if ui
                .add(
                    egui::TextEdit::multiline(&mut text)
                        .desired_rows(2)
                        .desired_width(f32::INFINITY)
                        .hint_text("--flag"),
                )
                .changed()
            {
                *args = text
                    .lines()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
                    .collect();
                changed = true;
            }
        }
        Action::Volume(v) => {
            let mut mag = v.abs().clamp(1, 100);
            let sign = if *v < 0 { -1 } else { 1 };
            if apple_slider_i32(ui, &mut mag, 1..=50, "Step", "%", pal, pal.accent_fill) {
                *v = sign * mag;
                changed = true;
            }
        }
        Action::Brightness(v) => {
            let mut mag = v.abs().clamp(1, 100);
            let sign = if *v < 0 { -1 } else { 1 };
            if apple_slider_i32(ui, &mut mag, 1..=50, "Step", "%", pal, pal.bright_fill) {
                *v = sign * mag;
                changed = true;
            }
        }
        Action::Seek(v) => {
            let mut mag = v.abs().clamp(1, 300);
            let sign = if *v < 0 { -1 } else { 1 };
            if apple_slider_i32(ui, &mut mag, 1..=120, "Seconds", " s", pal, pal.seek_fill) {
                *v = sign * mag;
                changed = true;
            }
        }
        _ => {}
    }
    changed
}

// ---------- Trackpad Visualizer (Exact Per-Corner Radii — ZERO Box Bleed!) ----------
impl FluxPadApp {
    fn render_trackpad_canvas(
        &mut self,
        ui: &mut egui::Ui,
        snap: &UiSnapshot,
        height: f32,
        editable: bool,
    ) {
        let pal = self.pal;
        let width = ui.available_width().clamp(260.0, 800.0);
        let sense = if editable {
            Sense::click_and_drag()
        } else {
            Sense::hover()
        };
        let (r, resp) = ui.allocate_exact_size(Vec2::new(width, height), sense);
        let p = ui.painter_at(r);
        let z = self.config.zones;
        let outer_r: u8 = 16;

        let px = |x: f32| r.left() + x * r.width();
        let py = |y: f32| r.top() + y * r.height();
        let sub = |x1: f32, y1: f32, x2: f32, y2: f32| {
            Rect::from_min_max(Pos2::new(px(x1), py(y1)), Pos2::new(px(x2), py(y2)))
        };

        // Base trackpad surface.
        p.rect_filled(r, CornerRadius::same(outer_r), pal.input_bg);

        let active_zone = if snap.alt_held { snap.active_zone } else { None };
        let zone_tint = |base: Color32, is_act: bool| {
            let a = if pal.dark {
                if is_act { 78 } else { 30 }
            } else if is_act {
                58
            } else {
                24
            };
            Color32::from_rgba_unmultiplied(base.r(), base.g(), base.b(), a)
        };

        // Non-overlapping zones with EXACT exterior corner radii so ZERO sharp corners poke outside!
        // Left zone (full height, left exterior corners rounded)
        p.rect_filled(
            sub(0.0, 0.0, z.left, 1.0),
            CornerRadius {
                nw: outer_r,
                sw: outer_r,
                ne: 0,
                se: 0,
            },
            zone_tint(pal.bright_fill, active_zone == Some(Zone::Left)),
        );
        // Right zone (full height, right exterior corners rounded)
        p.rect_filled(
            sub(1.0 - z.right, 0.0, 1.0, 1.0),
            CornerRadius {
                nw: 0,
                sw: 0,
                ne: outer_r,
                se: outer_r,
            },
            zone_tint(pal.accent_fill, active_zone == Some(Zone::Right)),
        );
        // Top zone (between left and right — strictly interior corners)
        p.rect_filled(
            sub(z.left, 0.0, 1.0 - z.right, z.top),
            CornerRadius::ZERO,
            zone_tint(pal.accent_fill, active_zone == Some(Zone::Top)),
        );
        // Bottom zone (between left and right — strictly interior corners)
        p.rect_filled(
            sub(z.left, 1.0 - z.bottom, 1.0 - z.right, 1.0),
            CornerRadius::ZERO,
            zone_tint(pal.seek_fill, active_zone == Some(Zone::Bottom)),
        );

        // Top slot dividers (skip exterior edges, stop cleanly inside top zone).
        for i in 1..4 {
            let xf = i as f32 / 4.0;
            if xf > z.left && xf < 1.0 - z.right {
                let lx = px(xf);
                p.line_segment(
                    [Pos2::new(lx, r.top() + 2.0), Pos2::new(lx, py(z.top))],
                    Stroke::new(1.0_f32, pal.separator),
                );
            }
        }
        // Highlight active top shortcut slot + draw shortcut names.
        for (i, act) in self.config.shortcuts.iter().enumerate() {
            let x0 = (i as f32 / 4.0).max(z.left);
            let x1 = ((i + 1) as f32 / 4.0).min(1.0 - z.right);
            if x1 <= x0 + 0.02 {
                continue;
            }
            let slot_r = sub(x0, 0.0, x1, z.top).shrink(3.0);
            let is_sel = snap.active_slot == Some(i) && active_zone == Some(Zone::Top);
            if is_sel {
                p.rect_filled(
                    slot_r,
                    CornerRadius::same(7),
                    Color32::from_rgba_unmultiplied(
                        pal.accent_fill.r(),
                        pal.accent_fill.g(),
                        pal.accent_fill.b(),
                        if pal.dark { 75 } else { 42 },
                    ),
                );
            }
            if z.top >= 0.11 {
                p.text(
                    slot_r.center(),
                    Align2::CENTER_CENTER,
                    act.short_label(snap.muted),
                    FontId::proportional(11.5),
                    if is_sel {
                        pal.label_primary
                    } else {
                        pal.label_secondary
                    },
                );
            }
        }

        // Zone labels (sentence/title case, verified contrast).
        let center_y = (z.top + (1.0 - z.bottom)) * 0.5;
        if z.bottom >= 0.10 {
            p.text(
                Pos2::new(px(0.5), py(1.0 - z.bottom * 0.5)),
                Align2::CENTER_CENTER,
                format!("Seek  ±{}s / {}s", self.config.seek_first, self.config.seek_repeat),
                FontId::proportional(11.5),
                pal.seek_text,
            );
        }
        if z.left >= 0.09 {
            p.text(
                Pos2::new(px(z.left * 0.5), py(center_y)),
                Align2::CENTER_CENTER,
                "Bright",
                FontId::proportional(11.0),
                pal.bright_text,
            );
        }
        if z.right >= 0.09 {
            p.text(
                Pos2::new(px(1.0 - z.right * 0.5), py(center_y)),
                Align2::CENTER_CENTER,
                "Vol",
                FontId::proportional(11.0),
                pal.accent_text,
            );
        }
        p.text(
            Pos2::new(px(0.5), py(center_y)),
            Align2::CENTER_CENTER,
            if snap.alt_held && snap.shift_held {
                "Draw custom gesture"
            } else if snap.alt_held {
                "Alt active"
            } else {
                "Centre · normal cursor"
            },
            FontId::proportional(12.0),
            if snap.alt_held {
                pal.accent_text
            } else {
                pal.label_tertiary
            },
        );

        // Inset boundary divider lines (terminate cleanly inside rounded bezel!).
        let inset = outer_r as f32 * 0.45;
        let edge_lines = [
            (Pos2::new(px(z.left), r.top() + inset), Pos2::new(px(z.left), r.bottom() - inset), pal.bright_fill),
            (Pos2::new(px(1.0 - z.right), r.top() + inset), Pos2::new(px(1.0 - z.right), r.bottom() - inset), pal.accent_fill),
            (Pos2::new(px(z.left), py(z.top)), Pos2::new(px(1.0 - z.right), py(z.top)), pal.accent_fill),
            (Pos2::new(px(z.left), py(1.0 - z.bottom)), Pos2::new(px(1.0 - z.right), py(1.0 - z.bottom)), pal.seek_fill),
        ];
        for (i, (a, b, col)) in edge_lines.iter().enumerate() {
            let active = editable && (self.drag_edge == Some(i) || self.hover_edge == Some(i));
            p.line_segment(
                [*a, *b],
                Stroke::new(
                    if active { 2.4_f32 } else { 1.1_f32 },
                    if active {
                        *col
                    } else {
                        Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), if pal.dark { 105 } else { 125 })
                    },
                ),
            );
            if editable {
                let mid = Pos2::new((a.x + b.x) * 0.5, (a.y + b.y) * 0.5);
                let handle = if i < 2 {
                    Rect::from_center_size(mid, Vec2::new(5.0, 24.0))
                } else {
                    Rect::from_center_size(mid, Vec2::new(24.0, 5.0))
                };
                p.rect_filled(
                    handle,
                    CornerRadius::same(3),
                    if active {
                        *col
                    } else {
                        Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 185)
                    },
                );
            }
        }

        // Live finger trail.
        if snap.live_trail.len() >= 2 {
            let pts: Vec<Pos2> = snap
                .live_trail
                .iter()
                .map(|pt| Pos2::new(px(pt.x), py(pt.y)))
                .collect();
            p.add(Shape::line(
                pts,
                Stroke::new(
                    2.4_f32,
                    if snap.alt_held {
                        Color32::from_rgba_unmultiplied(
                            pal.accent_fill.r(),
                            pal.accent_fill.g(),
                            pal.accent_fill.b(),
                            185,
                        )
                    } else {
                        Color32::from_rgba_unmultiplied(
                            pal.label_tertiary.r(),
                            pal.label_tertiary.g(),
                            pal.label_tertiary.b(),
                            110,
                        )
                    },
                ),
            ));
        }

        // Live finger contact halo.
        if let Some(pt) = snap.live_point {
            let pos = Pos2::new(px(pt.x), py(pt.y));
            let dot_col = if snap.alt_held {
                pal.accent_fill
            } else {
                pal.label_secondary
            };
            p.circle_filled(
                pos,
                11.0,
                Color32::from_rgba_unmultiplied(dot_col.r(), dot_col.g(), dot_col.b(), 46),
            );
            p.circle_filled(pos, 5.0, dot_col);
            p.circle_stroke(pos, 5.0, Stroke::new(1.5_f32, Color32::WHITE));
        }

        // Crisp rounded outer bezel stroke painted last so everything stays flush inside!
        p.rect_stroke(
            r,
            CornerRadius::same(outer_r),
            Stroke::new(
                if snap.alt_held { 1.6_f32 } else { 1.0_f32 },
                if snap.alt_held {
                    pal.accent_fill
                } else {
                    pal.border_subtle
                },
            ),
            StrokeKind::Inside,
        );

        // Handle drag interactions (±14 px = 28 px hit target).
        if editable {
            self.hover_edge = None;
            if let Some(pos) = resp.hover_pos() {
                let d = [
                    (pos.x - px(z.left)).abs(),
                    (pos.x - px(1.0 - z.right)).abs(),
                    (pos.y - py(z.top)).abs(),
                    (pos.y - py(1.0 - z.bottom)).abs(),
                ];
                if let Some((i, &dist)) = d.iter().enumerate().min_by(|a, b| a.1.total_cmp(b.1)) {
                    if dist < 14.0 {
                        self.hover_edge = Some(i);
                        ui.ctx().set_cursor_icon(if i < 2 {
                            egui::CursorIcon::ResizeHorizontal
                        } else {
                            egui::CursorIcon::ResizeVertical
                        });
                    }
                }
            }
            if resp.drag_started() {
                if let Some(pos) = resp.interact_pointer_pos() {
                    let d = [
                        (pos.x - px(z.left)).abs(),
                        (pos.x - px(1.0 - z.right)).abs(),
                        (pos.y - py(z.top)).abs(),
                        (pos.y - py(1.0 - z.bottom)).abs(),
                    ];
                    self.drag_edge = d
                        .iter()
                        .enumerate()
                        .min_by(|a, b| a.1.total_cmp(b.1))
                        .map(|(i, _)| i);
                }
            }
            if resp.dragged() {
                if let (Some(i), Some(pos)) = (self.drag_edge, resp.interact_pointer_pos()) {
                    let nx = ((pos.x - r.left()) / r.width()).clamp(0.02, 0.80);
                    let ny = ((pos.y - r.top()) / r.height()).clamp(0.02, 0.80);
                    let mut next = self.config.zones;
                    match i {
                        0 => next.left = nx.min(0.92 - next.right),
                        1 => next.right = (1.0 - nx).min(0.92 - next.left),
                        2 => next.top = ny.min(0.92 - next.bottom),
                        _ => next.bottom = (1.0 - ny).min(0.92 - next.top),
                    }
                    if next.valid() {
                        self.config.zones = next;
                        self.mark_dirty();
                    }
                }
            }
            if resp.drag_stopped() {
                self.drag_edge = None;
            }
        }
    }

    // ---------- Pages ----------
    fn page_overview(&mut self, ui: &mut egui::Ui, snap: &UiSnapshot) {
        let pal = self.pal;
        // Clean 3-column horizontal status strip inside the grouped card.
        card_frame(pal).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(semibold_text("Enable FluxPad gestures", 14.0, pal.label_primary));
                    ui.label(
                        egui::RichText::new("Hold Alt on your trackpad to trigger shortcuts, brightness, volume, or seek.")
                            .size(12.0)
                            .color(pal.label_secondary),
                    );
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if toggle_switch(ui, &mut self.config.enabled, pal, self.prefs.animations).changed() {
                        self.mark_dirty();
                    }
                });
            });
            ui.add_space(8.0);
            inset_divider(ui, pal, 0.0);
            ui.add_space(10.0);
            ui.columns(4, |cols| {
                let vol_val = snap
                    .volume
                    .map(|v| format!("{:.0}%", v * 100.0))
                    .unwrap_or_else(|| "—".into());
                let vol_sub = if snap.muted == Some(true) {
                    "Muted"
                } else {
                    "System volume"
                };
                overview_metric(
                    &mut cols[0],
                    &Action::ToggleMute,
                    snap.muted == Some(true),
                    &vol_val,
                    vol_sub,
                    if snap.muted == Some(true) {
                        pal.danger_text
                    } else {
                        pal.accent_text
                    },
                    pal,
                );

                let br_val = snap
                    .brightness
                    .map(|v| format!("{:.0}%", v * 100.0))
                    .unwrap_or_else(|| "—".into());
                let br_sub = if snap.brightness_ready {
                    "Screen brightness"
                } else {
                    "Warming up…"
                };
                overview_metric(
                    &mut cols[1],
                    &Action::Brightness(1),
                    false,
                    &br_val,
                    br_sub,
                    pal.bright_text,
                    pal,
                );

                let eng_val = if snap.alt_held {
                    "Alt held"
                } else if snap.raw_ok {
                    "Awake"
                } else {
                    "Offline"
                };
                let eng_sub = if snap.hook_ok {
                    "Instant hook ready"
                } else {
                    "Raw input engine"
                };
                overview_metric(
                    &mut cols[2],
                    &Action::TogglePlayback,
                    false,
                    eng_val,
                    eng_sub,
                    if snap.alt_held {
                        pal.accent_text
                    } else if snap.raw_ok {
                        pal.success_text
                    } else {
                        pal.danger_text
                    },
                    pal,
                );

                overview_metric(
                    &mut cols[3],
                    &Action::Screenshot,
                    false,
                    &format!("{}", self.config.gestures.len()),
                    "Custom gestures",
                    pal.seek_text,
                    pal,
                );
            });
        });

        ui.add_space(14.0);

        // Hero Live Trackpad Surface card.
        card_frame(pal).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(semibold_text("Live trackpad surface", 14.0, pal.label_primary));
                    ui.label(
                        egui::RichText::new("Shows your finger in real time. Drag boundaries on Trackpad zones.")
                            .size(12.0)
                            .color(pal.label_secondary),
                    );
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if secondary_button(ui, "Edit zones", pal).clicked() {
                        self.page = Page::Zones;
                    }
                });
            });
            ui.add_space(10.0);
            self.render_trackpad_canvas(ui, snap, 226.0, false);
        });

        ui.add_space(14.0);

        ui.columns(2, |cols| {
            card_frame(pal).show(&mut cols[0], |ui| {
                ui.set_min_height(186.0);
                ui.label(semibold_text("Quick guide", 14.0, pal.label_primary));
                ui.add_space(8.0);
                let items = [
                    ("Alt + Top", "Slide and lift for shortcuts"),
                    ("Alt + Left", "Swipe vertically for brightness"),
                    ("Alt + Right", "Swipe vertically for volume"),
                    ("Alt + Bottom", "Push left or right to seek"),
                    ("Alt + Shift", "Draw a custom gesture"),
                ];
                for (i, (keys, desc)) in items.iter().enumerate() {
                    if i > 0 {
                        inset_divider(ui, pal, 0.0);
                        ui.add_space(3.0);
                    }
                    ui.horizontal(|ui| {
                        keycap(ui, keys, pal);
                        ui.label(egui::RichText::new(*desc).size(12.0).color(pal.label_secondary));
                    });
                    ui.add_space(3.0);
                }
            });

            card_frame(pal).show(&mut cols[1], |ui| {
                ui.set_min_height(186.0);
                ui.horizontal(|ui| {
                    ui.label(semibold_text("Recent activity", 14.0, pal.label_primary));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(format!("{} events", snap.packets))
                                .size(11.0)
                                .color(pal.label_tertiary),
                        );
                    });
                });
                ui.add_space(8.0);
                if snap.log.is_empty() {
                    ui.label(
                        egui::RichText::new("No actions triggered yet. Hold Alt and slide on any zone.")
                            .size(12.0)
                            .color(pal.label_tertiary),
                    );
                } else {
                    for (i, entry) in snap.log.iter().take(5).enumerate() {
                        if i > 0 {
                            inset_divider(ui, pal, 0.0);
                            ui.add_space(3.0);
                        }
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(&entry.time)
                                    .size(11.0)
                                    .color(pal.label_tertiary),
                            );
                            ui.label(
                                egui::RichText::new(&entry.message)
                                    .size(12.0)
                                    .color(if entry.ok { pal.label_primary } else { pal.danger_text }),
                            );
                        });
                        ui.add_space(3.0);
                    }
                }
            });
        });
    }

    fn page_zones(&mut self, ui: &mut egui::Ui, snap: &UiSnapshot) {
        let pal = self.pal;
        card_frame(pal).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(semibold_text("Interactive zone map", 14.0, pal.label_primary));
                    ui.label(
                        egui::RichText::new("Drag the handles on each seam or set exact percentages below.")
                            .size(12.0)
                            .color(pal.label_secondary),
                    );
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if secondary_button(ui, "Reset zones", pal).clicked() {
                        self.config.zones = Zones::default();
                        self.mark_dirty();
                    }
                });
            });
            ui.add_space(10.0);
            self.render_trackpad_canvas(ui, snap, 268.0, true);
        });

        ui.add_space(14.0);

        ui.columns(2, |cols| {
            card_frame(pal).show(&mut cols[0], |ui| {
                ui.set_min_height(196.0);
                ui.label(semibold_text("Zone sizes", 14.0, pal.label_primary));
                ui.add_space(8.0);
                let max_l = ((0.92 - self.config.zones.right) * 100.0).max(2.0);
                let max_r = ((0.92 - self.config.zones.left) * 100.0).max(2.0);
                let max_t = ((0.92 - self.config.zones.bottom) * 100.0).max(2.0);
                let max_b = ((0.92 - self.config.zones.top) * 100.0).max(2.0);

                let mut l = self.config.zones.left * 100.0;
                let lt = format!("{l:.0}%");
                if apple_slider_f32(ui, &mut l, 2.0..=max_l, "Left · Brightness", &lt, pal, pal.bright_fill) {
                    self.config.zones.left = l / 100.0;
                    self.mark_dirty();
                }
                let mut r = self.config.zones.right * 100.0;
                let rt = format!("{r:.0}%");
                if apple_slider_f32(ui, &mut r, 2.0..=max_r, "Right · Volume", &rt, pal, pal.accent_fill) {
                    self.config.zones.right = r / 100.0;
                    self.mark_dirty();
                }
                let mut t = self.config.zones.top * 100.0;
                let tt = format!("{t:.0}%");
                if apple_slider_f32(ui, &mut t, 2.0..=max_t, "Top · Shortcuts", &tt, pal, pal.accent_fill) {
                    self.config.zones.top = t / 100.0;
                    self.mark_dirty();
                }
                let mut b = self.config.zones.bottom * 100.0;
                let bt = format!("{b:.0}%");
                if apple_slider_f32(ui, &mut b, 2.0..=max_b, "Bottom · Seek", &bt, pal, pal.seek_fill) {
                    self.config.zones.bottom = b / 100.0;
                    self.mark_dirty();
                }
            });

            card_frame(pal).show(&mut cols[1], |ui| {
                ui.set_min_height(196.0);
                ui.label(semibold_text("Feel and response", 14.0, pal.label_primary));
                ui.add_space(8.0);
                let mut d = self.config.dwell_ms as i32;
                if apple_slider_i32(ui, &mut d, 0..=250, "Activation delay", " ms", pal, pal.accent_fill) {
                    self.config.dwell_ms = d as u64;
                    self.mark_dirty();
                }
                let mut sm = self.config.smoothing;
                let smt = format!("{:.0}%", sm * 100.0);
                if apple_slider_f32(ui, &mut sm, 0.05..=1.0, "Responsiveness", &smt, pal, pal.accent_fill) {
                    self.config.smoothing = sm;
                    self.mark_dirty();
                }
                let mut mv = self.config.movement;
                let mvt = format!("{mv:.2}");
                if apple_slider_f32(ui, &mut mv, 0.01..=0.20, "Seek deadzone", &mvt, pal, pal.seek_fill) {
                    self.config.movement = mv;
                    self.mark_dirty();
                }
                let mut ns = self.config.noise;
                let nst = format!("{ns:.4}");
                if apple_slider_f32(ui, &mut ns, 0.0001..=0.02, "Noise margin", &nst, pal, pal.accent_fill) {
                    self.config.noise = ns;
                    self.mark_dirty();
                }
            });
        });

        ui.add_space(14.0);

        ui.columns(2, |cols| {
            card_frame(pal).show(&mut cols[0], |ui| {
                ui.set_min_height(166.0);
                ui.label(semibold_text("Seek timing", 14.0, pal.label_primary));
                ui.add_space(8.0);
                if apple_slider_i32(ui, &mut self.config.seek_first, 1..=60, "Initial jump", " s", pal, pal.seek_fill) {
                    self.mark_dirty();
                }
                if apple_slider_i32(ui, &mut self.config.seek_repeat, 1..=60, "Repeat step", " s", pal, pal.seek_fill) {
                    self.mark_dirty();
                }
                let mut iv = self.config.seek_interval_ms as i32;
                if apple_slider_i32(ui, &mut iv, 100..=3000, "Repeat interval", " ms", pal, pal.seek_fill) {
                    self.config.seek_interval_ms = iv as u64;
                    self.mark_dirty();
                }
            });

            card_frame(pal).show(&mut cols[1], |ui| {
                ui.set_min_height(166.0);
                ui.horizontal(|ui| {
                    ui.label(semibold_text("Hardware bounds", 14.0, pal.label_primary));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if toggle_switch(ui, &mut self.config.auto_bounds, pal, self.prefs.animations).changed() {
                            self.mark_dirty();
                        }
                        ui.label(egui::RichText::new("Auto").size(12.0).color(pal.label_secondary));
                    });
                });
                ui.add_space(6.0);
                if let Some(name) = &snap.active_device_label {
                    ui.label(egui::RichText::new(name).size(11.5).color(pal.label_secondary));
                }
                if self.config.auto_bounds {
                    if let Some(b) = snap.device_bounds {
                        ui.label(
                            egui::RichText::new(format!(
                                "Auto-calibrated: X {}..{}  ·  Y {}..{}",
                                b.x_min, b.x_max, b.y_min, b.y_max
                            ))
                            .size(11.5)
                            .color(pal.success_text),
                        );
                    } else {
                        ui.label(
                            egui::RichText::new("Waiting for a Windows Precision Touchpad…")
                                .size(11.5)
                                .color(pal.bright_text),
                        );
                    }
                    ui.label(
                        egui::RichText::new("Switches automatically between built-in and external trackpads.")
                            .size(11.0)
                            .color(pal.label_tertiary),
                    );
                } else {
                    let old = (self.config.x_min, self.config.x_max, self.config.y_min, self.config.y_max);
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("X:").color(pal.label_secondary));
                        ui.add(egui::DragValue::new(&mut self.config.x_min).speed(10));
                        ui.label(egui::RichText::new("to").color(pal.label_tertiary));
                        ui.add(egui::DragValue::new(&mut self.config.x_max).speed(10));
                    });
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("Y:").color(pal.label_secondary));
                        ui.add(egui::DragValue::new(&mut self.config.y_min).speed(10));
                        ui.label(egui::RichText::new("to").color(pal.label_tertiary));
                        ui.add(egui::DragValue::new(&mut self.config.y_max).speed(10));
                    });
                    if old != (self.config.x_min, self.config.x_max, self.config.y_min, self.config.y_max) {
                        self.mark_dirty();
                    }
                    if let Some(b) = snap.device_bounds {
                        if secondary_button(ui, "Use device range", pal).clicked() {
                            self.config.x_min = b.x_min;
                            self.config.x_max = b.x_max;
                            self.config.y_min = b.y_min;
                            self.config.y_max = b.y_max;
                            self.mark_dirty();
                        }
                    }
                }
                ui.add_space(6.0);
                if let Some((rx, ry)) = snap.last_raw {
                    ui.label(
                        egui::RichText::new(format!("Last raw contact: X={rx}, Y={ry}"))
                            .size(11.5)
                            .color(pal.accent_text),
                    );
                } else {
                    ui.label(
                        egui::RichText::new("Touch your trackpad to inspect raw coordinates.")
                            .size(11.5)
                            .color(pal.label_tertiary),
                    );
                }
            });
        });
    }

    fn page_shortcuts(&mut self, ui: &mut egui::Ui, snap: &UiSnapshot) {
        let pal = self.pal;
        card_frame(pal).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(semibold_text("Top glass dock preview", 14.0, pal.label_primary));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if primary_button(ui, "Preview on screen", pal).clicked() {
                        let _ = self.engine.cmd_tx.send(EngineCmd::PreviewOverlay(OverlayKind::TopDock));
                    }
                });
            });
            ui.add_space(10.0);
            let w = ui.available_width().min(560.0);
            let (dock_rect, _) = ui.allocate_exact_size(Vec2::new(w, 76.0), Sense::hover());
            let p = ui.painter_at(dock_rect);
            p.rect_filled(dock_rect, CornerRadius::same(22), pal.card_alt_bg);
            p.rect_stroke(dock_rect, CornerRadius::same(22), Stroke::new(1.0_f32, pal.border_subtle), StrokeKind::Inside);
            let slot_w = (dock_rect.width() - 12.0) / 4.0;
            for (i, a) in self.config.shortcuts.iter().enumerate() {
                let sr = Rect::from_min_size(
                    Pos2::new(dock_rect.left() + 6.0 + i as f32 * slot_w, dock_rect.top() + 6.0),
                    Vec2::new(slot_w, dock_rect.height() - 12.0),
                );
                let is_hi = snap.active_slot.unwrap_or(1) == i;
                if is_hi {
                    // Concentric inner radius: 22 - 6 = 16
                    p.rect_filled(sr, CornerRadius::same(16), pal.card_bg);
                    p.rect_stroke(sr, CornerRadius::same(16), Stroke::new(1.0_f32, pal.border_subtle), StrokeKind::Inside);
                }
                let icon_col = if is_hi { pal.accent_text } else { pal.label_secondary };
                let text_col = if is_hi { pal.label_primary } else { pal.label_secondary };
                draw_action_icon(&p, Pos2::new(sr.center().x, sr.top() + 23.0), a, snap.muted == Some(true), icon_col);
                p.text(
                    Pos2::new(sr.center().x, sr.bottom() - 10.0),
                    Align2::CENTER_BOTTOM,
                    a.short_label(snap.muted),
                    FontId::proportional(11.5),
                    text_col,
                );
            }
        });

        ui.add_space(14.0);

        // Clean 2x2 shortcut card grid — all 4 visible alongside dock preview!
        for row in 0..2 {
            ui.columns(2, |cols| {
                for col_i in 0..2 {
                    let i = row * 2 + col_i;
                    cols[col_i].push_id(("shortcut_slot", i), |ui| {
                        card_frame(pal).show(ui, |ui| {
                            ui.set_min_height(132.0);
                            let preview_act = self.config.shortcuts[i].clone();
                            ui.horizontal(|ui| {
                                let (ir, _) = ui.allocate_exact_size(Vec2::splat(34.0), Sense::hover());
                                ui.painter().rect_filled(ir, CornerRadius::same(9), pal.card_alt_bg);
                                draw_action_icon(ui.painter(), ir.center(), &preview_act, snap.muted == Some(true), pal.accent_text);
                                ui.vertical(|ui| {
                                    ui.label(semibold_text(format!("Slot {}", i + 1), 11.5, pal.label_tertiary));
                                    ui.label(semibold_text(preview_act.short_label(snap.muted), 13.5, pal.label_primary));
                                });
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if secondary_button(ui, "Test", pal).clicked() {
                                        self.send_action(preview_act.clone());
                                    }
                                });
                            });
                            ui.add_space(8.0);
                            let mut changed = false;
                            if let Some(a) = self.config.shortcuts.get_mut(i) {
                                changed = action_editor(ui, a, self.root_hwnd, pal);
                            }
                            if changed {
                                self.mark_dirty();
                            }
                        });
                    });
                }
            });
            if row == 0 {
                ui.add_space(12.0);
            }
        }
    }

    fn page_gestures(&mut self, ui: &mut egui::Ui, snap: &UiSnapshot) {
        let pal = self.pal;
        ui.columns(2, |cols| {
            card_frame(pal).show(&mut cols[0], |ui| {
                ui.label(semibold_text("Record new gesture", 14.0, pal.label_primary));
                ui.label(egui::RichText::new("Hold Alt + Shift, draw on your trackpad, and lift 8 times.").size(12.0).color(pal.label_secondary));
                ui.add_space(10.0);

                ui.label(egui::RichText::new("Name").size(11.5).color(pal.label_secondary));
                ui.add(egui::TextEdit::singleline(&mut self.gesture_name).desired_width(f32::INFINITY));
                ui.add_space(6.0);
                ui.label(egui::RichText::new("Action").size(11.5).color(pal.label_secondary));
                action_editor(ui, &mut self.gesture_action, self.root_hwnd, pal);
                ui.add_space(10.0);

                let w = ui.available_width();
                let (pad_r, _) = ui.allocate_exact_size(Vec2::new(w, 172.0), Sense::hover());
                let paint = ui.painter_at(pad_r);
                paint.rect_filled(pad_r, CornerRadius::same(14), pal.input_bg);
                paint.rect_stroke(
                    pad_r,
                    CornerRadius::same(14),
                    Stroke::new(if snap.training { 1.4_f32 } else { 1.0_f32 }, if snap.training { pal.accent_fill } else { pal.border_subtle }),
                    StrokeKind::Inside,
                );

                // Subtle 3x3 reference dots
                let dot_c = Color32::from_rgba_unmultiplied(pal.label_tertiary.r(), pal.label_tertiary.g(), pal.label_tertiary.b(), 65);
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
                    draw_norm(s, Color32::from_rgba_unmultiplied(pal.accent_fill.r(), pal.accent_fill.g(), pal.accent_fill.b(), a), 1.6_f32);
                }
                if !snap.drawing.is_empty() {
                    draw_norm(&snap.drawing, pal.accent_fill, 2.6_f32);
                } else if snap.samples.is_empty() {
                    paint.text(
                        pad_r.center(),
                        Align2::CENTER_CENTER,
                        if snap.training { "Hold Alt + Shift and draw…" } else { "Stroke preview" },
                        FontId::proportional(12.0),
                        pal.label_tertiary,
                    );
                }

                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    for i in 0..8 {
                        let done = i < snap.samples.len();
                        let (pr, _) = ui.allocate_exact_size(Vec2::new(18.0, 6.0), Sense::hover());
                        ui.painter().rect_filled(pr, CornerRadius::same(3), if done { pal.accent_fill } else { pal.switch_off });
                    }
                    ui.label(semibold_text(format!("{}/8", snap.samples.len()), 11.5, pal.label_secondary));
                });

                ui.add_space(10.0);
                if snap.training {
                    if secondary_button(ui, "Cancel training", pal).clicked() {
                        let _ = self.engine.cmd_tx.send(EngineCmd::CancelTraining);
                    }
                } else if primary_button(ui, "Record 8 samples", pal).clicked() {
                    let name = if self.gesture_name.trim().is_empty() {
                        "Custom".into()
                    } else {
                        self.gesture_name.trim().to_string()
                    };
                    let _ = self.engine.cmd_tx.send(EngineCmd::StartTraining {
                        name,
                        action: self.gesture_action.clone(),
                    });
                }
            });

            card_frame(pal).show(&mut cols[1], |ui| {
                ui.horizontal(|ui| {
                    ui.label(semibold_text("Saved gestures", 14.0, pal.label_primary));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        pill_badge(ui, &format!("{}", self.config.gestures.len()), pal.label_secondary, pal.card_alt_bg);
                    });
                });
                ui.add_space(8.0);
                if self.config.gestures.is_empty() {
                    ui.label(egui::RichText::new("No custom gestures yet. Record your first stroke on the left.").size(12.0).color(pal.label_tertiary));
                }
                let mut remove = None;
                let mut test_act = None;
                let mut changed = false;
                for (i, g) in self.config.gestures.iter_mut().enumerate() {
                    ui.push_id(("saved_g", i), |ui| {
                        sub_card_frame(pal).show(ui, |ui| {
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
                                    if ui.add(egui::TextEdit::singleline(&mut g.name).desired_width(130.0)).changed() {
                                        changed = true;
                                    }
                                    ui.label(egui::RichText::new(g.action.label()).size(11.5).color(pal.label_tertiary));
                                });
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if destructive_button(ui, "Delete", pal).clicked() {
                                        remove = Some(i);
                                    }
                                    if ui.add(
                                        egui::Button::new(egui::RichText::new("Test").size(12.0).color(pal.label_primary))
                                            .fill(pal.card_bg)
                                            .stroke(Stroke::new(1.0_f32, pal.border_subtle))
                                            .corner_radius(CornerRadius::same(8))
                                            .min_size(Vec2::new(56.0, 28.0)),
                                    ).clicked() {
                                        test_act = Some(g.action.clone());
                                    }
                                });
                            });
                            let tol_txt = format!("{:.2}", g.tolerance);
                            if apple_slider_f32(
                                ui,
                                &mut g.tolerance,
                                0.08..=0.55,
                                "Match tolerance",
                                &tol_txt,
                                pal,
                                pal.accent_fill,
                            ) {
                                changed = true;
                            }
                            egui::CollapsingHeader::new(egui::RichText::new("Edit action").size(11.5).color(pal.label_secondary)).show(ui, |ui| {
                                if action_editor(ui, &mut g.action, self.root_hwnd, pal) {
                                    changed = true;
                                }
                            });
                        });
                        ui.add_space(8.0);
                    });
                }
                if let Some(i) = remove {
                    self.config.gestures.remove(i);
                    changed = true;
                }
                if let Some(a) = test_act {
                    self.send_action(a);
                }
                if changed {
                    self.mark_dirty();
                }
            });
        });
    }

    fn page_controls(&mut self, ui: &mut egui::Ui, snap: &UiSnapshot) {
        let pal = self.pal;
        ui.columns(2, |cols| {
            card_frame(pal).show(&mut cols[0], |ui| {
                ui.set_min_height(136.0);
                ui.horizontal(|ui| {
                    ui.label(semibold_text("Volume", 14.0, pal.label_primary));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let m = snap.muted == Some(true);
                        let lbl = if m { "Muted".to_string() } else { format!("{}%", self.vol_slider) };
                        pill_badge(ui, &lbl, if m { pal.danger_text } else { pal.accent_text }, pal.card_alt_bg);
                    });
                });
                ui.add_space(10.0);
                let vol_col = if snap.muted == Some(true) { pal.danger_fill } else { pal.accent_fill };
                if apple_slider_i32(ui, &mut self.vol_slider, 0..=100, "", "%", pal, vol_col) {
                    self.send_action(Action::VolumeSet(self.vol_slider));
                }
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if secondary_button(ui, &format!("−{}%", self.config.volume_step), pal).clicked() {
                        self.send_action(Action::Volume(-self.config.volume_step));
                    }
                    if secondary_button(ui, &format!("+{}%", self.config.volume_step), pal).clicked() {
                        self.send_action(Action::Volume(self.config.volume_step));
                    }
                    if primary_button(ui, if snap.muted == Some(true) { "Unmute" } else { "Mute" }, pal).clicked() {
                        self.send_action(Action::ToggleMute);
                    }
                });
            });

            card_frame(pal).show(&mut cols[1], |ui| {
                ui.set_min_height(136.0);
                ui.horizontal(|ui| {
                    ui.label(semibold_text("Brightness", 14.0, pal.label_primary));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        pill_badge(ui, &format!("{}%", self.bright_slider), pal.bright_text, pal.card_alt_bg);
                    });
                });
                ui.add_space(10.0);
                if apple_slider_i32(ui, &mut self.bright_slider, 0..=100, "", "%", pal, pal.bright_fill) {
                    self.send_action(Action::BrightnessSet(self.bright_slider));
                }
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if secondary_button(ui, &format!("−{}%", self.config.brightness_step), pal).clicked() {
                        self.send_action(Action::Brightness(-self.config.brightness_step));
                    }
                    if secondary_button(ui, &format!("+{}%", self.config.brightness_step), pal).clicked() {
                        self.send_action(Action::Brightness(self.config.brightness_step));
                    }
                });
            });
        });

        ui.add_space(14.0);

        ui.columns(2, |cols| {
            card_frame(pal).show(&mut cols[0], |ui| {
                ui.set_min_height(126.0);
                ui.label(semibold_text("Media playback", 14.0, pal.label_primary));
                ui.label(egui::RichText::new("Controls the active Windows media session.").size(12.0).color(pal.label_secondary));
                ui.add_space(10.0);
                // Clean Apple Music-style vector transport buttons.
                ui.horizontal(|ui| {
                    if icon_transport_btn(ui, &Action::Seek(-self.config.forward_seconds), false, pal).clicked() {
                        self.send_action(Action::Seek(-self.config.forward_seconds));
                    }
                    if icon_transport_btn(ui, &Action::Play, false, pal).clicked() {
                        self.send_action(Action::Play);
                    }
                    if icon_transport_btn(ui, &Action::TogglePlayback, true, pal).clicked() {
                        self.send_action(Action::TogglePlayback);
                    }
                    if icon_transport_btn(ui, &Action::Pause, false, pal).clicked() {
                        self.send_action(Action::Pause);
                    }
                    if icon_transport_btn(ui, &Action::Seek(self.config.forward_seconds), false, pal).clicked() {
                        self.send_action(Action::Seek(self.config.forward_seconds));
                    }
                });
            });

            card_frame(pal).show(&mut cols[1], |ui| {
                ui.set_min_height(126.0);
                ui.label(semibold_text("Screenshots", 14.0, pal.label_primary));
                ui.label(egui::RichText::new("Saved as PNG files in Pictures\\FluxPad.").size(12.0).color(pal.label_secondary));
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if primary_button(ui, "Take screenshot", pal).clicked() {
                        self.send_action(Action::Screenshot);
                    }
                    if secondary_button(ui, "Open folder", pal).clicked() {
                        if let Ok(dir) = screenshots_dir() {
                            actions::open_path_in_explorer(&dir);
                        }
                    }
                });
            });
        });

        ui.add_space(14.0);

        card_frame(pal).show(ui, |ui| {
            ui.label(semibold_text("Button step sizes", 14.0, pal.label_primary));
            ui.add_space(8.0);
            if apple_slider_i32(ui, &mut self.config.volume_step, 1..=25, "Volume step", "%", pal, pal.accent_fill) {
                self.mark_dirty();
            }
            if apple_slider_i32(ui, &mut self.config.brightness_step, 1..=25, "Brightness step", "%", pal, pal.bright_fill) {
                self.mark_dirty();
            }
            if apple_slider_i32(ui, &mut self.config.forward_seconds, 1..=120, "Seek jump", " s", pal, pal.seek_fill) {
                self.mark_dirty();
            }
        });
    }

    fn page_settings(&mut self, ui: &mut egui::Ui, snap: &UiSnapshot) {
        let pal = self.pal;
        ui.columns(2, |cols| {
            card_frame(pal).show(&mut cols[0], |ui| {
                ui.set_min_height(216.0);
                ui.label(semibold_text("Liquid Glass overlay", 14.0, pal.label_primary));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("Show floating overlay").size(13.0).color(pal.label_primary));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if toggle_switch(ui, &mut self.config.overlay_enabled, pal, self.prefs.animations).changed() {
                            self.mark_dirty();
                        }
                    });
                });
                ui.add_space(2.0);
                inset_divider(ui, pal, 0.0);
                ui.add_space(2.0);
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("Action confirmation toasts").size(13.0).color(pal.label_primary));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if toggle_switch(ui, &mut self.config.toast_enabled, pal, self.prefs.animations).changed() {
                            self.mark_dirty();
                        }
                    });
                });
                ui.add_space(8.0);
                let mut op = self.config.overlay_opacity * 100.0;
                let opt = format!("{op:.0}%");
                if apple_slider_f32(ui, &mut op, 50.0..=100.0, "Glass density", &opt, pal, pal.accent_fill) {
                    self.config.overlay_opacity = op / 100.0;
                    self.mark_dirty();
                }
                ui.add_space(8.0);
                ui.label(egui::RichText::new("Preview surfaces").size(11.5).color(pal.label_tertiary));
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    for (lbl, kind) in [
                        ("Top dock", OverlayKind::TopDock),
                        ("Brightness", OverlayKind::Brightness),
                        ("Volume", OverlayKind::Volume),
                        ("Seek", OverlayKind::Seek),
                        ("Toast", OverlayKind::Toast),
                    ] {
                        if secondary_button(ui, lbl, pal).clicked() {
                            let _ = self.engine.cmd_tx.send(EngineCmd::PreviewOverlay(kind));
                        }
                    }
                });
            });

            card_frame(pal).show(&mut cols[1], |ui| {
                ui.set_min_height(216.0);
                ui.label(semibold_text("Startup and window", 14.0, pal.label_primary));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("Start FluxPad with Windows").size(13.0).color(pal.label_primary));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if toggle_switch(ui, &mut self.startup, pal, self.prefs.animations).changed() {
                            if let Err(e) = crate::startup::set(self.startup) {
                                self.local_message = Some((e, false, Instant::now()));
                                self.startup = crate::startup::enabled();
                            } else {
                                self.local_message = Some((
                                    if self.startup {
                                        "Startup enabled".into()
                                    } else {
                                        "Startup removed".into()
                                    },
                                    true,
                                    Instant::now(),
                                ));
                            }
                        }
                    });
                });
                ui.add_space(4.0);
                inset_divider(ui, pal, 0.0);
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("Close button behavior").size(13.0).color(pal.label_primary));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        pill_badge(ui, "Minimize to tray", pal.label_secondary, pal.card_alt_bg);
                    });
                });
                ui.add_space(8.0);
                ui.label(
                    egui::RichText::new("Clicking Close keeps FluxPad running silently in the system tray. Right-click the tray icon and choose Exit FluxPad to quit.")
                        .size(12.0)
                        .color(pal.label_secondary),
                );
                ui.add_space(10.0);
                ui.horizontal_wrapped(|ui| {
                    if secondary_button(ui, "Open settings folder", pal).clicked() {
                        actions::open_path_in_explorer(&settings_dir());
                    }
                    if ui
                        .add_enabled(
                            input::tray_ready(),
                            egui::Button::new(egui::RichText::new("Hide to tray").size(12.5).color(pal.label_primary))
                                .fill(pal.card_alt_bg)
                                .stroke(Stroke::new(1.0_f32, pal.border_subtle))
                                .corner_radius(CornerRadius::same(8))
                                .min_size(Vec2::new(0.0, 30.0)),
                        )
                        .clicked()
                    {
                        self.set_visible(ui.ctx(), false);
                    }
                });
            });
        });

        ui.add_space(14.0);

        card_frame(pal).show(ui, |ui| {
            ui.label(semibold_text("Backend diagnostics", 14.0, pal.label_primary));
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                pill_badge(
                    ui,
                    if snap.raw_ok { "Raw input: Active" } else { "Raw input: Error" },
                    if snap.raw_ok { pal.success_text } else { pal.danger_text },
                    pal.card_alt_bg,
                );
                pill_badge(
                    ui,
                    if snap.hook_ok { "Alt watcher: Hook" } else { "Alt watcher: Fallback" },
                    if snap.hook_ok { pal.accent_text } else { pal.bright_text },
                    pal.card_alt_bg,
                );
                pill_badge(
                    ui,
                    if snap.brightness_ready { "Brightness bridge: Ready" } else { "Brightness bridge: Starting" },
                    if snap.brightness_ready { pal.success_text } else { pal.bright_text },
                    pal.card_alt_bg,
                );
                pill_badge(ui, &format!("Events: {}", snap.packets), pal.label_secondary, pal.card_alt_bg);
            });
            ui.add_space(10.0);
            ui.label(semibold_text("Connected touchpads and digitizers", 12.5, pal.label_primary));
            ui.add_space(4.0);
            let has_supported = snap.devices.iter().any(|d| d.supported);
            if !has_supported {
                sub_card_frame(pal).show(ui, |ui| {
                    ui.label(semibold_text("No Windows Precision Touchpad detected", 12.0, pal.bright_text));
                    ui.label(
                        egui::RichText::new(
                            "Ensure your built-in or external trackpad uses a Precision Touchpad driver (Windows Settings → Bluetooth & devices → Touchpad). Legacy mouse-only Synaptics/ELAN/ALPS drivers do not expose raw multi-touch coordinates.",
                        )
                        .size(11.5)
                        .color(pal.label_secondary),
                    );
                });
                ui.add_space(6.0);
            }
            for dev in &snap.devices {
                sub_card_frame(pal).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(semibold_text(&dev.label, 12.5, pal.label_primary));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            pill_badge(
                                ui,
                                if dev.supported { &dev.mode } else { "Skipped" },
                                if dev.supported { pal.success_text } else { pal.label_tertiary },
                                pal.card_bg,
                            );
                        });
                    });
                    let mut details = Vec::new();
                    if let Some(b) = dev.bounds {
                        details.push(format!("X {}..{} · Y {}..{}", b.x_min, b.x_max, b.y_min, b.y_max));
                    }
                    if let Some((w, h)) = dev.physical_mm {
                        details.push(format!("{w:.0}×{h:.0} mm"));
                    }
                    if !dev.report_ids.is_empty() {
                        details.push(format!("Reports {:?}", dev.report_ids));
                    }
                    if !dev.supported {
                        details.push(dev.note.clone());
                    }
                    if !details.is_empty() {
                        ui.label(
                            egui::RichText::new(details.join("  ·  "))
                                .size(11.0)
                                .color(pal.label_secondary),
                        );
                    }
                });
                ui.add_space(4.0);
            }
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                if secondary_button(ui, "Rescan devices", pal).clicked() {
                    let _ = self.engine.cmd_tx.send(EngineCmd::RestartInput);
                }
                if secondary_button(ui, "Copy diagnostics", pal).clicked() {
                    let report = input::format_diagnostics(&snap.devices, snap.raw_ok, snap.hook_ok);
                    input::copy_to_clipboard(&report);
                    self.local_message = Some(("Copied device diagnostics to clipboard.".into(), true, Instant::now()));
                }
                if primary_button(ui, "Save settings", pal).clicked() {
                    self.save_now();
                }
                if secondary_button(ui, "Reset defaults", pal).clicked() {
                    self.config = Config::default();
                    self.mark_dirty();
                    self.save_now();
                }
            });
            ui.add_space(6.0);
            ui.label(
                egui::RichText::new(format!("Config file: {}", settings_path().display()))
                    .size(11.0)
                    .color(pal.label_tertiary),
            );
        });
    }
}

impl eframe::App for FluxPadApp {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        input::set_context(ctx.clone());
        self.sync_system_theme(ctx, false);

        if input::take_exit() {
            self.quitting = true;
            if self.dirty {
                self.save_now();
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }

        // Intercept the window Close (X) button and hide to system tray instead of exiting!
        if ctx.input(|i| i.viewport().close_requested()) && !self.quitting && input::tray_ready() {
            if self.dirty {
                self.save_now();
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.set_visible(ctx, false);
            return;
        }

        if self.first_frame {
            self.first_frame = false;
            if std::env::args().any(|a| a == "--tray") && input::tray_ready() {
                self.set_visible(ctx, false);
                return;
            }
        }

        if input::take_show() {
            self.set_visible(ctx, true);
        }

        if ctx.input(|i| i.viewport().minimized.unwrap_or(false)) && input::tray_ready() && self.ui_visible {
            self.set_visible(ctx, false);
            return;
        }

        let (snap, newly_trained) = {
            let mut s = self.engine.snapshot.lock().unwrap();
            let tpl = s.trained_gesture.take();
            (s.clone(), tpl)
        };

        if let Some(tpl) = newly_trained {
            self.config.gestures.push(tpl);
            self.save_now();
        }

        if let Some(v) = snap.volume {
            self.vol_slider = (v * 100.0).round() as i32;
        }
        if let Some(b) = snap.brightness {
            self.bright_slider = (b * 100.0).round() as i32;
        }
        if !self.levels_seeded && snap.volume.is_some() && snap.brightness.is_some() {
            self.levels_seeded = true;
        }

        if self.dirty && self.last_save.elapsed() > Duration::from_millis(450) {
            self.save_now();
        }

        if !self.ui_visible {
            return;
        }

        let pal = self.pal;

        // --- Sidebar (zero 4-sided stroke; single trailing hairline only!) ---
        egui::SidePanel::left("fluxpad_sidebar")
            .resizable(false)
            .exact_width(218.0)
            .frame(
                egui::Frame::new()
                    .fill(pal.sidebar_bg)
                    .stroke(Stroke::NONE)
                    .inner_margin(Margin::symmetric(12, 16)),
            )
            .show(ctx, |ui| {
                // Single subtle trailing divider on sidebar right edge.
                let pr = ui.max_rect();
                ui.painter().line_segment(
                    [
                        Pos2::new(pr.right() + 12.0, pr.top() - 16.0),
                        Pos2::new(pr.right() + 12.0, pr.bottom() + 16.0),
                    ],
                    Stroke::new(1.0_f32, pal.border_subtle),
                );

                // Clean monochrome brand mark + FluxPad title (no version pill).
                ui.horizontal(|ui| {
                    ui.add_space(4.0);
                    let (logo_r, _) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::hover());
                    draw_brand_logo(ui.painter(), logo_r, pal);
                    ui.add_space(2.0);
                    ui.label(semibold_text("FluxPad", 16.0, pal.label_primary));
                });

                ui.add_space(18.0);

                for page in Page::ALL {
                    let active = self.page == page;
                    let (row_r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 36.0), Sense::click());
                    let fill = if active {
                        pal.nav_active_bg
                    } else if resp.hovered() {
                        pal.nav_hover_bg
                    } else {
                        Color32::TRANSPARENT
                    };
                    ui.painter().rect_filled(row_r, CornerRadius::same(8), fill);
                    let icon_col = if active { pal.accent_text } else { pal.label_secondary };
                    draw_nav_icon(ui.painter(), Pos2::new(row_r.left() + 18.0, row_r.center().y), page, icon_col);
                    ui.painter().text(
                        Pos2::new(row_r.left() + 36.0, row_r.center().y),
                        Align2::LEFT_CENTER,
                        page.label(),
                        FontId::new(
                            13.0,
                            if active {
                                FontFamily::Name("semibold".into())
                            } else {
                                FontFamily::Proportional
                            },
                        ),
                        if active { pal.label_primary } else { pal.label_secondary },
                    );
                    if resp.clicked() {
                        self.page = page;
                    }
                    ui.add_space(2.0);
                }

                // Compact non-critical status chip at bottom.
                ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| {
                    sub_card_frame(pal).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let dot_c = if !self.config.enabled {
                                pal.bright_fill
                            } else if snap.alt_held {
                                pal.accent_fill
                            } else if snap.raw_ok {
                                pal.success_fill
                            } else {
                                pal.danger_fill
                            };
                            let (dr, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                            ui.painter().circle_filled(dr.center(), 4.0, dot_c);
                            let label = if !self.config.enabled {
                                "Paused"
                            } else if snap.alt_held {
                                "Alt held"
                            } else if snap.raw_ok {
                                "Ready"
                            } else {
                                "Unavailable"
                            };
                            ui.label(semibold_text(label, 12.0, pal.label_primary));
                        });
                    });
                });
            });

        // --- Header (zero 4-sided stroke; no toggle switch or bottom bar!) ---
        egui::TopBottomPanel::top("fluxpad_header")
            .exact_height(64.0)
            .frame(
                egui::Frame::new()
                    .fill(pal.window_bg)
                    .stroke(Stroke::NONE)
                    .inner_margin(Margin::symmetric(24, 10)),
            )
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.vertical(|ui| {
                        ui.label(semibold_text(self.page.label(), 21.0, pal.label_primary));
                        ui.label(
                            egui::RichText::new(self.page.subtitle())
                                .size(12.0)
                                .color(pal.label_secondary),
                        );
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .add_enabled(
                                input::tray_ready(),
                                egui::Button::new(
                                    egui::RichText::new("Hide to tray")
                                        .size(12.5)
                                        .color(pal.label_primary),
                                )
                                .fill(pal.card_bg)
                                .stroke(Stroke::new(1.0_f32, pal.border_subtle))
                                .corner_radius(CornerRadius::same(8))
                                .min_size(Vec2::new(0.0, 30.0)),
                            )
                            .clicked()
                        {
                            self.set_visible(ctx, false);
                        }
                        if self.dirty {
                            pill_badge(ui, "Saving…", pal.label_tertiary, pal.card_alt_bg);
                        } else if self
                            .saved_flash
                            .is_some_and(|t| t.elapsed() < Duration::from_secs(3))
                        {
                            pill_badge(ui, "Saved", pal.success_text, pal.card_alt_bg);
                        }
                    });
                });
            });

        // --- Main Content (no bottom status bar; inline error banner only when needed) ---
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(pal.window_bg).inner_margin(Margin::symmetric(24, 14)))
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    // Show transient error / action message inline at top of content.
                    let active_err = self
                        .local_message
                        .as_ref()
                        .filter(|(_, _, t)| t.elapsed() < Duration::from_secs(5))
                        .map(|(m, ok, _)| (m.clone(), *ok))
                        .or_else(|| {
                            if !snap.status_ok {
                                Some((snap.status.clone(), false))
                            } else {
                                None
                            }
                        });
                    if let Some((msg, ok)) = active_err {
                        egui::Frame::new()
                            .fill(if ok {
                                pal.card_alt_bg
                            } else {
                                Color32::from_rgba_unmultiplied(
                                    pal.danger_fill.r(),
                                    pal.danger_fill.g(),
                                    pal.danger_fill.b(),
                                    if pal.dark { 36 } else { 22 },
                                )
                            })
                            .stroke(Stroke::NONE)
                            .corner_radius(CornerRadius::same(10))
                            .inner_margin(Margin::symmetric(14, 9))
                            .show(ui, |ui| {
                                ui.label(
                                    semibold_text(
                                        &msg,
                                        12.5,
                                        if ok { pal.label_primary } else { pal.danger_text },
                                    ),
                                );
                            });
                        ui.add_space(12.0);
                    }

                    match self.page {
                        Page::Overview => self.page_overview(ui, &snap),
                        Page::Zones => self.page_zones(ui, &snap),
                        Page::Shortcuts => self.page_shortcuts(ui, &snap),
                        Page::Gestures => self.page_gestures(ui, &snap),
                        Page::Controls => self.page_controls(ui, &snap),
                        Page::Settings => self.page_settings(ui, &snap),
                    }
                    ui.add_space(18.0);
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

pub fn run() {
    let prefs = win_theme::read_system_prefs();
    let options = eframe::NativeOptions {
        multisampling: 4,
        viewport: egui::ViewportBuilder::default()
            .with_title("FluxPad")
            .with_inner_size([1020.0, 700.0])
            .with_min_inner_size([760.0, 520.0])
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
                }
            }
            install_windows_fonts(&cc.egui_ctx);
            apply_visuals(&cc.egui_ctx, Palette::from_dark(prefs.dark));
            Ok(Box::new(FluxPadApp::new(root_hwnd, prefs)))
        }),
    );
}
