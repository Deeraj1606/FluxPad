//! FluxPad v2.1 dedicated always-awake backend gesture engine thread.
//! - Anti-jitter Roulette tracking: finger-count rebase (kills 2->1 centroid jump!),
//!   30% angular hysteresis, and 75ms pre-liftoff selection lock.
//! - Seamless DaVinci Resolve integration: real disk library (top 5 recent folders &
//!   top 3 recent projects), per-page shortcuts & dynamic Roulette across all 8 views,
//!   live window-title tracking, and instant Shift+2..8 page sync.
//! - Dynamic 1..=12 slot Roulette wheels, Write words offline bridge, and workflows.

use crate::{
    actions::{self, ActionOutcome},
    automation,
    core::*,
    handwriting,
    input::{self, Contact, DeviceBounds, DeviceSummary, RawEvent},
    overlay::{self, OverlayContent},
    resolve::{self, ResolveLibrary, ResolvePage},
    win_actions, win_theme,
};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    f32::consts::{FRAC_PI_2, TAU},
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
    pub ctrl_held: bool,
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
    pub mic_muted: Option<bool>,
    pub battery: Option<(bool, u8)>,
    pub brightness: Option<f32>,
    pub training: bool,
    pub samples: Vec<Vec<Point>>,
    pub drawing: Vec<Point>,
    pub last_gesture_diag: Option<(String, f32, f32, bool)>,
    pub raw_ok: bool,
    pub hook_ok: bool,
    pub brightness_ready: bool,
    pub log: VecDeque<LogEntry>,
    pub trained_gesture: Option<(String, Template)>,
    // v2.1 telemetry
    pub active_profile_id: String,
    pub active_profile_name: String,
    pub active_app_exe: String,
    pub active_app_title: String,
    pub resolve_page: ResolvePage,
    pub resolve_project: Option<String>,
    pub resolve_library: ResolveLibrary,
    pub roulette_active: bool,
    pub roulette_selected: Option<usize>,
    pub writing_active: bool,
    pub writing_text: String,
    pub running_apps: Vec<(String, String)>,
}

impl Default for UiSnapshot {
    fn default() -> Self {
        Self {
            status: "Engine awake · waiting for Alt".into(),
            status_ok: true,
            alt_held: false,
            shift_held: false,
            ctrl_held: false,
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
            mic_muted: None,
            battery: None,
            brightness: None,
            training: false,
            samples: Vec::new(),
            drawing: Vec::new(),
            last_gesture_diag: None,
            raw_ok: false,
            hook_ok: false,
            brightness_ready: false,
            log: VecDeque::new(),
            trained_gesture: None,
            active_profile_id: "global".into(),
            active_profile_name: "Global (Default)".into(),
            active_app_exe: String::new(),
            active_app_title: String::new(),
            resolve_page: ResolvePage::Edit,
            resolve_project: None,
            resolve_library: ResolveLibrary::default(),
            roulette_active: false,
            roulette_selected: None,
            writing_active: false,
            writing_text: String::new(),
            running_apps: Vec::new(),
        }
    }
}

pub enum EngineCmd {
    UpdateConfig(Config),
    Execute(Action),
    RunWorkflow(Workflow),
    StartTraining {
        profile_id: String,
        name: String,
        action: Action,
    },
    CancelTraining,
    EnterWriteWords,
    ExitWriteWords,
    PreviewOverlay(OverlayKind),
    PreviewRoulette {
        slots: Vec<RouletteSlot>,
        title: String,
    },
    RefreshResolveLibrary,
    SetResolvePage(ResolvePage),
    RestartInput,
    RefreshRunningApps,
    SetUiVisible(bool),
}

#[derive(Clone, Copy, Debug)]
pub enum OverlayKind {
    TopDock,
    Roulette,
    Brightness,
    Volume,
    Seek,
    Handwriting,
    ProfileBadge,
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
    last_step_y: f32,
    jkl_state: i8,
}

struct RouletteState {
    origin: Point,
    last_centroid: Point,
    last_count: usize,
    anchor: (i32, i32),
    selected: Option<usize>,
    pointer_angle: Option<f32>,
    smooth_dx: f32,
    smooth_dy: f32,
    last_pointer_push: Instant,
    slots: Vec<RouletteSlot>,
    title: String,
    history: VecDeque<(Instant, Option<usize>)>,
}

impl RouletteState {
    fn new(origin: Point, count: usize, anchor: (i32, i32), slots: Vec<RouletteSlot>, title: String) -> Self {
        Self {
            origin,
            last_centroid: origin,
            last_count: count,
            anchor,
            selected: None,
            pointer_angle: None,
            smooth_dx: 0.0,
            smooth_dy: 0.0,
            last_pointer_push: Instant::now(),
            slots,
            title,
            history: VecDeque::with_capacity(24),
        }
    }

    /// Rebase origin whenever finger count drops (e.g. 2 -> 1) so the remaining finger
    /// position does NOT cause a sudden angle jump into an adjacent wedge!
    /// Returns `(selection_changed, pointer_angle_changed)`.
    fn track_centroid(&mut self, cur: Point, count: usize, now: Instant) -> (bool, bool) {
        if count != self.last_count {
            let jump_x = cur.x - self.last_centroid.x;
            let jump_y = cur.y - self.last_centroid.y;
            self.origin.x += jump_x;
            self.origin.y += jump_y;
            self.last_centroid = cur;
            self.last_count = count;
            return (false, false);
        }
        self.last_centroid = cur;
        let raw_dx = cur.x - self.origin.x;
        let raw_dy = cur.y - self.origin.y;
        let step_dist = (raw_dx - self.smooth_dx).hypot(raw_dy - self.smooth_dy);
        let alpha = if step_dist > 0.045 {
            0.62
        } else if step_dist > 0.015 {
            0.44
        } else {
            0.28
        };
        self.smooth_dx += alpha * (raw_dx - self.smooth_dx);
        self.smooth_dy += alpha * (raw_dy - self.smooth_dy);
        let dx = self.smooth_dx;
        let dy = self.smooth_dy;
        let dist = dx.hypot(dy);
        let n = self.slots.len();
        if n == 0 {
            return (false, false);
        }

        let next_angle = if dist >= 0.014 {
            Some(dy.atan2(dx))
        } else {
            None
        };
        let angle_changed = match (self.pointer_angle, next_angle) {
            (Some(a), Some(b)) => {
                let mut diff = b - a;
                if diff > std::f32::consts::PI {
                    diff -= TAU;
                } else if diff < -std::f32::consts::PI {
                    diff += TAU;
                }
                diff.abs() > 0.012
            }
            (None, None) => false,
            _ => true,
        };
        self.pointer_angle = next_angle;

        let next = compute_roulette_selection(dx, dy, dist, n, self.selected);
        self.history.push_back((now, next));
        while self
            .history
            .front()
            .is_some_and(|(t, _)| now.saturating_duration_since(*t) > Duration::from_millis(180))
        {
            self.history.pop_front();
        }
        let sel_changed = next != self.selected;
        if sel_changed {
            self.selected = next;
        }
        (sel_changed, angle_changed)
    }

    /// Picks the pre-liftoff stabilized slot (~75 ms before release) to eliminate
    /// accidental slip onto the next or previous wedge when fingers lift.
    fn pick_on_release(&self, now: Instant) -> Option<usize> {
        // Look for the latest selection at least 65 ms old (before liftoff roll).
        if let Some((_, sel)) = self
            .history
            .iter()
            .rev()
            .find(|(t, _)| now.saturating_duration_since(*t) >= Duration::from_millis(65))
        {
            return *sel;
        }
        self.selected
    }
}

/// Pure function (unit-tested!) computing the active Roulette wedge index with:
/// - Inner cancel deadzone (`0.024`, hysteresis down to `0.017` when already selected)
/// - Full dynamic support for `1..=12` wedges
/// - 30% angular hysteresis past boundary before flipping to an adjacent wedge
pub fn compute_roulette_selection(
    dx: f32,
    dy: f32,
    dist: f32,
    n: usize,
    current: Option<usize>,
) -> Option<usize> {
    if n == 0 {
        return None;
    }
    let exit_r = if current.is_some() { 0.017 } else { 0.024 };
    if dist < exit_r {
        return None;
    }
    if n == 1 {
        return Some(0);
    }
    let sector = TAU / n as f32;
    let half = sector * 0.5;
    let mut a = dy.atan2(dx) + FRAC_PI_2;
    if a < 0.0 {
        a += TAU;
    }
    // Check hysteresis: stay on current wedge unless past half + 30% of half-sector.
    if let Some(cur) = current.filter(|i| *i < n) {
        let cur_center = cur as f32 * sector;
        let mut diff = a - cur_center;
        if diff > std::f32::consts::PI {
            diff -= TAU;
        } else if diff < -std::f32::consts::PI {
            diff += TAU;
        }
        if diff.abs() < half * 1.30 {
            return Some(cur);
        }
    }
    Some((((a + half) / sector).floor() as usize) % n)
}

enum UnifiedEvent {
    Raw(RawEvent),
    Cmd(EngineCmd),
    Outcome(ActionOutcome),
    InkResult(Result<String, String>),
    WorkflowDispatch(Action),
    WorkflowNotify(String, bool),
}

pub struct EngineHandle {
    pub cmd_tx: mpsc::Sender<EngineCmd>,
    pub snapshot: Arc<Mutex<UiSnapshot>>,
}

impl EngineHandle {
    pub fn start(initial_config: Config) -> Self {
        overlay::init();
        let prefs = win_theme::read_system_prefs();
        overlay::set_style(
            initial_config.accent_theme.rgb(prefs.dark),
            initial_config.glass_style,
        );

        let snapshot = Arc::new(Mutex::new(UiSnapshot::default()));
        let (cmd_tx, cmd_rx) = mpsc::channel::<EngineCmd>();
        let (outcome_tx, outcome_rx) = mpsc::channel::<ActionOutcome>();

        // --- Lane 1: Fast action worker ---
        let (fast_tx, fast_rx) = mpsc::sync_channel::<FastJob>(64);
        let fast_out = outcome_tx.clone();
        thread::Builder::new()
            .name("fluxpad-fast-actions".into())
            .spawn(move || {
                let (vol, muted) = actions::query_audio_state()
                    .map(|(v, m)| (Some(v), Some(m)))
                    .unwrap_or((None, None));
                let mic_muted = win_actions::query_mic_muted();
                let battery = win_actions::query_power_state();
                let _ = fast_out.send(ActionOutcome {
                    message: String::new(),
                    ok: true,
                    volume: vol,
                    muted,
                    mic_muted,
                    battery,
                    brightness: None,
                    toast: false,
                });

                let mut pending: Option<FastJob> = None;
                loop {
                    let job = match pending.take().or_else(|| fast_rx.recv().ok()) {
                        Some(j) => j,
                        None => break,
                    };
                    let FastJob::Action(mut act) = job;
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

        // --- Lane 2: Dedicated pre-warmed brightness worker ---
        let (bright_tx, bright_rx) = mpsc::channel::<BrightnessJob>();
        let bright_out = outcome_tx.clone();
        let bright_snap = snapshot.clone();
        thread::Builder::new()
            .name("fluxpad-brightness".into())
            .spawn(move || {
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

        // --- Start Raw Input + Low-level hooks + Foreground & Title watcher ---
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

                let init_flags: HashSet<String> =
                    initial_config.active_flags.iter().cloned().collect();
                let resolve_library = resolve::discover_resolve_library();
                let mut eng = Engine {
                    cfg: initial_config,
                    snap: eng_snap,
                    ev_tx,
                    fast_tx,
                    bright_tx,
                    outcome_tx,
                    track: None,
                    blocked: false,
                    custom_down: false,
                    drawing: Vec::new(),
                    live_trail: Vec::new(),
                    training: false,
                    train_profile_id: "global".into(),
                    train_name: "Star".into(),
                    train_action: Action::Screenshot,
                    samples: Vec::new(),
                    alt: false,
                    shift: false,
                    ctrl: false,
                    ui_visible: true,
                    overlay_showing_gesture: false,
                    last_level: None,
                    muted: None,
                    mic_muted: None,
                    volume: None,
                    device_bounds_map: HashMap::new(),
                    active_device_id: None,
                    active_contacts: HashMap::new(),
                    active_exe: String::new(),
                    active_title: String::new(),
                    active_profile_id: "global".into(),
                    resolve_page: ResolvePage::Edit,
                    resolve_project: None,
                    resolve_library,
                    roulette: None,
                    writing_active: false,
                    writing_strokes: Vec::new(),
                    writing_stroke_active: Vec::new(),
                    writing_text: String::new(),
                    writing_commit_at: None,
                    writing_busy: false,
                    last_ink_overlay_push: Instant::now() - Duration::from_secs(1),
                    pending_shell_action: None,
                    flags: Arc::new(Mutex::new(init_flags)),
                };

                {
                    let apps = win_actions::list_running_apps();
                    let mut s = eng.snap.lock().unwrap();
                    s.raw_ok = input::raw_active();
                    s.hook_ok = input::hook_active();
                    s.running_apps = apps;
                    s.resolve_library = eng.resolve_library.clone();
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
                            UnifiedEvent::InkResult(res) => eng.handle_ink_result(res),
                            UnifiedEvent::WorkflowDispatch(a) => eng.dispatch(a),
                            UnifiedEvent::WorkflowNotify(msg, ok) => {
                                eng.push_log(msg.clone(), ok);
                                if eng.cfg.toast_enabled && eng.cfg.overlay_enabled {
                                    overlay::show_toast(
                                        msg,
                                        !ok,
                                        eng.cfg.overlay_opacity,
                                        Duration::from_millis(if ok { 1400 } else { 2200 }),
                                    );
                                }
                                eng.wake_if_visible();
                            }
                        }
                        while let Ok(more) = ev_rx.try_recv() {
                            match more {
                                UnifiedEvent::Raw(r) => eng.handle_raw(r),
                                UnifiedEvent::Cmd(c) => eng.handle_cmd(c),
                                UnifiedEvent::Outcome(o) => eng.handle_outcome(o),
                                UnifiedEvent::InkResult(res) => eng.handle_ink_result(res),
                                UnifiedEvent::WorkflowDispatch(a) => eng.dispatch(a),
                                UnifiedEvent::WorkflowNotify(msg, ok) => {
                                    eng.push_log(msg.clone(), ok);
                                    if eng.cfg.toast_enabled && eng.cfg.overlay_enabled {
                                        overlay::show_toast(
                                            msg,
                                            !ok,
                                            eng.cfg.overlay_opacity,
                                            Duration::from_millis(if ok { 1400 } else { 2200 }),
                                        );
                                    }
                                    eng.wake_if_visible();
                                }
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

struct Engine {
    cfg: Config,
    snap: Arc<Mutex<UiSnapshot>>,
    ev_tx: mpsc::Sender<UnifiedEvent>,
    fast_tx: mpsc::SyncSender<FastJob>,
    bright_tx: mpsc::Sender<BrightnessJob>,
    outcome_tx: mpsc::Sender<ActionOutcome>,
    track: Option<Track>,
    blocked: bool,
    custom_down: bool,
    drawing: Vec<Point>,
    live_trail: Vec<Point>,
    training: bool,
    train_profile_id: String,
    train_name: String,
    train_action: Action,
    samples: Vec<Vec<Point>>,
    alt: bool,
    shift: bool,
    ctrl: bool,
    ui_visible: bool,
    overlay_showing_gesture: bool,
    last_level: Option<(bool, f32)>,
    muted: Option<bool>,
    mic_muted: Option<bool>,
    volume: Option<f32>,
    device_bounds_map: HashMap<u64, DeviceBounds>,
    active_device_id: Option<u64>,
    active_contacts: HashMap<u32, (Point, Instant)>,
    active_exe: String,
    active_title: String,
    active_profile_id: String,
    resolve_page: ResolvePage,
    resolve_project: Option<String>,
    resolve_library: ResolveLibrary,
    roulette: Option<RouletteState>,
    writing_active: bool,
    writing_strokes: Vec<Vec<Point>>,
    writing_stroke_active: Vec<Point>,
    writing_text: String,
    writing_commit_at: Option<Instant>,
    writing_busy: bool,
    last_ink_overlay_push: Instant,
    pending_shell_action: Option<(Action, Instant)>,
    flags: Arc<Mutex<HashSet<String>>>,
}

impl Engine {
    fn active_profile(&self) -> &AppProfile {
        self.cfg.match_profile(&self.active_exe)
    }

    /// Global Top Dock (Alt + 1 finger on Top) is ALWAYS locked globally across every app!
    /// App- and page-specific shortcuts live exclusively on the 2-finger Roulette wheel.
    fn current_shortcuts(&self) -> [Action; 4] {
        let d = AppProfile::default_top_dock();
        [
            self.cfg.shortcuts.first().cloned().unwrap_or_else(|| d[0].clone()),
            self.cfg.shortcuts.get(1).cloned().unwrap_or_else(|| d[1].clone()),
            self.cfg.shortcuts.get(2).cloned().unwrap_or_else(|| d[2].clone()),
            self.cfg.shortcuts.get(3).cloned().unwrap_or_else(|| d[3].clone()),
        ]
    }

    fn current_roulette(&self) -> (Vec<RouletteSlot>, String) {
        let prof = self.active_profile();
        if prof.is_resolve() {
            if self.resolve_page == ResolvePage::ProjectManager {
                let slots = self.resolve_library.home_roulette_slots();
                let title = if !self.resolve_library.top_folders.is_empty() {
                    "Folders".into()
                } else {
                    "Recent".into()
                };
                (slots, title)
            } else {
                let slots = prof.roulette_for_resolve_page(self.resolve_page);
                let title = format!("Resolve · {}", self.resolve_page.label());
                (slots, title)
            }
        } else {
            (prof.roulette.clone(), prof.name.clone())
        }
    }

    fn next_deadline(&self) -> Option<Duration> {
        let now = Instant::now();
        let mut earliest: Option<Instant> = None;
        if let Some(t) = &self.track {
            if !t.dwelled && self.cfg.enabled && self.alt {
                earliest = Some(t.began + Duration::from_millis(self.cfg.dwell_ms));
            }
            if let Some(ns) = t.next_seek {
                earliest = Some(match earliest {
                    Some(e) => e.min(ns),
                    None => ns,
                });
            }
        }
        if let Some(commit) = self.writing_commit_at {
            let next_tick = (now + Duration::from_millis(55)).min(commit);
            earliest = Some(match earliest {
                Some(e) => e.min(next_tick),
                None => next_tick,
            });
        }
        if let Some((_, fire_at)) = &self.pending_shell_action {
            earliest = Some(match earliest {
                Some(e) => e.min(*fire_at),
                None => *fire_at,
            });
        }
        earliest.map(|t| t.saturating_duration_since(now))
    }

    fn is_shell_popup(a: &Action) -> bool {
        matches!(
            a,
            Action::ClipboardHistory
                | Action::EmojiPicker
                | Action::SnipScreen
                | Action::TaskView
        )
    }

    fn dispatch(&mut self, action: Action) {
        match action {
            Action::None => {}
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
            Action::WriteWords => {
                self.enter_write_words();
            }
            Action::OpenRoulette => {
                let (slots, title) = self.current_roulette();
                self.open_roulette_custom(slots, title, Some(Duration::from_millis(2400)));
            }
            Action::SwitchResolvePage(page) => {
                self.resolve_page = page;
                self.sync_resolve_state(true);
                let _ = self.fast_tx.try_send(FastJob::Action(Action::SwitchResolvePage(page)));
            }
            Action::OpenResolvePageSwitcher => {
                let slots = resolve::page_switcher_slots();
                self.open_roulette_custom(slots, "Resolve Pages".into(), Some(Duration::from_millis(3200)));
            }
            Action::OpenResolveHome => {
                self.resolve_library = resolve::discover_resolve_library();
                self.snap.lock().unwrap().resolve_library = self.resolve_library.clone();
                let slots = self.resolve_library.home_roulette_slots();
                self.open_roulette_custom(slots, "Folders".into(), Some(Duration::from_millis(3200)));
            }
            Action::OpenResolveRecentProjects => {
                self.resolve_library = resolve::discover_resolve_library();
                self.snap.lock().unwrap().resolve_library = self.resolve_library.clone();
                let slots = self.resolve_library.recent_projects_slots();
                self.open_roulette_custom(slots, "Recent".into(), Some(Duration::from_millis(3200)));
            }
            Action::OpenResolveItem {
                name,
                folder,
                is_folder,
            } => {
                if is_folder {
                    // Seamlessly drill into that folder's projects inside the Roulette wheel!
                    let slots = self.resolve_library.folder_projects_slots(&name);
                    if slots.len() > 1 {
                        self.open_roulette_custom(slots, name.clone(), Some(Duration::from_millis(3500)));
                    }
                }
                let _ = self.fast_tx.try_send(FastJob::Action(Action::OpenResolveItem {
                    name,
                    folder,
                    is_folder,
                }));
            }
            Action::RunWorkflow { id, .. } => {
                if let Some(wf) = self.cfg.workflows.iter().find(|w| w.id == id).cloned() {
                    self.start_workflow(wf);
                } else {
                    self.push_log(format!("Workflow \"{id}\" not found"), false);
                    if self.cfg.toast_enabled && self.cfg.overlay_enabled {
                        overlay::show_toast(
                            "Workflow not found".into(),
                            true,
                            self.cfg.overlay_opacity,
                            Duration::from_millis(1800),
                        );
                    }
                }
            }
            other => {
                if Self::is_shell_popup(&other) {
                    // Instantly hide overlay & any active toast so TextInputHost never closes!
                    overlay::hide_instant();
                    // If physical Alt/Ctrl/Shift is still held, wait briefly for release so Windows
                    // Shell popups (Clipboard History / Emoji Picker) never receive Alt-up dismissal!
                    let mod_held = input::held(0x12)
                        || input::held(0xA4)
                        || input::held(0xA5)
                        || input::held(0x11)
                        || input::held(0x10);
                    if mod_held {
                        self.pending_shell_action =
                            Some((other, Instant::now() + Duration::from_millis(650)));
                    } else {
                        let _ = self.fast_tx.try_send(FastJob::Action(other));
                    }
                } else {
                    let _ = self.fast_tx.try_send(FastJob::Action(other));
                }
            }
        }
    }

    fn start_workflow(&mut self, wf: Workflow) {
        let ctx = automation::RuntimeContext::snapshot(
            self.volume,
            self.muted,
            self.mic_muted,
            self.active_exe.clone(),
            self.active_title.clone(),
            self.flags.clone(),
        );
        let dtx = self.ev_tx.clone();
        let ntx = self.ev_tx.clone();
        automation::run_workflow_async(
            wf,
            ctx,
            move |act| {
                let _ = dtx.send(UnifiedEvent::WorkflowDispatch(act));
            },
            move |msg, ok| {
                let _ = ntx.send(UnifiedEvent::WorkflowNotify(msg, ok));
            },
        );
    }

    fn active_pad_aspect(&self) -> f32 {
        let s = self.snap.lock().unwrap();
        let active_mm = self.active_device_id.and_then(|id| {
            s.devices
                .iter()
                .find(|d| d.id == id)
                .and_then(|d| d.physical_mm)
        });
        let mm = active_mm.or_else(|| {
            s.devices
                .iter()
                .find(|d| d.supported && d.physical_mm.is_some())
                .and_then(|d| d.physical_mm)
        });
        match mm {
            Some((w, h)) if w > 1.0 && h > 1.0 => (w / h).clamp(0.5, 4.0),
            _ => 1.44,
        }
    }

    fn enter_write_words(&mut self) {
        self.cancel();
        handwriting::warm_async();
        self.writing_active = true;
        self.writing_strokes.clear();
        self.writing_stroke_active.clear();
        self.writing_text.clear();
        self.writing_commit_at = None;
        self.writing_busy = false;
        self.last_ink_overlay_push = Instant::now();
        {
            let mut s = self.snap.lock().unwrap();
            s.writing_active = true;
            s.writing_text.clear();
        }
        if self.cfg.overlay_enabled {
            overlay::show(
                OverlayContent::Handwriting {
                    strokes: vec![],
                    active: vec![],
                    recognized: String::new(),
                    progress: 0.0,
                },
                self.cfg.overlay_opacity,
                true,
                None,
            );
        }
        self.push_log("Write words mode active (Alt+drag to write, Esc to exit)".into(), true);
        self.wake_if_visible();
    }

    fn exit_write_words(&mut self) {
        if !self.writing_active {
            return;
        }
        self.writing_active = false;
        self.writing_strokes.clear();
        self.writing_stroke_active.clear();
        self.writing_commit_at = None;
        self.writing_busy = false;
        input::set_cursor_freeze(false);
        self.snap.lock().unwrap().writing_active = false;
        overlay::hide();
        self.wake_if_visible();
    }

    fn show_handwriting_overlay(&self, progress: f32) {
        if !self.cfg.overlay_enabled {
            return;
        }
        overlay::show(
            OverlayContent::Handwriting {
                strokes: self.writing_strokes.clone(),
                active: self.writing_stroke_active.clone(),
                recognized: self.writing_text.clone(),
                progress,
            },
            self.cfg.overlay_opacity,
            true,
            None,
        );
    }

    fn handle_ink_result(&mut self, res: Result<String, String>) {
        self.writing_busy = false;
        match res {
            Ok(text) if !text.trim().is_empty() => {
                let clean = text.trim().to_string();
                self.writing_text = clean.clone();
                self.writing_strokes.clear();
                self.writing_stroke_active.clear();
                self.writing_commit_at = None;
                self.snap.lock().unwrap().writing_text = clean.clone();
                if self.cfg.handwriting_copy_clipboard {
                    input::copy_to_clipboard(&clean);
                }
                let auto_type = self.cfg.handwriting_auto_type;
                self.exit_write_words();
                if auto_type {
                    let typed = clean.clone();
                    thread::spawn(move || {
                        thread::sleep(Duration::from_millis(115));
                        let _ = win_actions::type_unicode_text(&typed);
                    });
                }
                self.push_log(format!("Wrote \"{clean}\""), true);
                if self.cfg.toast_enabled && self.cfg.overlay_enabled {
                    overlay::show_toast(
                        format!("Wrote \"{clean}\""),
                        false,
                        self.cfg.overlay_opacity,
                        Duration::from_millis(1600),
                    );
                }
            }
            Ok(_) => {
                self.writing_strokes.clear();
                self.writing_commit_at = None;
                self.writing_text = "No word detected".into();
                self.show_handwriting_overlay(0.0);
            }
            Err(e) => {
                self.writing_strokes.clear();
                self.writing_commit_at = None;
                self.push_log(e.clone(), false);
                if self.cfg.toast_enabled && self.cfg.overlay_enabled {
                    overlay::show_toast(e, true, self.cfg.overlay_opacity, Duration::from_millis(2600));
                }
                self.exit_write_words();
            }
        }
        self.wake_if_visible();
    }

    fn open_roulette_custom(
        &mut self,
        slots: Vec<RouletteSlot>,
        title: String,
        expires: Option<Duration>,
    ) {
        if slots.is_empty() {
            return;
        }
        let anchor = input::cursor_pos();
        let center = self.centroid();
        let cnt = self.active_contacts.len();
        self.roulette = Some(RouletteState::new(center, cnt, anchor, slots.clone(), title.clone()));
        {
            let mut s = self.snap.lock().unwrap();
            s.roulette_active = true;
            s.roulette_selected = None;
        }
        if self.cfg.overlay_enabled {
            overlay::show(
                OverlayContent::Roulette {
                    slots,
                    selected: None,
                    pointer_angle: None,
                    radius: self.cfg.roulette_radius,
                    show_labels: self.cfg.roulette_show_labels,
                    anchor,
                    title,
                },
                self.cfg.overlay_opacity,
                true,
                expires,
            );
        }
        self.wake_if_visible();
    }

    fn update_roulette_overlay(&self) {
        if let Some(r) = &self.roulette {
            if self.cfg.overlay_enabled {
                overlay::show(
                    OverlayContent::Roulette {
                        slots: r.slots.clone(),
                        selected: r.selected,
                        pointer_angle: r.pointer_angle,
                        radius: self.cfg.roulette_radius,
                        show_labels: self.cfg.roulette_show_labels,
                        anchor: r.anchor,
                        title: r.title.clone(),
                    },
                    self.cfg.overlay_opacity,
                    true,
                    None,
                );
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
        while s.log.len() > 16 {
            s.log.pop_back();
        }
    }

    fn wake_if_visible(&self) {
        if self.ui_visible {
            input::wake_ui();
        }
    }

    fn sync_resolve_state(&self, show_badge: bool) {
        {
            let mut s = self.snap.lock().unwrap();
            s.resolve_page = self.resolve_page;
            s.resolve_project = self.resolve_project.clone();
            s.resolve_library = self.resolve_library.clone();
        }
        if show_badge && self.cfg.profile_toast_enabled && self.cfg.overlay_enabled {
            overlay::show(
                OverlayContent::ProfileBadge {
                    name: format!("Resolve · {}", self.resolve_page.label()),
                },
                self.cfg.overlay_opacity,
                true,
                Some(Duration::from_millis(950)),
            );
        }
        self.wake_if_visible();
    }

    fn sync_active_profile_ui(&mut self, show_badge: bool) {
        let (pid, pname, is_res) = {
            let p = self.active_profile();
            (p.id.clone(), p.name.clone(), p.is_resolve())
        };
        let changed = pid != self.active_profile_id;
        self.active_profile_id = pid.clone();
        if is_res {
            let (is_pm, proj) = resolve::parse_resolve_title(&self.active_title);
            if is_pm {
                self.resolve_page = ResolvePage::ProjectManager;
                self.resolve_project = None;
                self.resolve_library = resolve::discover_resolve_library();
            } else if let Some(pn) = proj {
                if self.resolve_page == ResolvePage::ProjectManager {
                    self.resolve_page = ResolvePage::Edit;
                }
                self.resolve_project = Some(pn);
            }
        }
        let tray_label = if is_res {
            format!("FluxPad — Resolve · {}", self.resolve_page.label())
        } else {
            format!("FluxPad — {pname}")
        };
        input::update_tray_tooltip(&tray_label);
        {
            let mut s = self.snap.lock().unwrap();
            s.active_profile_id = pid;
            s.active_profile_name = pname.clone();
            s.active_app_exe = self.active_exe.clone();
            s.active_app_title = self.active_title.clone();
            s.resolve_page = self.resolve_page;
            s.resolve_project = self.resolve_project.clone();
            s.resolve_library = self.resolve_library.clone();
        }
        if show_badge && changed && self.cfg.profile_toast_enabled && self.cfg.overlay_enabled {
            let badge = if is_res {
                format!("Resolve · {}", self.resolve_page.label())
            } else {
                pname
            };
            overlay::show(
                OverlayContent::ProfileBadge { name: badge },
                self.cfg.overlay_opacity,
                true,
                Some(Duration::from_millis(1050)),
            );
        }
        self.wake_if_visible();
    }

    fn handle_cmd(&mut self, cmd: EngineCmd) {
        match cmd {
            EngineCmd::UpdateConfig(mut c) => {
                c.sanitize();
                let was_enabled = self.cfg.enabled;
                self.cfg = c;
                let prefs = win_theme::read_system_prefs();
                overlay::set_style(
                    self.cfg.accent_theme.rgb(prefs.dark),
                    self.cfg.glass_style,
                );
                if was_enabled && !self.cfg.enabled {
                    self.cancel();
                    self.exit_write_words();
                    overlay::hide();
                }
                self.sync_active_profile_ui(false);
            }
            EngineCmd::Execute(a) => self.dispatch(a),
            EngineCmd::RunWorkflow(wf) => self.start_workflow(wf),
            EngineCmd::StartTraining {
                profile_id,
                name,
                action,
            } => {
                self.training = true;
                self.train_profile_id = profile_id;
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
            EngineCmd::EnterWriteWords => self.enter_write_words(),
            EngineCmd::ExitWriteWords => self.exit_write_words(),
            EngineCmd::PreviewRoulette { slots, title } => {
                if slots.is_empty() {
                    return;
                }
                let (mx, my, mw, mh) = input::active_monitor_rect();
                overlay::show(
                    OverlayContent::Roulette {
                        slots,
                        selected: Some(0),
                        pointer_angle: Some(-FRAC_PI_2),
                        radius: self.cfg.roulette_radius,
                        show_labels: self.cfg.roulette_show_labels,
                        anchor: (mx + mw / 2, my + mh / 2),
                        title,
                    },
                    self.cfg.overlay_opacity,
                    true,
                    Some(Duration::from_millis(2200)),
                );
            }
            EngineCmd::PreviewOverlay(kind) => {
                let op = self.cfg.overlay_opacity;
                match kind {
                    OverlayKind::TopDock => overlay::show(
                        OverlayContent::TopDock {
                            selected: 1,
                            shortcuts: self.current_shortcuts(),
                            muted: self.muted,
                        },
                        op,
                        true,
                        Some(Duration::from_millis(1900)),
                    ),
                    OverlayKind::Roulette => {
                        let (slots, title) = self.current_roulette();
                        let (mx, my, mw, mh) = input::active_monitor_rect();
                        overlay::show(
                            OverlayContent::Roulette {
                                slots,
                                selected: Some(0),
                                pointer_angle: Some(-FRAC_PI_2),
                                radius: self.cfg.roulette_radius,
                                show_labels: self.cfg.roulette_show_labels,
                                anchor: (mx + mw / 2, my + mh / 2),
                                title,
                            },
                            op,
                            true,
                            Some(Duration::from_millis(2200)),
                        );
                    }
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
                                custom_label: None,
                            },
                            op,
                            true,
                            Some(Duration::from_millis(1700)),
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
                                custom_label: None,
                            },
                            op,
                            true,
                            Some(Duration::from_millis(1700)),
                        );
                    }
                    OverlayKind::Seek => overlay::show(
                        OverlayContent::Seek {
                            direction: 1,
                            total_seconds: self.cfg.seek_first,
                            custom_text: None,
                        },
                        op,
                        true,
                        Some(Duration::from_millis(1500)),
                    ),
                    OverlayKind::Handwriting => overlay::show(
                        OverlayContent::Handwriting {
                            strokes: vec![],
                            active: vec![],
                            recognized: "Hello FluxPad".into(),
                            progress: 0.65,
                        },
                        op,
                        true,
                        Some(Duration::from_millis(2000)),
                    ),
                    OverlayKind::ProfileBadge => overlay::show(
                        OverlayContent::ProfileBadge {
                            name: self.active_profile().name.clone(),
                        },
                        op,
                        true,
                        Some(Duration::from_millis(1300)),
                    ),
                    OverlayKind::Toast => overlay::show_toast(
                        "FluxPad glass overlay active".into(),
                        false,
                        op,
                        Duration::from_millis(1700),
                    ),
                }
            }
            EngineCmd::RefreshResolveLibrary => {
                self.resolve_library = resolve::discover_resolve_library();
                self.snap.lock().unwrap().resolve_library = self.resolve_library.clone();
                self.wake_if_visible();
            }
            EngineCmd::SetResolvePage(page) => {
                self.resolve_page = page;
                self.sync_resolve_state(true);
            }
            EngineCmd::RestartInput => {
                input::request_reregister();
                self.push_log("Re-registered Raw Input listener".into(), true);
                self.wake_if_visible();
            }
            EngineCmd::RefreshRunningApps => {
                let apps = win_actions::list_running_apps();
                self.snap.lock().unwrap().running_apps = apps;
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
                self.volume = Some(v);
                self.last_level = Some((false, v));
            }
            if let Some(m) = out.muted {
                s.muted = Some(m);
                self.muted = Some(m);
            }
            if let Some(mm) = out.mic_muted {
                s.mic_muted = Some(mm);
                self.mic_muted = Some(mm);
            }
            if let Some(bat) = out.battery {
                s.battery = Some(bat);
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
                overlay::show_toast(
                    out.message,
                    !out.ok,
                    self.cfg.overlay_opacity,
                    Duration::from_millis(if out.ok { 1300 } else { 2200 }),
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
                self.ctrl = input::held(0x11);
                input::set_cursor_freeze(false);
                {
                    let mut s = self.snap.lock().unwrap();
                    s.raw_ok = input::raw_active();
                    s.hook_ok = input::hook_active();
                    s.alt_held = self.alt;
                    s.shift_held = self.shift;
                    s.ctrl_held = self.ctrl;
                    s.live_point = None;
                    s.live_trail.clear();
                    s.active_zone = None;
                    s.active_slot = None;
                    s.roulette_active = false;
                    s.roulette_selected = None;
                }
                self.live_trail.clear();
                overlay::hide();
                self.wake_if_visible();
            }
            RawEvent::ForegroundChanged(info) => {
                if info.exe.eq_ignore_ascii_case("fluxpad.exe") {
                    return;
                }
                let changed_app = !self.active_exe.eq_ignore_ascii_case(&info.exe);
                self.active_exe = info.exe;
                self.active_title = info.title;
                self.sync_active_profile_ui(changed_app);
            }
            RawEvent::ResolvePageKey(page) => {
                if page != self.resolve_page {
                    self.resolve_page = page;
                    self.sync_resolve_state(true);
                }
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
            RawEvent::Modifier {
                alt,
                shift,
                ctrl,
                esc,
            } => {
                let changed = alt != self.alt || shift != self.shift || ctrl != self.ctrl;
                self.alt = alt;
                self.shift = shift;
                self.ctrl = ctrl;
                if esc && self.writing_active {
                    self.exit_write_words();
                }
                if esc {
                    self.pending_shell_action = None;
                }
                if !alt {
                    if let Some((_, fire_at)) = self.pending_shell_action.as_mut() {
                        // Physical Alt released! Wait 40ms for Windows to settle, then launch popup cleanly.
                        let soon = Instant::now() + Duration::from_millis(40);
                        if soon < *fire_at {
                            *fire_at = soon;
                        }
                    }
                }
                if esc || !alt {
                    input::set_cursor_freeze(false);
                    if self.track.is_some()
                        || self.custom_down
                        || self.roulette.is_some()
                        || self.overlay_showing_gesture
                    {
                        self.cancel();
                        self.overlay_showing_gesture = false;
                        if !self.writing_active && self.pending_shell_action.is_none() {
                            overlay::hide();
                        }
                    }
                }
                if changed {
                    let mut s = self.snap.lock().unwrap();
                    s.alt_held = alt;
                    s.shift_held = shift;
                    s.ctrl_held = ctrl;
                    if !alt {
                        s.active_zone = None;
                        s.active_slot = None;
                        s.roulette_active = false;
                        s.roulette_selected = None;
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

    fn centroid(&self) -> Point {
        if self.active_contacts.is_empty() {
            return Point { x: 0.5, y: 0.5 };
        }
        let n = self.active_contacts.len() as f32;
        let sx: f32 = self.active_contacts.values().map(|(p, _)| p.x).sum();
        let sy: f32 = self.active_contacts.values().map(|(p, _)| p.y).sum();
        Point {
            x: sx / n,
            y: sy / n,
        }
    }

    fn handle_contact(&mut self, c: Contact) {
        self.alt = c.alt;
        self.shift = c.shift;
        self.ctrl = c.ctrl;

        let bounds = {
            let entry = self.device_bounds_map.entry(c.device_id).or_insert_with(|| {
                c.bounds.filter(|b| b.valid()).unwrap_or(DeviceBounds {
                    x_min: c.x,
                    x_max: c.x.saturating_add(1),
                    y_min: c.y,
                    y_max: c.y.saturating_add(1),
                })
            });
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

        let device_switched = self.active_device_id != Some(c.device_id);
        if device_switched && c.down && (self.track.is_some() || self.custom_down || self.roulette.is_some()) {
            self.cancel();
            overlay::hide();
        }
        self.active_device_id = Some(c.device_id);

        // Track active fingers for 2-finger centroid + rebase guard!
        self.active_contacts
            .retain(|_, (_, at)| c.time.saturating_duration_since(*at) < Duration::from_millis(160));
        if c.down {
            self.active_contacts.insert(c.id, (p, c.time));
        } else {
            self.active_contacts.remove(&c.id);
        }
        let finger_count = self.active_contacts.len();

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
        } else if self.active_contacts.is_empty() {
            self.live_trail.clear();
        }

        {
            let mut s = self.snap.lock().unwrap();
            s.packets = s.packets.wrapping_add(1);
            s.alt_held = c.alt;
            s.shift_held = c.shift;
            s.ctrl_held = c.ctrl;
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

        // Write words interactive capture mode (throttled ~60 Hz redraw for smooth ink).
        if self.writing_active && self.cfg.enabled {
            if c.alt && c.down {
                input::set_cursor_freeze(true);
                self.writing_commit_at = None;
                if self
                    .writing_stroke_active
                    .last()
                    .map(|q| distance(*q, p) > self.cfg.noise.max(0.001))
                    .unwrap_or(true)
                    && self.writing_stroke_active.len() < 1024
                {
                    self.writing_stroke_active.push(p);
                }
                if self.last_ink_overlay_push.elapsed() >= Duration::from_millis(16) {
                    self.last_ink_overlay_push = Instant::now();
                    self.show_handwriting_overlay(0.0);
                }
                return;
            } else if !c.down && !self.writing_stroke_active.is_empty() {
                let st = std::mem::take(&mut self.writing_stroke_active);
                if !st.is_empty() {
                    self.writing_strokes.push(st);
                }
                if !self.writing_strokes.is_empty() && !self.writing_busy {
                    self.writing_commit_at =
                        Some(Instant::now() + Duration::from_millis(self.cfg.handwriting_commit_ms));
                }
                input::set_cursor_freeze(false);
                self.last_ink_overlay_push = Instant::now();
                self.show_handwriting_overlay(0.0);
                return;
            }
        }

        // --- Active Dynamic Roulette tracking (anti-jitter rebase + hysteresis + 75ms release lock!) ---
        if self.roulette.is_some() {
            let cur = self.centroid();
            if !c.alt || !self.cfg.enabled {
                self.roulette = None;
                input::set_cursor_freeze(false);
                overlay::hide();
                let mut s = self.snap.lock().unwrap();
                s.roulette_active = false;
                s.roulette_selected = None;
                return;
            }
            if finger_count == 0 || (!c.down && c.count == 0) {
                let picked = {
                    let r = self.roulette.as_ref().unwrap();
                    r.pick_on_release(c.time)
                        .and_then(|i| r.slots.get(i).map(|sl| sl.action.clone()))
                };
                self.roulette = None;
                self.blocked = false;
                input::set_cursor_freeze(false);
                let is_submenu = matches!(
                    picked,
                    Some(
                        Action::OpenResolvePageSwitcher
                            | Action::OpenResolveHome
                            | Action::OpenResolveRecentProjects
                            | Action::OpenResolveItem { is_folder: true, .. }
                    )
                );
                let is_shell = picked.as_ref().is_some_and(Self::is_shell_popup);
                if is_shell {
                    overlay::hide_instant();
                } else if !is_submenu {
                    overlay::hide();
                }
                {
                    let mut s = self.snap.lock().unwrap();
                    s.roulette_active = false;
                    s.roulette_selected = None;
                }
                if let Some(act) = picked {
                    self.dispatch(act);
                }
                self.wake_if_visible();
                return;
            }
            let (sel_changed, angle_changed) = self
                .roulette
                .as_mut()
                .unwrap()
                .track_centroid(cur, finger_count, c.time);
            if sel_changed {
                let sel = {
                    let r = self.roulette.as_mut().unwrap();
                    r.last_pointer_push = c.time;
                    r.selected
                };
                self.snap.lock().unwrap().roulette_selected = sel;
                self.update_roulette_overlay();
                self.wake_if_visible();
            } else if angle_changed {
                let should_push = {
                    let r = self.roulette.as_mut().unwrap();
                    if c.time.saturating_duration_since(r.last_pointer_push) >= Duration::from_millis(8) {
                        r.last_pointer_push = c.time;
                        true
                    } else {
                        false
                    }
                };
                if should_push {
                    self.update_roulette_overlay();
                }
            }
            return;
        }

        // --- Check Roulette Trigger (`Alt + 2 fingers` anywhere comfortable OR `Alt + Ctrl + 1 finger`) ---
        if self.cfg.enabled && self.cfg.roulette_enabled && c.alt && !c.shift && c.down {
            let center = self.centroid();
            let comfortable_pad = center.x >= 0.08 && center.x <= 0.92 && center.y >= 0.10 && center.y <= 0.90;
            let trigger_two = self.cfg.roulette_trigger == RouletteTrigger::AltTwoFingers
                && (finger_count >= 2 || c.count >= 2)
                && comfortable_pad;
            let trigger_ctrl =
                self.cfg.roulette_trigger == RouletteTrigger::AltCtrl && c.ctrl;
            if trigger_two || trigger_ctrl {
                self.track = None;
                self.custom_down = false;
                let (slots, title) = self.current_roulette();
                if !slots.is_empty() {
                    let anchor = input::cursor_pos();
                    self.roulette = Some(RouletteState::new(
                        center,
                        finger_count.max(1),
                        anchor,
                        slots.clone(),
                        title.clone(),
                    ));
                    if self.cfg.freeze_cursor_on_alt {
                        input::set_cursor_freeze(true);
                    }
                    {
                        let mut s = self.snap.lock().unwrap();
                        s.roulette_active = true;
                        s.roulette_selected = None;
                    }
                    if self.cfg.overlay_enabled {
                        overlay::show(
                            OverlayContent::Roulette {
                                slots,
                                selected: None,
                                pointer_angle: None,
                                radius: self.cfg.roulette_radius,
                                show_labels: self.cfg.roulette_show_labels,
                                anchor,
                                title,
                            },
                            self.cfg.overlay_opacity,
                            true,
                            None,
                        );
                    }
                    self.wake_if_visible();
                    return;
                }
            }
        }

        // Multi-finger safety when not launching Roulette.
        if c.count > 1 {
            if self.track.is_some() || self.custom_down {
                self.cancel();
                overlay::hide();
            }
            self.blocked = true;
            return;
        }

        if !c.down {
            input::set_cursor_freeze(false);
            if self.custom_down {
                let stroke = std::mem::take(&mut self.drawing);
                self.custom_down = false;
                self.overlay_showing_gesture = false;
                if c.alt && c.shift {
                    self.finish_custom_stroke(stroke);
                } else {
                    overlay::hide();
                }
                self.snap.lock().unwrap().drawing.clear();
            }
            if let Some(t) = self.track.take() {
                let dwelled = t.dwelled
                    || c.time.saturating_duration_since(t.began)
                        >= Duration::from_millis(self.cfg.dwell_ms);
                if c.alt && !c.shift && t.zone == Zone::Top && dwelled && self.cfg.enabled {
                    let act = self.current_shortcuts()[t.selected].clone();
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
            input::set_cursor_freeze(false);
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

        if self.cfg.freeze_cursor_on_alt {
            input::set_cursor_freeze(true);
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

        if self.custom_down {
            self.drawing.clear();
            self.custom_down = false;
            self.overlay_showing_gesture = false;
            self.blocked = true;
            overlay::hide();
            return;
        }

        // Normal Alt + single finger zone interaction.
        let prof_zones = self.active_profile().zones;
        let left_mode = self.active_profile().left_mode;
        let right_mode = self.active_profile().right_mode;
        let bottom_mode = self.active_profile().bottom_mode;
        let top_shortcuts = self.current_shortcuts();

        if self.track.is_none() {
            let zone = prof_zones.at(p);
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
                last_step_y: p.y,
                jkl_state: 0,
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
        let da = 1.0 / (1.0 + 1.0 / (TAU * dt));
        t.speed += da * (speed - t.speed);
        let cutoff = 1.0 + cfg.smoothing * 14.0 + 1.5 * t.speed;
        let alpha = 1.0 / (1.0 + 1.0 / (TAU * cutoff * dt));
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
        let mut selected_slot = None;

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
                    shortcuts: top_shortcuts,
                    muted: self.muted,
                });
            }
            Zone::Left | Zone::Right => {
                let mode = if t.zone == Zone::Left {
                    left_mode
                } else {
                    right_mode
                };
                let level = if p.y <= 0.04 {
                    100
                } else if p.y >= 0.96 {
                    0
                } else {
                    (((1.0 - t.filtered.y) - 0.04) / 0.92 * 100.0)
                        .round()
                        .clamp(0.0, 100.0) as i32
                };
                match mode {
                    SideMode::Brightness | SideMode::Volume => {
                        if t.last_level.is_none_or(|old| {
                            (old - level).abs() >= 1 || ((level == 0 || level == 100) && old != level)
                        }) {
                            t.last_level = Some(level);
                            let is_bright = mode == SideMode::Brightness;
                            action_to_send = Some(if is_bright {
                                Action::BrightnessSet(level)
                            } else {
                                Action::VolumeSet(level)
                            });
                            overlay_update = Some(OverlayContent::Level {
                                brightness: is_bright,
                                value: level as f32 / 100.0,
                                muted: !is_bright && self.muted == Some(true) && level == 0,
                                custom_label: None,
                            });
                        }
                    }
                    SideMode::TimelineZoom => {
                        let dy = t.last_step_y - t.filtered.y;
                        if dy.abs() >= 0.045 {
                            let step = if dy > 0.0 { 1 } else { -1 };
                            t.last_step_y = t.filtered.y;
                            action_to_send = Some(Action::ZoomStep(step));
                            overlay_update = Some(OverlayContent::Level {
                                brightness: false,
                                value: level as f32 / 100.0,
                                muted: false,
                                custom_label: Some("Zoom".into()),
                            });
                        }
                    }
                    SideMode::HorizontalScroll => {
                        let dy = t.last_step_y - t.filtered.y;
                        if dy.abs() >= 0.040 {
                            let step = if dy > 0.0 { -1 } else { 1 };
                            t.last_step_y = t.filtered.y;
                            action_to_send = Some(Action::ScrollH(step));
                            overlay_update = Some(OverlayContent::Level {
                                brightness: false,
                                value: level as f32 / 100.0,
                                muted: false,
                                custom_label: Some("Scroll".into()),
                            });
                        }
                    }
                    SideMode::None => {}
                }
            }
            Zone::Bottom => {
                let dx = t.filtered.x - t.start.x;
                match bottom_mode {
                    BottomMode::MediaSeek => {
                        if dx.abs() >= cfg.movement {
                            let direction = if dx < 0.0 { -1 } else { 1 };
                            if t.next_seek.is_none() {
                                t.seek_dir = direction;
                                t.seek_total = direction * cfg.seek_first;
                                action_to_send = Some(Action::Seek(direction * cfg.seek_first));
                                t.next_seek = Some(
                                    Instant::now() + Duration::from_millis(cfg.seek_interval_ms),
                                );
                                overlay_update = Some(OverlayContent::Seek {
                                    direction,
                                    total_seconds: t.seek_total,
                                    custom_text: None,
                                });
                            }
                        }
                    }
                    BottomMode::FrameStep => {
                        if dx.abs() >= cfg.movement * 0.85 {
                            let direction = if dx < 0.0 { -1 } else { 1 };
                            if t.next_seek.is_none() {
                                t.seek_dir = direction;
                                t.seek_total = direction;
                                let combo = if direction < 0 { "Left" } else { "Right" };
                                action_to_send = Some(Action::Hotkey {
                                    combo: combo.into(),
                                    name: "Frame step".into(),
                                });
                                t.next_seek = Some(Instant::now() + Duration::from_millis(140));
                                overlay_update = Some(OverlayContent::Seek {
                                    direction,
                                    total_seconds: t.seek_total,
                                    custom_text: Some(if direction < 0 {
                                        "-1f".into()
                                    } else {
                                        "+1f".into()
                                    }),
                                });
                            }
                        }
                    }
                    BottomMode::JklShuttle => {
                        let desired: i8 = if dx < -cfg.movement * 1.1 {
                            -1
                        } else if dx > cfg.movement * 1.1 {
                            1
                        } else {
                            0
                        };
                        if desired != t.jkl_state {
                            t.jkl_state = desired;
                            let (key, text) = match desired {
                                -1 => ("J", "Rev (J)"),
                                1 => ("L", "Fwd (L)"),
                                _ => ("K", "Pause (K)"),
                            };
                            action_to_send = Some(Action::Hotkey {
                                combo: key.into(),
                                name: text.into(),
                            });
                            overlay_update = Some(OverlayContent::Seek {
                                direction: if desired == 0 { 1 } else { desired as i32 },
                                total_seconds: 0,
                                custom_text: Some(text.into()),
                            });
                        }
                    }
                    BottomMode::HorizontalScroll => {
                        if dx.abs() >= cfg.movement * 0.8 {
                            let direction = if dx < 0.0 { -1 } else { 1 };
                            if t.next_seek.is_none() {
                                t.seek_dir = direction;
                                action_to_send = Some(Action::ScrollH(direction));
                                t.next_seek = Some(Instant::now() + Duration::from_millis(110));
                                overlay_update = Some(OverlayContent::Seek {
                                    direction,
                                    total_seconds: 0,
                                    custom_text: Some("Scroll".into()),
                                });
                            }
                        }
                    }
                    BottomMode::None => {}
                }
            }
            Zone::Centre => {}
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
        let now = Instant::now();

        if let Some((act, fire_at)) = self.pending_shell_action.clone() {
            if now >= fire_at {
                self.pending_shell_action = None;
                overlay::hide_instant();
                let _ = self.fast_tx.try_send(FastJob::Action(act));
            }
        }

        if let Some(commit_at) = self.writing_commit_at {
            if !self.writing_busy && !self.writing_strokes.is_empty() {
                if now >= commit_at {
                    self.writing_busy = true;
                    self.writing_commit_at = None;
                    let strokes = self.writing_strokes.clone();
                    let aspect = self.active_pad_aspect();
                    let tx = self.ev_tx.clone();
                    self.writing_text = "Recognizing…".into();
                    self.show_handwriting_overlay(1.0);
                    thread::spawn(move || {
                        let res = handwriting::recognize_strokes(&strokes, aspect);
                        let _ = tx.send(UnifiedEvent::InkResult(res));
                    });
                } else {
                    let total = self.cfg.handwriting_commit_ms.max(1) as f32;
                    let rem = commit_at.saturating_duration_since(now).as_millis() as f32;
                    let progress = (1.0 - rem / total).clamp(0.0, 1.0);
                    self.show_handwriting_overlay(progress);
                }
            }
        }

        if !self.enabled_and_alt() {
            return;
        }
        let left_mode = self.active_profile().left_mode;
        let right_mode = self.active_profile().right_mode;
        let bottom_mode = self.active_profile().bottom_mode;
        let top_shortcuts = self.current_shortcuts();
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
                            shortcuts: top_shortcuts,
                            muted: self.muted,
                        });
                    }
                    Zone::Left | Zone::Right => {
                        let mode = if t.zone == Zone::Left {
                            left_mode
                        } else {
                            right_mode
                        };
                        if matches!(mode, SideMode::Brightness | SideMode::Volume) {
                            let is_bright = mode == SideMode::Brightness;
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
                                custom_label: None,
                            });
                        }
                    }
                    _ => (),
                }
            }
            if let Some(ns) = t.next_seek {
                if now >= ns {
                    match bottom_mode {
                        BottomMode::MediaSeek => {
                            let delta = t.seek_dir * self.cfg.seek_repeat;
                            t.seek_total += delta;
                            t.next_seek =
                                Some(now + Duration::from_millis(self.cfg.seek_interval_ms));
                            to_send = Some(Action::Seek(delta));
                            to_overlay = Some(OverlayContent::Seek {
                                direction: t.seek_dir,
                                total_seconds: t.seek_total,
                                custom_text: None,
                            });
                        }
                        BottomMode::FrameStep => {
                            t.seek_total += t.seek_dir;
                            t.next_seek = Some(now + Duration::from_millis(120));
                            let combo = if t.seek_dir < 0 { "Left" } else { "Right" };
                            to_send = Some(Action::Hotkey {
                                combo: combo.into(),
                                name: "Frame step".into(),
                            });
                            to_overlay = Some(OverlayContent::Seek {
                                direction: t.seek_dir,
                                total_seconds: t.seek_total,
                                custom_text: Some(format!("{:+}f", t.seek_total)),
                            });
                        }
                        BottomMode::HorizontalScroll => {
                            t.next_seek = Some(now + Duration::from_millis(110));
                            to_send = Some(Action::ScrollH(t.seek_dir));
                        }
                        _ => t.next_seek = None,
                    }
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
                        if let Some(prof) = self
                            .cfg
                            .profiles
                            .iter_mut()
                            .find(|p| p.id == self.train_profile_id)
                        {
                            prof.gestures.push(tpl.clone());
                        } else {
                            self.cfg.gestures.push(tpl.clone());
                        }
                        let mut s = self.snap.lock().unwrap();
                        s.trained_gesture = Some((self.train_profile_id.clone(), tpl));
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

        let mut candidates: Vec<Template> = self.active_profile().gestures.clone();
        if self.active_profile().id != "global" {
            if let Some(g) = self.cfg.profiles.iter().find(|p| p.id == "global") {
                candidates.extend(g.gestures.clone());
            }
        }
        candidates.extend(self.cfg.gestures.clone());

        let mut scored: Vec<_> = candidates
            .iter()
            .map(|g| (match_score(&stroke, &g.points), g))
            .collect();
        scored.sort_by(|a, b| a.0.total_cmp(&b.0));

        let diag = scored
            .first()
            .map(|(score, g)| (g.name.clone(), *score, g.tolerance, *score <= g.tolerance));
        self.snap.lock().unwrap().last_gesture_diag = diag.clone();

        if let Some((score, g)) = scored.iter().find(|(d, g)| *d <= g.tolerance) {
            let name = g.name.clone();
            let act = g.action.clone();
            self.push_log(format!("Gesture \"{name}\" ({score:.2} ≤ {:.2})", g.tolerance), true);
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
            let msg = if let Some((cname, cscore, ctol, _)) = diag {
                if cscore.is_finite() {
                    format!("No match (closest \"{cname}\" {cscore:.2} > {ctol:.2})")
                } else {
                    "No matching custom gesture".into()
                }
            } else {
                "No matching custom gesture".into()
            };
            self.push_log(msg, false);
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
        self.roulette = None;
        self.blocked = true;
        input::set_cursor_freeze(false);
        let mut s = self.snap.lock().unwrap();
        s.active_zone = None;
        s.active_slot = None;
        s.roulette_active = false;
        s.roulette_selected = None;
        s.drawing.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roulette_supports_one_slot_and_hysteresis() {
        assert_eq!(compute_roulette_selection(0.0, 0.0, 0.005, 1, None), None);
        assert_eq!(compute_roulette_selection(0.0, -0.05, 0.05, 1, None), Some(0));
        assert_eq!(compute_roulette_selection(-0.05, 0.05, 0.07, 1, Some(0)), Some(0));
        // 4-slot wheel: slot 0 at top (-90°), slot 1 at right (0°).
        // Slightly past 45° boundary stays on slot 0 due to 30% hysteresis!
        let ang_50 = (50.0f32 - 90.0).to_radians();
        assert_eq!(
            compute_roulette_selection(ang_50.cos() * 0.1, ang_50.sin() * 0.1, 0.1, 4, Some(0)),
            Some(0)
        );
        // Well past boundary (70°) switches cleanly to slot 1!
        let ang_70 = (70.0f32 - 90.0).to_radians();
        assert_eq!(
            compute_roulette_selection(ang_70.cos() * 0.1, ang_70.sin() * 0.1, 0.1, 4, Some(0)),
            Some(1)
        );
    }

    #[test]
    fn roulette_rebase_prevents_lift_jump() {
        let slots = vec![
            RouletteSlot::new("A", Action::WriteWords),
            RouletteSlot::new("B", Action::ToggleMicMute),
            RouletteSlot::new("C", Action::SnipScreen),
            RouletteSlot::new("D", Action::ClipboardHistory),
        ];
        let t0 = Instant::now();
        let mut r = RouletteState::new(Point { x: 0.5, y: 0.5 }, 2, (0, 0), slots, "Test".into());
        // Spin right -> slot 1 ("B")
        let (sel_ch, ang_ch) = r.track_centroid(Point { x: 0.62, y: 0.5 }, 2, t0);
        assert!(sel_ch && ang_ch);
        assert_eq!(r.selected, Some(1));
        let ang_before = r.pointer_angle;
        assert!(ang_before.is_some());
        // One finger lifts -> centroid teleports sharply downward!
        let (sel_lift, ang_lift) = r.track_centroid(Point { x: 0.62, y: 0.75 }, 1, t0 + Duration::from_millis(80));
        assert!(!sel_lift && !ang_lift);
        // Selection AND pointer angle MUST stay locked on "B" (index 1)!
        assert_eq!(r.selected, Some(1));
        assert_eq!(r.pointer_angle, ang_before);
        assert_eq!(r.pick_on_release(t0 + Duration::from_millis(90)), Some(1));
    }
}
