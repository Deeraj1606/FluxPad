use serde::{Deserialize, Serialize};
use std::path::PathBuf;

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
}

impl Action {
    pub fn label(&self) -> String {
        match self {
            Action::Launch { program, .. } => {
                if program.trim().is_empty() {
                    "Open app".into()
                } else if program.to_lowercase().contains("antigravity") {
                    "Antigravity".into()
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
}

impl Default for Config {
    fn default() -> Self {
        let mut shortcuts = vec![
            Action::Launch {
                program: String::new(),
                args: vec![],
            },
            Action::Pause,
            Action::ToggleMute,
            Action::Screenshot,
        ];
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            let exe = PathBuf::from(local).join("Programs/antigravity/Antigravity.exe");
            if exe.exists() {
                shortcuts[0] = Action::Launch {
                    program: exe.to_string_lossy().into(),
                    args: vec![],
                };
            }
        }
        Self {
            seek_first: 5,
            seek_repeat: 3,
            seek_interval_ms: 480,
            dwell_ms: 65,
            zones: Zones::default(),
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
            shortcuts,
            gestures: vec![],
            enabled: true,
            overlay_enabled: true,
            toast_enabled: true,
            overlay_opacity: 0.90,
        }
    }
}

impl Config {
    pub fn sanitize(&mut self) {
        self.seek_first = self.seek_first.clamp(1, 60);
        self.seek_repeat = self.seek_repeat.clamp(1, 60);
        self.seek_interval_ms = self.seek_interval_ms.clamp(100, 5000);
        self.dwell_ms = self.dwell_ms.clamp(0, 300);
        self.zones.left = self.zones.left.clamp(0.02, 0.80);
        self.zones.right = self.zones.right.clamp(0.02, (0.92 - self.zones.left).max(0.02));
        self.zones.top = self.zones.top.clamp(0.02, 0.80);
        self.zones.bottom = self.zones.bottom.clamp(0.02, (0.92 - self.zones.top).max(0.02));
        self.movement = self.movement.clamp(0.01, 0.5);
        self.noise = self.noise.clamp(0.0, 0.049);
        self.smoothing = self.smoothing.clamp(0.05, 1.0);
        self.volume_step = self.volume_step.clamp(1, 100);
        self.brightness_step = self.brightness_step.clamp(1, 100);
        self.forward_seconds = self.forward_seconds.clamp(1, 600);
        self.overlay_opacity = self.overlay_opacity.clamp(0.45, 1.0);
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
        if let Ok(mut cfg) = serde_json::from_str::<Config>(&raw) {
            cfg.sanitize();
            if cfg.valid() {
                return cfg;
            }
        }
    }
    // Migrate from legacy AltTrackpadRust settings once if present.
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
    std::fs::rename(&tmp, &p).map_err(|e| e.to_string())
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

// Resample by arc length, preserve orientation, normalize translation and scale.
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
        assert_eq!(cfg.zones.left, 0.15);
    }
}
