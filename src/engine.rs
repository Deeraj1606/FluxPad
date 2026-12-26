//! Dedicated always-awake backend gesture engine thread.
//! Completely decoupled from the egui/OpenGL UI thread so gestures, Alt detection,
//! seek repeat, brightness, volume, and the floating glass overlay work with <1ms
//! responsiveness even when FluxPad is minimized or hidden in the system tray.

use crate::{
    actions::{self, ActionOutcome},
    core::*,
    input::{self, Contact, DeviceBounds, DeviceSummary, RawEvent},
    overlay::{self, OverlayContent},
};
use std::{
    collections::{HashMap, VecDeque},
    sync::{mpsc, Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

#[derive(Clone, Debug)]
pub struct LogEntry {
    pub time: String,
    pub message: String,
    pub ok: bool,
}

#[derive(Clone, Debug)]
pub struct UiSnapshot {
    pub status: String,
    pub status_ok: bool,
    pub alt_held: bool,
    pub shift_held: bool,
    pub active_zone: Option<Zone>,
    pub active_slot: Option<usize>,
    pub live_point: Option<Point>,
    pub live_trail: Vec<Point>,
    pub last_raw: Option<(i32, i32)>,
    pub device_bounds: Option<DeviceBounds>,
    pub active_device_label: Option<String>,
    pub devices: Vec<DeviceSummary>,
    pub packets: u64,
    pub volume: Option<f32>,
    pub muted: Option<bool>,
    pub brightness: Option<f32>,
    pub training: bool,
    pub samples: Vec<Vec<Point>>,
    pub drawing: Vec<Point>,
    pub raw_ok: bool,
    pub hook_ok: bool,
    pub brightness_ready: bool,
    pub log: VecDeque<LogEntry>,
    pub trained_gesture: Option<Template>,
}

impl Default for UiSnapshot {
    fn default() -> Self {
        Self {
            status: "Engine awake · waiting for Alt".into(),
            status_ok: true,
            alt_held: false,
            shift_held: false,
            active_zone: None,
            active_slot: None,
            live_point: None,
            live_trail: Vec::new(),
            last_raw: None,
            device_bounds: None,
            active_device_label: None,
            devices: Vec::new(),
            packets: 0,
            volume: None,
            muted: None,
            brightness: None,
            training: false,
            samples: Vec::new(),
            drawing: Vec::new(),
            raw_ok: false,
            hook_ok: false,
            brightness_ready: false,
            log: VecDeque::new(),
            trained_gesture: None,
        }
    }
}

pub enum EngineCmd {
    UpdateConfig(Config),
    Execute(Action),
    StartTraining { name: String, action: Action },
    CancelTraining,
    PreviewOverlay(OverlayKind),
    RestartInput,
    SetUiVisible(bool),
}

#[derive(Clone, Copy, Debug)]
pub enum OverlayKind {
    TopDock,
    Brightness,
    Volume,
    Seek,
    Toast,
}

enum FastJob {
    Action(Action),
}

enum BrightnessJob {
    Set(i32),
    Delta(i32),
}

struct Track {
    id: u32,
    zone: Zone,
    start: Point,
    filtered: Point,
    selected: usize,
    began: Instant,
    last: Instant,
    raw: Point,
    speed: f32,
    dwelled: bool,
    seek_dir: i32,
    seek_total: i32,
    next_seek: Option<Instant>,
    last_level: Option<i32>,
}

pub struct EngineHandle {
    pub cmd_tx: mpsc::Sender<EngineCmd>,
    pub snapshot: Arc<Mutex<UiSnapshot>>,
}

impl EngineHandle {
    pub fn start(initial_config: Config) -> Self {
        overlay::init();
        let snapshot = Arc::new(Mutex::new(UiSnapshot::default()));
        let (cmd_tx, cmd_rx) = mpsc::channel::<EngineCmd>();
        let (outcome_tx, outcome_rx) = mpsc::channel::<ActionOutcome>();

        // --- Lane 1: Fast action worker (Audio, Media, Launch) with persistent COM ---
        let (fast_tx, fast_rx) = mpsc::sync_channel::<FastJob>(64);
        let fast_out = outcome_tx.clone();
        thread::Builder::new()
            .name("fluxpad-fast-actions".into())
            .spawn(move || {
                // Seed initial audio state immediately.
                if let Ok((vol, muted)) = actions::query_audio_state() {
                    let _ = fast_out.send(ActionOutcome {
                        message: String::new(),
                        ok: true,
                        volume: Some(vol),
                        muted: Some(muted),
                        brightness: None,
                        toast: false,
                    });
                }
                let mut pending: Option<FastJob> = None;
                loop {
                    let job = match pending.take().or_else(|| fast_rx.recv().ok()) {
                        Some(j) => j,
                        None => break,
                    };
                    let FastJob::Action(mut act) = job;
                    // Coalesce rapid volume adjustments so swiping stays instantaneous.
                    if matches!(act, Action::Volume(_) | Action::VolumeSet(_)) {
                        while let Ok(next_job) = fast_rx.try_recv() {
                            let FastJob::Action(next) = next_job;
                            match (&mut act, &next) {
                                (Action::VolumeSet(a), Action::VolumeSet(b)) => *a = *b,
                                (Action::Volume(a), Action::Volume(b))
                                    if a.signum() == b.signum() =>
                                {
                                    *a = (*a + *b).clamp(-100, 100);
                                }
                                _ => {
                                    pending = Some(FastJob::Action(next));
                                    break;
                                }
                            }
                        }
                    }
                    let out = actions::execute_fast(act);
                    let _ = fast_out.send(out);
                }
            })
            .ok();

        // --- Lane 2: Dedicated pre-warmed brightness worker (latest-value coalesced) ---
        let (bright_tx, bright_rx) = mpsc::channel::<BrightnessJob>();
        let bright_out = outcome_tx.clone();
        let bright_snap = snapshot.clone();
        thread::Builder::new()
            .name("fluxpad-brightness".into())
            .spawn(move || {
                // Silently pre-warm PowerShell CIM bridge in background on startup
                // so the very first brightness swipe is instant!
                if let Ok(pct) = crate::brightness::warm() {
                    {
                        let mut s = bright_snap.lock().unwrap();
                        s.brightness = Some((pct as f32 / 100.0).clamp(0.0, 1.0));
                        s.brightness_ready = true;
                    }
                    input::wake_ui();
                }
                loop {
                    let mut job = match bright_rx.recv() {
                        Ok(j) => j,
                        Err(_) => break,
                    };
                    // Always collapse queued brightness requests to the latest intent.
                    while let Ok(next) = bright_rx.try_recv() {
                        match (&mut job, next) {
                            (_, BrightnessJob::Set(v)) => job = BrightnessJob::Set(v),
                            (BrightnessJob::Delta(a), BrightnessJob::Delta(b)) => {
                                *a = (*a + b).clamp(-100, 100);
                            }
                            (BrightnessJob::Set(a), BrightnessJob::Delta(b)) => {
                                *a = (*a + b).clamp(0, 100);
                            }
                        }
                    }
                    let out = match job {
                        BrightnessJob::Set(v) => actions::execute_brightness(None, Some(v)),
                        BrightnessJob::Delta(d) => actions::execute_brightness(Some(d), None),
                    };
                    if out.brightness.is_some() {
                        bright_snap.lock().unwrap().brightness_ready = true;
                    }
                    let _ = bright_out.send(out);
                }
            })
            .ok();

        // --- Start Raw Input + Low-level Alt Watcher thread ---
        let raw_rx = match input::start() {
            Ok(rx) => Some(rx),
            Err(e) => {
                let mut s = snapshot.lock().unwrap();
                s.status = e;
                s.status_ok = false;
                None
            }
        };

        // --- Always-awake dedicated Gesture Engine thread ---
        let eng_snap = snapshot.clone();
        thread::Builder::new()
            .name("fluxpad-engine".into())
            .spawn(move || {
                let mut eng = Engine {
                    cfg: initial_config,
                    snap: eng_snap,
                    fast_tx,
                    bright_tx,
                    outcome_tx,
                    track: None,
                    blocked: false,
                    custom_down: false,
                    drawing: Vec::new(),
                    live_trail: Vec::new(),
                    training: false,
                    train_name: "Star".into(),
                    train_action: Action::Screenshot,
                    samples: Vec::new(),
                    alt: false,
                    shift: false,
                    ui_visible: true,
                    overlay_showing_gesture: false,
                    last_level: None,
                    muted: None,
                    device_bounds_map: HashMap::new(),
                    active_device_id: None,
                };

                {
                    let mut s = eng.snap.lock().unwrap();
                    s.raw_ok = input::raw_active();
                    s.hook_ok = input::hook_active();
                }

                // Event pump merges Raw Input events, UI commands, and Action outcomes with 0% idle CPU.
                let (ev_tx, ev_rx) = mpsc::channel::<UnifiedEvent>();

                if let Some(rx) = raw_rx {
                    let tx = ev_tx.clone();
                    thread::Builder::new()
                        .name("fluxpad-raw-relay".into())
                        .spawn(move || {
                            while let Ok(ev) = rx.recv() {
                                if tx.send(UnifiedEvent::Raw(ev)).is_err() {
                                    break;
                                }
                            }
                        })
                        .ok();
                }
                {
                    let tx = ev_tx.clone();
                    thread::Builder::new()
                        .name("fluxpad-cmd-relay".into())
                        .spawn(move || {
                            while let Ok(c) = cmd_rx.recv() {
                                if tx.send(UnifiedEvent::Cmd(c)).is_err() {
                                    break;
                                }
                            }
                        })
                        .ok();
                }
                {
                    let tx = ev_tx.clone();
                    thread::Builder::new()
                        .name("fluxpad-out-relay".into())
                        .spawn(move || {
                            while let Ok(o) = outcome_rx.recv() {
                                if tx.send(UnifiedEvent::Outcome(o)).is_err() {
                                    break;
                                }
                            }
                        })
                        .ok();
                }

                loop {
                    let timeout = eng.next_deadline();
                    let event = match timeout {
                        Some(dur) => match ev_rx.recv_timeout(dur) {
                            Ok(e) => Some(e),
                            Err(mpsc::RecvTimeoutError::Timeout) => None,
                            Err(mpsc::RecvTimeoutError::Disconnected) => break,
                        },
                        None => match ev_rx.recv() {
                            Ok(e) => Some(e),
                            Err(_) => break,
                        },
                    };

                    if let Some(ev) = event {
                        match ev {
                            UnifiedEvent::Raw(r) => eng.handle_raw(r),
                            UnifiedEvent::Cmd(c) => eng.handle_cmd(c),
                            UnifiedEvent::Outcome(o) => eng.handle_outcome(o),
                        }
                        // Drain any burst of queued events before evaluating timers.
                        while let Ok(more) = ev_rx.try_recv() {
                            match more {
                                UnifiedEvent::Raw(r) => eng.handle_raw(r),
                                UnifiedEvent::Cmd(c) => eng.handle_cmd(c),
                                UnifiedEvent::Outcome(o) => eng.handle_outcome(o),
                            }
                        }
                    }

                    eng.tick_timers();
                }
            })
            .ok();

        Self { cmd_tx, snapshot }
    }
}

enum UnifiedEvent {
    Raw(RawEvent),
    Cmd(EngineCmd),
    Outcome(ActionOutcome),
}

struct Engine {
    cfg: Config,
    snap: Arc<Mutex<UiSnapshot>>,
    fast_tx: mpsc::SyncSender<FastJob>,
    bright_tx: mpsc::Sender<BrightnessJob>,
    outcome_tx: mpsc::Sender<ActionOutcome>,
    track: Option<Track>,
    blocked: bool,
    custom_down: bool,
    drawing: Vec<Point>,
    live_trail: Vec<Point>,
    training: bool,
    train_name: String,
    train_action: Action,
    samples: Vec<Vec<Point>>,
    alt: bool,
    shift: bool,
    ui_visible: bool,
    overlay_showing_gesture: bool,
    last_level: Option<(bool, f32)>,
    muted: Option<bool>,
    device_bounds_map: HashMap<u64, DeviceBounds>,
    active_device_id: Option<u64>,
}

impl Engine {
    fn next_deadline(&self) -> Option<Duration> {
        let now = Instant::now();
        let mut earliest: Option<Instant> = None;
        if let Some(t) = &self.track {
            if !t.dwelled && self.cfg.enabled && self.alt {
                let target = t.began + Duration::from_millis(self.cfg.dwell_ms);
                earliest = Some(target);
            }
            if let Some(ns) = t.next_seek {
                earliest = Some(match earliest {
                    Some(e) => e.min(ns),
                    None => ns,
                });
            }
        }
        earliest.map(|t| t.saturating_duration_since(now))
    }

    fn dispatch(&mut self, action: Action) {
        match action {
            Action::Brightness(d) => {
                let _ = self.bright_tx.send(BrightnessJob::Delta(d));
            }
            Action::BrightnessSet(v) => {
                let _ = self.bright_tx.send(BrightnessJob::Set(v));
            }
            Action::Screenshot => {
                let tx = self.outcome_tx.clone();
                thread::Builder::new()
                    .name("fluxpad-screenshot".into())
                    .spawn(move || {
                        let out = actions::capture_screenshot();
                        let _ = tx.send(out);
                    })
                    .ok();
            }
            other => {
                let _ = self.fast_tx.try_send(FastJob::Action(other));
            }
        }
    }

    fn push_log(&mut self, msg: String, ok: bool) {
        let mut s = self.snap.lock().unwrap();
        s.status = msg.clone();
        s.status_ok = ok;
        s.log.push_front(LogEntry {
            time: actions::local_hms(),
            message: msg,
            ok,
        });
        while s.log.len() > 14 {
            s.log.pop_back();
        }
    }

    fn wake_if_visible(&self) {
        if self.ui_visible {
            input::wake_ui();
        }
    }

    fn handle_cmd(&mut self, cmd: EngineCmd) {
        match cmd {
            EngineCmd::UpdateConfig(mut c) => {
                c.sanitize();
                let was_enabled = self.cfg.enabled;
                self.cfg = c;
                if was_enabled && !self.cfg.enabled {
                    self.cancel();
                    overlay::hide();
                }
            }
            EngineCmd::Execute(a) => self.dispatch(a),
            EngineCmd::StartTraining { name, action } => {
                self.training = true;
                self.train_name = name;
                self.train_action = action;
                self.samples.clear();
                self.drawing.clear();
                self.custom_down = false;
                {
                    let mut s = self.snap.lock().unwrap();
                    s.training = true;
                    s.samples.clear();
                    s.drawing.clear();
                    s.status = "Hold Alt + Shift and draw sample 1/8".into();
                    s.status_ok = true;
                }
                self.wake_if_visible();
            }
            EngineCmd::CancelTraining => {
                self.training = false;
                self.samples.clear();
                self.drawing.clear();
                self.custom_down = false;
                {
                    let mut s = self.snap.lock().unwrap();
                    s.training = false;
                    s.samples.clear();
                    s.drawing.clear();
                    s.status = "Training cancelled".into();
                    s.status_ok = true;
                }
                overlay::hide();
                self.wake_if_visible();
            }
            EngineCmd::PreviewOverlay(kind) => {
                let shortcuts = self.cfg.shortcuts_array();
                let op = self.cfg.overlay_opacity;
                match kind {
                    OverlayKind::TopDock => overlay::show(
                        OverlayContent::TopDock {
                            selected: 1,
                            shortcuts,
                            muted: self.muted,
                        },
                        op,
                        true,
                        Some(Duration::from_millis(2000)),
                    ),
                    OverlayKind::Brightness => {
                        let v = self
                            .last_level
                            .filter(|(b, _)| *b)
                            .map(|(_, v)| v)
                            .unwrap_or(0.68);
                        overlay::show(
                            OverlayContent::Level {
                                brightness: true,
                                value: v,
                                muted: false,
                            },
                            op,
                            true,
                            Some(Duration::from_millis(1800)),
                        );
                    }
                    OverlayKind::Volume => {
                        let v = self
                            .last_level
                            .filter(|(b, _)| !*b)
                            .map(|(_, v)| v)
                            .unwrap_or(0.54);
                        overlay::show(
                            OverlayContent::Level {
                                brightness: false,
                                value: v,
                                muted: self.muted == Some(true),
                            },
                            op,
                            true,
                            Some(Duration::from_millis(1800)),
                        );
                    }
                    OverlayKind::Seek => overlay::show(
                        OverlayContent::Seek {
                            direction: 1,
                            total_seconds: self.cfg.seek_first,
                        },
                        op,
                        true,
                        Some(Duration::from_millis(1600)),
                    ),
                    OverlayKind::Toast => overlay::show(
                        OverlayContent::Toast {
                            text: "FluxPad glass overlay active".into(),
                            is_error: false,
                        },
                        op,
                        true,
                        Some(Duration::from_millis(1800)),
                    ),
                }
            }
            EngineCmd::RestartInput => {
                input::request_reregister();
                self.push_log("Re-registered Raw Input listener".into(), true);
                self.wake_if_visible();
            }
            EngineCmd::SetUiVisible(vis) => {
                self.ui_visible = vis;
            }
        }
    }

    fn handle_outcome(&mut self, out: ActionOutcome) {
        {
            let mut s = self.snap.lock().unwrap();
            if let Some(v) = out.volume {
                s.volume = Some(v);
                self.last_level = Some((false, v));
            }
            if let Some(m) = out.muted {
                s.muted = Some(m);
                self.muted = Some(m);
            }
            if let Some(b) = out.brightness {
                s.brightness = Some(b);
                self.last_level = Some((true, b));
            }
            s.raw_ok = input::raw_active();
            s.hook_ok = input::hook_active();
        }
        if !out.message.is_empty() {
            self.push_log(out.message.clone(), out.ok);
            if out.toast && self.cfg.toast_enabled && self.cfg.overlay_enabled {
                overlay::show(
                    OverlayContent::Toast {
                        text: out.message,
                        is_error: !out.ok,
                    },
                    self.cfg.overlay_opacity,
                    true,
                    Some(Duration::from_millis(if out.ok { 1350 } else { 2200 })),
                );
            }
        }
        self.wake_if_visible();
    }

    fn handle_raw(&mut self, ev: RawEvent) {
        match ev {
            RawEvent::Reset => {
                self.cancel();
                self.alt = input::held(0x12);
                self.shift = input::held(0x10);
                {
                    let mut s = self.snap.lock().unwrap();
                    s.raw_ok = input::raw_active();
                    s.hook_ok = input::hook_active();
                    s.alt_held = self.alt;
                    s.shift_held = self.shift;
                    s.live_point = None;
                    s.live_trail.clear();
                    s.active_zone = None;
                    s.active_slot = None;
                }
                self.live_trail.clear();
                overlay::hide();
                self.wake_if_visible();
            }
            RawEvent::DevicesChanged(list) => {
                let first_supported = list.iter().find(|d| d.supported);
                let first_bounds = first_supported.and_then(|d| d.bounds);
                let first_label = first_supported.map(|d| d.label.clone());
                for d in &list {
                    if d.supported {
                        if let Some(b) = d.bounds {
                            self.device_bounds_map.entry(d.id).or_insert(b);
                        }
                    }
                }
                let mut s = self.snap.lock().unwrap();
                s.devices = list;
                if s.device_bounds.is_none() {
                    s.device_bounds = first_bounds;
                }
                if s.active_device_label.is_none() {
                    s.active_device_label = first_label;
                }
                s.raw_ok = input::raw_active();
                s.hook_ok = input::hook_active();
                drop(s);
                self.wake_if_visible();
            }
            RawEvent::DeviceBounds { device_id, bounds } => {
                if bounds.valid() {
                    self.device_bounds_map.insert(device_id, bounds);
                }
                let mut s = self.snap.lock().unwrap();
                if s.device_bounds.is_none() || self.active_device_id == Some(device_id) {
                    s.device_bounds = Some(bounds);
                }
                drop(s);
                self.wake_if_visible();
            }
            RawEvent::Modifier { alt, shift, esc } => {
                let changed = alt != self.alt || shift != self.shift;
                self.alt = alt;
                self.shift = shift;
                if esc || !alt {
                    if self.track.is_some() || self.custom_down || self.overlay_showing_gesture {
                        self.cancel();
                        self.overlay_showing_gesture = false;
                        overlay::hide();
                    }
                }
                if changed {
                    let mut s = self.snap.lock().unwrap();
                    s.alt_held = alt;
                    s.shift_held = shift;
                    if !alt {
                        s.active_zone = None;
                        s.active_slot = None;
                    }
                    drop(s);
                    self.wake_if_visible();
                }
            }
            RawEvent::Touch(c) => {
                self.handle_contact(c);
            }
        }
    }

    fn handle_contact(&mut self, c: Contact) {
        // Cross-check real modifier state from hardware snapshot so we can never get stuck.
        self.alt = c.alt;
        self.shift = c.shift;

        // Per-device dynamic auto-calibration: works on ANY built-in or external trackpad!
        let bounds = {
            let entry = self.device_bounds_map.entry(c.device_id).or_insert_with(|| {
                c.bounds.filter(|b| b.valid()).unwrap_or(DeviceBounds {
                    x_min: c.x,
                    x_max: c.x.saturating_add(1),
                    y_min: c.y,
                    y_max: c.y.saturating_add(1),
                })
            });
            // If driver omitted bounds or sends coordinates outside declared range, expand smoothly.
            if c.x < entry.x_min {
                entry.x_min = c.x;
            }
            if c.x > entry.x_max {
                entry.x_max = c.x;
            }
            if c.y < entry.y_min {
                entry.y_min = c.y;
            }
            if c.y > entry.y_max {
                entry.y_max = c.y;
            }
            if !entry.valid() {
                if let Some(b) = c.bounds.filter(|b| b.valid()) {
                    *entry = b;
                }
            }
            *entry
        };

        let p = if self.cfg.auto_bounds && bounds.valid() {
            self.cfg
                .normalize_with_bounds(c.x, c.y, bounds.x_min, bounds.x_max, bounds.y_min, bounds.y_max)
        } else {
            self.cfg.normalize(c.x, c.y)
        };

        // Track active device cleanly when switching between built-in and external trackpad.
        let device_switched = self.active_device_id != Some(c.device_id);
        if device_switched && c.down && (self.track.is_some() || self.custom_down) {
            self.cancel();
            overlay::hide();
        }
        self.active_device_id = Some(c.device_id);

        if c.down {
            if self
                .live_trail
                .last()
                .map(|q| distance(*q, p) > 0.008)
                .unwrap_or(true)
            {
                self.live_trail.push(p);
                if self.live_trail.len() > 40 {
                    self.live_trail.remove(0);
                }
            }
        } else {
            self.live_trail.clear();
        }

        // Update live telemetry only when UI is visible (or on meaningful state changes).
        {
            let mut s = self.snap.lock().unwrap();
            s.packets = s.packets.wrapping_add(1);
            s.alt_held = c.alt;
            s.shift_held = c.shift;
            if device_switched || s.device_bounds != Some(bounds) {
                s.device_bounds = Some(bounds);
                if let Some(d) = s.devices.iter().find(|d| d.id == c.device_id) {
                    s.active_device_label = Some(d.label.clone());
                }
            }
            if self.ui_visible {
                s.live_point = if c.down { Some(p) } else { None };
                s.last_raw = Some((c.x, c.y));
                s.live_trail = self.live_trail.clone();
            }
        }

        // Multi-finger safety: cancel gesture mode so normal scroll/pinch works seamlessly.
        if c.count > 1 {
            if self.track.is_some() || self.custom_down {
                self.cancel();
                overlay::hide();
            }
            self.blocked = true;
            return;
        }

        if !c.down {
            if self.custom_down {
                let stroke = std::mem::take(&mut self.drawing);
                self.custom_down = false;
                self.overlay_showing_gesture = false;
                if c.alt && c.shift {
                    self.finish_custom_stroke(stroke);
                } else {
                    overlay::hide();
                }
                let mut s = self.snap.lock().unwrap();
                s.drawing.clear();
                drop(s);
            }
            if let Some(t) = self.track.take() {
                let dwelled = t.dwelled
                    || c.time.saturating_duration_since(t.began)
                        >= Duration::from_millis(self.cfg.dwell_ms);
                if c.alt && !c.shift && t.zone == Zone::Top && dwelled && self.cfg.enabled {
                    let act = self.cfg.shortcuts[t.selected].clone();
                    self.dispatch(act);
                }
                overlay::hide();
                let mut s = self.snap.lock().unwrap();
                s.active_zone = None;
                s.active_slot = None;
            }
            self.blocked = false;
            self.wake_if_visible();
            return;
        }

        if !c.alt {
            if self.track.is_some() || self.custom_down {
                self.cancel();
                overlay::hide();
            }
            self.blocked = true;
            self.wake_if_visible();
            return;
        }

        if self.blocked {
            return;
        }

        // Alt + Shift: custom gesture drawing / training.
        if c.shift {
            self.track = None;
            self.custom_down = true;
            if self
                .drawing
                .last()
                .map(|q| distance(*q, p) > self.cfg.noise)
                .unwrap_or(true)
                && self.drawing.len() < 4096
            {
                self.drawing.push(p);
            }
            if self.cfg.overlay_enabled {
                self.overlay_showing_gesture = true;
                overlay::show(
                    OverlayContent::Gesture {
                        points: self.drawing.clone(),
                        matched: None,
                        failed: false,
                    },
                    self.cfg.overlay_opacity,
                    true,
                    None,
                );
            }
            if self.ui_visible {
                self.snap.lock().unwrap().drawing = self.drawing.clone();
                input::wake_ui();
            }
            return;
        }

        // User released Shift mid-gesture: cancel cleanly.
        if self.custom_down {
            self.drawing.clear();
            self.custom_down = false;
            self.overlay_showing_gesture = false;
            self.blocked = true;
            overlay::hide();
            return;
        }

        // Normal Alt + single finger zone interaction.
        if self.track.is_none() {
            let zone = self.cfg.zones.at(p);
            self.track = Some(Track {
                id: c.id,
                zone,
                start: p,
                filtered: p,
                selected: ((p.x * 4.0) as usize).min(3),
                began: c.time,
                last: c.time,
                raw: p,
                speed: 0.0,
                dwelled: self.cfg.dwell_ms == 0,
                seek_dir: 0,
                seek_total: 0,
                next_seek: None,
                last_level: None,
            });
        }

        if self.track.as_ref().is_some_and(|t| t.id != c.id) {
            self.cancel();
            overlay::hide();
            return;
        }

        let cfg = &self.cfg;
        let t = self.track.as_mut().unwrap();
        let dt = c
            .time
            .saturating_duration_since(t.last)
            .as_secs_f32()
            .clamp(0.001, 0.1);
        let speed = distance(p, t.raw) / dt;
        let da = 1.0 / (1.0 + 1.0 / (std::f32::consts::TAU * dt));
        t.speed += da * (speed - t.speed);
        let cutoff = 1.0 + cfg.smoothing * 14.0 + 1.5 * t.speed;
        let alpha = 1.0 / (1.0 + 1.0 / (std::f32::consts::TAU * cutoff * dt));
        t.filtered.x += alpha * (p.x - t.filtered.x);
        t.filtered.y += alpha * (p.y - t.filtered.y);
        t.raw = p;
        t.last = c.time;

        if !t.dwelled
            && c.time.saturating_duration_since(t.began) >= Duration::from_millis(cfg.dwell_ms)
        {
            t.dwelled = true;
        }
        if !t.dwelled {
            self.wake_if_visible();
            return;
        }

        let mut action_to_send: Option<Action> = None;
        let mut overlay_update: Option<OverlayContent> = None;
        let zone = t.zone;
        let selected_slot;

        match t.zone {
            Zone::Top => {
                while t.selected < 3 && t.filtered.x >= (t.selected + 1) as f32 / 4.0 + 0.025 {
                    t.selected += 1;
                }
                while t.selected > 0 && t.filtered.x < t.selected as f32 / 4.0 - 0.025 {
                    t.selected -= 1;
                }
                selected_slot = Some(t.selected);
                overlay_update = Some(OverlayContent::TopDock {
                    selected: t.selected,
                    shortcuts: cfg.shortcuts_array(),
                    muted: self.muted,
                });
            }
            Zone::Left | Zone::Right => {
                selected_slot = None;
                let level = if p.y <= 0.04 {
                    100
                } else if p.y >= 0.96 {
                    0
                } else {
                    (((1.0 - t.filtered.y) - 0.04) / 0.92 * 100.0)
                        .round()
                        .clamp(0.0, 100.0) as i32
                };
                if t.last_level.is_none_or(|old| {
                    (old - level).abs() >= 1 || ((level == 0 || level == 100) && old != level)
                }) {
                    t.last_level = Some(level);
                    let is_bright = t.zone == Zone::Left;
                    action_to_send = Some(if is_bright {
                        Action::BrightnessSet(level)
                    } else {
                        Action::VolumeSet(level)
                    });
                    overlay_update = Some(OverlayContent::Level {
                        brightness: is_bright,
                        value: level as f32 / 100.0,
                        muted: !is_bright && self.muted == Some(true) && level == 0,
                    });
                }
            }
            Zone::Bottom => {
                selected_slot = None;
                if (t.filtered.x - t.start.x).abs() >= cfg.movement {
                    let direction = if t.filtered.x < t.start.x { -1 } else { 1 };
                    if t.next_seek.is_none() {
                        t.seek_dir = direction;
                        t.seek_total = direction * cfg.seek_first;
                        action_to_send = Some(Action::Seek(direction * cfg.seek_first));
                        t.next_seek =
                            Some(Instant::now() + Duration::from_millis(cfg.seek_interval_ms));
                        overlay_update = Some(OverlayContent::Seek {
                            direction,
                            total_seconds: t.seek_total,
                        });
                    }
                }
            }
            Zone::Centre => {
                selected_slot = None;
            }
        }

        {
            let mut s = self.snap.lock().unwrap();
            s.active_zone = Some(zone);
            s.active_slot = selected_slot;
        }
        if self.cfg.enabled {
            if let Some(ov) = overlay_update {
                if self.cfg.overlay_enabled {
                    overlay::show(ov, self.cfg.overlay_opacity, true, None);
                }
            }
            if let Some(act) = action_to_send {
                self.dispatch(act);
            }
        }
        self.wake_if_visible();
    }

    fn tick_timers(&mut self) {
        if !self.enabled_and_alt() {
            return;
        }
        let now = Instant::now();
        let mut to_send: Option<Action> = None;
        let mut to_overlay: Option<OverlayContent> = None;
        let mut active_slot = None;

        if let Some(t) = self.track.as_mut() {
            if !t.dwelled && now >= t.began + Duration::from_millis(self.cfg.dwell_ms) {
                t.dwelled = true;
                match t.zone {
                    Zone::Top => {
                        active_slot = Some(t.selected);
                        to_overlay = Some(OverlayContent::TopDock {
                            selected: t.selected,
                            shortcuts: self.cfg.shortcuts_array(),
                            muted: self.muted,
                        });
                    }
                    Zone::Left | Zone::Right => {
                        let is_bright = t.zone == Zone::Left;
                        let level = if t.raw.y <= 0.04 {
                            100
                        } else if t.raw.y >= 0.96 {
                            0
                        } else {
                            (((1.0 - t.filtered.y) - 0.04) / 0.92 * 100.0)
                                .round()
                                .clamp(0.0, 100.0) as i32
                        };
                        t.last_level = Some(level);
                        to_send = Some(if is_bright {
                            Action::BrightnessSet(level)
                        } else {
                            Action::VolumeSet(level)
                        });
                        to_overlay = Some(OverlayContent::Level {
                            brightness: is_bright,
                            value: level as f32 / 100.0,
                            muted: !is_bright && self.muted == Some(true) && level == 0,
                        });
                    }
                    _ => (),
                }
            }
            if let Some(ns) = t.next_seek {
                if now >= ns {
                    let delta = t.seek_dir * self.cfg.seek_repeat;
                    t.seek_total += delta;
                    t.next_seek = Some(now + Duration::from_millis(self.cfg.seek_interval_ms));
                    to_send = Some(Action::Seek(delta));
                    to_overlay = Some(OverlayContent::Seek {
                        direction: t.seek_dir,
                        total_seconds: t.seek_total,
                    });
                }
            }
        }

        if let Some(slot) = active_slot {
            self.snap.lock().unwrap().active_slot = Some(slot);
        }
        if let Some(ov) = to_overlay {
            if self.cfg.overlay_enabled {
                overlay::show(ov, self.cfg.overlay_opacity, true, None);
            }
        }
        if let Some(act) = to_send {
            self.dispatch(act);
        }
    }

    fn enabled_and_alt(&self) -> bool {
        self.cfg.enabled && self.alt && input::held(0x12)
    }

    fn finish_custom_stroke(&mut self, stroke: Vec<Point>) {
        if self.training {
            if normalize_stroke(&stroke).is_some() {
                self.samples.push(stroke.clone());
                let count = self.samples.len();
                if count >= 8 {
                    if let Some((points, tolerance)) = train(&self.samples) {
                        let tpl = Template {
                            name: self.train_name.clone(),
                            points,
                            tolerance,
                            action: self.train_action.clone(),
                        };
                        self.cfg.gestures.push(tpl.clone());
                        let mut s = self.snap.lock().unwrap();
                        s.trained_gesture = Some(tpl);
                        s.training = false;
                        s.samples.clear();
                        s.drawing.clear();
                        drop(s);
                        self.push_log(
                            format!("Saved gesture \"{}\" (tol {:.2})", self.train_name, tolerance),
                            true,
                        );
                        if self.cfg.overlay_enabled {
                            overlay::show(
                                OverlayContent::Gesture {
                                    points: stroke,
                                    matched: Some(format!("Saved: {}", self.train_name)),
                                    failed: false,
                                },
                                self.cfg.overlay_opacity,
                                true,
                                Some(Duration::from_millis(1200)),
                            );
                        }
                    } else {
                        let mut s = self.snap.lock().unwrap();
                        s.training = false;
                        s.samples.clear();
                        s.drawing.clear();
                        drop(s);
                        self.push_log("Samples differed too much. Please train again.".into(), false);
                        overlay::hide();
                    }
                    self.training = false;
                    self.samples.clear();
                } else {
                    {
                        let mut s = self.snap.lock().unwrap();
                        s.samples = self.samples.clone();
                        s.drawing.clear();
                    }
                    self.push_log(format!("Recorded sample {count}/8"), true);
                    if self.cfg.overlay_enabled {
                        overlay::show(
                            OverlayContent::Gesture {
                                points: stroke,
                                matched: Some(format!("Recorded {count}/8")),
                                failed: false,
                            },
                            self.cfg.overlay_opacity,
                            true,
                            Some(Duration::from_millis(750)),
                        );
                    }
                }
            } else {
                overlay::hide();
            }
            return;
        }

        let mut matches: Vec<_> = self
            .cfg
            .gestures
            .iter()
            .map(|g| (match_score(&stroke, &g.points), g))
            .filter(|(d, g)| *d <= g.tolerance)
            .collect();
        matches.sort_by(|a, b| a.0.total_cmp(&b.0));

        if let Some((score, g)) = matches.first() {
            let name = g.name.clone();
            let act = g.action.clone();
            self.push_log(format!("Gesture \"{name}\" ({score:.2})"), true);
            if self.cfg.overlay_enabled {
                overlay::show(
                    OverlayContent::Gesture {
                        points: stroke,
                        matched: Some(name),
                        failed: false,
                    },
                    self.cfg.overlay_opacity,
                    true,
                    Some(Duration::from_millis(950)),
                );
            }
            if self.cfg.enabled {
                self.dispatch(act);
            }
        } else {
            self.push_log("No matching custom gesture".into(), false);
            if self.cfg.overlay_enabled {
                overlay::show(
                    OverlayContent::Gesture {
                        points: stroke,
                        matched: None,
                        failed: true,
                    },
                    self.cfg.overlay_opacity,
                    true,
                    Some(Duration::from_millis(850)),
                );
            }
        }
    }

    fn cancel(&mut self) {
        self.track = None;
        self.drawing.clear();
        self.custom_down = false;
        self.blocked = true;
        let mut s = self.snap.lock().unwrap();
        s.active_zone = None;
        s.active_slot = None;
        s.drawing.clear();
    }
}

trait ConfigExt {
    fn shortcuts_array(&self) -> [Action; 4];
}
impl ConfigExt for Config {
    fn shortcuts_array(&self) -> [Action; 4] {
        [
            self.shortcuts.first().cloned().unwrap_or(Action::Pause),
            self.shortcuts.get(1).cloned().unwrap_or(Action::Pause),
            self.shortcuts.get(2).cloned().unwrap_or(Action::ToggleMute),
            self.shortcuts.get(3).cloned().unwrap_or(Action::Screenshot),
        ]
    }
}
