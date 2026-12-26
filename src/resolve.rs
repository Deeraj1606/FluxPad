//! Deep DaVinci Resolve integration (works on both Free & Studio editions, Windows 10 & 11).
//! - Reads `dblist.conf` and `recentprojects.conf` dynamically for ANY user's Project Library.
//! - Scans `Resolve Projects/Users/<user>/Projects/` to classify real **folders** (no `Project.db`)
//!   vs **projects** (`Project.db`), sorted by actual recency (recentprojects rank + newest `Project.db` mtime).
//! - Exposes the **top 5 recent folders**, **top 3 recent projects**, and per-folder project lists.
//! - Defines all 7 DaVinci Resolve workspace pages + Project Manager (`Home`) with crisp, practical defaults.

use crate::core::{Action, RouletteSlot};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub enum ResolvePage {
    ProjectManager,
    Media,
    Cut,
    Edit,
    Fusion,
    Color,
    Fairlight,
    Deliver,
}

impl ResolvePage {
    pub const WORKSPACE_PAGES: [Self; 7] = [
        Self::Media,
        Self::Cut,
        Self::Edit,
        Self::Fusion,
        Self::Color,
        Self::Fairlight,
        Self::Deliver,
    ];

    pub const ALL: [Self; 8] = [
        Self::ProjectManager,
        Self::Media,
        Self::Cut,
        Self::Edit,
        Self::Fusion,
        Self::Color,
        Self::Fairlight,
        Self::Deliver,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::ProjectManager => "Home",
            Self::Media => "Media",
            Self::Cut => "Cut",
            Self::Edit => "Edit",
            Self::Fusion => "Fusion",
            Self::Color => "Color",
            Self::Fairlight => "Fairlight",
            Self::Deliver => "Deliver",
        }
    }

    pub fn hotkey(self) -> Option<&'static str> {
        match self {
            Self::ProjectManager => Some("Shift+1"),
            Self::Media => Some("Shift+2"),
            Self::Cut => Some("Shift+3"),
            Self::Edit => Some("Shift+4"),
            Self::Fusion => Some("Shift+5"),
            Self::Color => Some("Shift+6"),
            Self::Fairlight => Some("Shift+7"),
            Self::Deliver => Some("Shift+8"),
        }
    }

    pub fn from_shift_digit(vk: u32) -> Option<Self> {
        match vk {
            0x31 => Some(Self::ProjectManager), // Shift+1
            0x32 => Some(Self::Media),          // Shift+2
            0x33 => Some(Self::Cut),            // Shift+3
            0x34 => Some(Self::Edit),           // Shift+4
            0x35 => Some(Self::Fusion),         // Shift+5
            0x36 => Some(Self::Color),          // Shift+6
            0x37 => Some(Self::Fairlight),      // Shift+7
            0x38 => Some(Self::Deliver),        // Shift+8
            _ => None,
        }
    }

    pub fn default_shortcuts(self) -> [Action; 4] {
        let hk = |n: &str, c: &str| Action::Hotkey {
            combo: c.into(),
            name: n.into(),
        };
        match self {
            Self::ProjectManager => [
                Action::SwitchResolvePage(Self::Edit),
                Action::SwitchResolvePage(Self::Color),
                hk("New project", "Ctrl+N"),
                hk("Find", "Ctrl+F"),
            ],
            Self::Media => [
                hk("Import", "Ctrl+I"),
                hk("New bin", "Ctrl+Shift+N"),
                hk("Mark in", "I"),
                hk("Mark out", "O"),
            ],
            Self::Cut => [
                hk("Split", "Ctrl+B"),
                hk("Smart ins", "F9"),
                hk("Append", "F10"),
                hk("Undo", "Ctrl+Z"),
            ],
            Self::Edit => [
                hk("Blade", "B"),
                hk("Undo", "Ctrl+Z"),
                hk("Marker", "M"),
                hk("Fit", "Shift+Z"),
            ],
            Self::Fusion => [
                hk("Add tool", "Shift+Space"),
                hk("Fit view", "Ctrl+F"),
                hk("Play", "Space"),
                hk("Undo", "Ctrl+Z"),
            ],
            Self::Color => [
                hk("Serial", "Alt+S"),
                hk("Grab still", "Ctrl+Alt+G"),
                hk("Bypass", "Shift+D"),
                hk("Undo", "Ctrl+Z"),
            ],
            Self::Fairlight => [
                hk("Split", "Ctrl+B"),
                hk("Marker", "M"),
                hk("Undo", "Ctrl+Z"),
                hk("Fit", "Shift+Z"),
            ],
            Self::Deliver => [
                hk("Mark in", "I"),
                hk("Mark out", "O"),
                hk("Fit", "Shift+Z"),
                Action::SwitchResolvePage(Self::Edit),
            ],
        }
    }

    pub fn default_roulette(self) -> Vec<RouletteSlot> {
        let hk = |n: &str, c: &str| Action::Hotkey {
            combo: c.into(),
            name: n.into(),
        };
        let sw = || RouletteSlot::new("Pages", Action::OpenResolvePageSwitcher);
        match self {
            // Home uses dynamic folder/project slots computed from disk; these are fallback slots if library is empty.
            Self::ProjectManager => vec![
                RouletteSlot::new("New project", hk("New project", "Ctrl+N")),
                RouletteSlot::new("Find", hk("Find project", "Ctrl+F")),
                sw(),
            ],
            Self::Media => vec![
                RouletteSlot::new("Import", hk("Import media", "Ctrl+I")),
                RouletteSlot::new("New bin", hk("New bin", "Ctrl+Shift+N")),
                RouletteSlot::new("Mark in", hk("Mark in", "I")),
                RouletteSlot::new("Mark out", hk("Mark out", "O")),
                sw(),
            ],
            Self::Cut => vec![
                RouletteSlot::new("Split", hk("Split clip", "Ctrl+B")),
                RouletteSlot::new("Insert", hk("Smart insert", "F9")),
                RouletteSlot::new("Append", hk("Append clip", "F10")),
                RouletteSlot::new("Ripple del", hk("Ripple delete", "Shift+Delete")),
                sw(),
            ],
            Self::Edit => vec![
                RouletteSlot::new("Blade", hk("Blade tool", "B")),
                RouletteSlot::new("Select", hk("Selection tool", "A")),
                RouletteSlot::new("Split", hk("Split clip", "Ctrl+B")),
                RouletteSlot::new("Ripple del", hk("Ripple delete", "Shift+Delete")),
                RouletteSlot::new("Marker", hk("Add marker", "M")),
                sw(),
            ],
            Self::Fusion => vec![
                RouletteSlot::new("Add tool", hk("Select tool", "Shift+Space")),
                RouletteSlot::new("Fit view", hk("Fit viewer", "Ctrl+F")),
                RouletteSlot::new("Play", hk("Play / Pause", "Space")),
                RouletteSlot::new("Undo", hk("Undo", "Ctrl+Z")),
                sw(),
            ],
            Self::Color => vec![
                RouletteSlot::new("Serial", hk("Serial node", "Alt+S")),
                RouletteSlot::new("Parallel", hk("Parallel node", "Alt+P")),
                RouletteSlot::new("Grab still", hk("Grab still", "Ctrl+Alt+G")),
                RouletteSlot::new("Bypass", hk("Bypass grade", "Shift+D")),
                RouletteSlot::new("Split view", hk("Split screen", "Ctrl+Alt+W")),
                sw(),
            ],
            Self::Fairlight => vec![
                RouletteSlot::new("Split", hk("Split audio", "Ctrl+B")),
                RouletteSlot::new("Marker", hk("Add marker", "M")),
                RouletteSlot::new("Range", hk("Range tool", "R")),
                RouletteSlot::new("Undo", hk("Undo", "Ctrl+Z")),
                sw(),
            ],
            Self::Deliver => vec![
                RouletteSlot::new("Mark in", hk("Mark in", "I")),
                RouletteSlot::new("Mark out", hk("Mark out", "O")),
                RouletteSlot::new("Fit", hk("Fit timeline", "Shift+Z")),
                RouletteSlot::new("To Edit", Action::SwitchResolvePage(Self::Edit)),
                sw(),
            ],
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ResolvePageConfig {
    pub shortcuts: Vec<Action>,
    pub roulette: Vec<RouletteSlot>,
}

impl ResolvePageConfig {
    pub fn for_page(page: ResolvePage) -> Self {
        Self {
            shortcuts: page.default_shortcuts().to_vec(),
            roulette: page.default_roulette(),
        }
    }

    pub fn sanitize(&mut self, page: ResolvePage) {
        if self.shortcuts.is_empty() {
            self.shortcuts = page.default_shortcuts().to_vec();
        }
        while self.shortcuts.len() < 4 {
            self.shortcuts.push(Action::None);
        }
        self.shortcuts.truncate(4);
        if self.roulette.is_empty() {
            self.roulette = page.default_roulette();
        }
        if self.roulette.len() > 12 {
            self.roulette.truncate(12);
        }
    }
}

pub fn default_resolve_pages() -> HashMap<String, ResolvePageConfig> {
    let mut map = HashMap::new();
    for page in ResolvePage::ALL {
        map.insert(page_key(page).to_string(), ResolvePageConfig::for_page(page));
    }
    map
}

pub fn page_key(page: ResolvePage) -> &'static str {
    match page {
        ResolvePage::ProjectManager => "home",
        ResolvePage::Media => "media",
        ResolvePage::Cut => "cut",
        ResolvePage::Edit => "edit",
        ResolvePage::Fusion => "fusion",
        ResolvePage::Color => "color",
        ResolvePage::Fairlight => "fairlight",
        ResolvePage::Deliver => "deliver",
    }
}

/// Parses DaVinci Resolve window titles:
/// - `"Project Manager"` -> `(true, None)`
/// - `"DaVinci Resolve - Nanban Da"` -> `(false, Some("Nanban Da"))`
pub fn parse_resolve_title(title: &str) -> (bool, Option<String>) {
    let t = title.trim();
    if t.to_ascii_lowercase().contains("project manager") {
        return (true, None);
    }
    if let Some(rest) = t.strip_prefix("DaVinci Resolve - ") {
        let proj = rest.trim();
        if !proj.is_empty() {
            return (false, Some(proj.to_string()));
        }
    }
    if let Some(rest) = t.strip_prefix("DaVinci Resolve Studio - ") {
        let proj = rest.trim();
        if !proj.is_empty() {
            return (false, Some(proj.to_string()));
        }
    }
    (false, None)
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ResolveEntry {
    pub name: String,
    pub folder: String,
    pub is_folder: bool,
    pub project_count: usize,
    pub modified_secs: u64,
    pub recent_rank: Option<usize>,
}

#[derive(Clone, Debug, Default)]
pub struct ResolveLibrary {
    pub library_root: Option<PathBuf>,
    pub top_folders: Vec<ResolveEntry>,
    pub recent_projects: Vec<ResolveEntry>,
    pub projects_in_folder: HashMap<String, Vec<ResolveEntry>>,
    pub all_projects_count: usize,
}

impl ResolveLibrary {
    /// Builds the dynamic Home/Project Manager Roulette slots:
    /// - If folders exist: **top 5 recent folders** + `Recent` switcher (or up to 3 recent projects if no folders).
    /// - Always includes `Find` and `Pages` switcher? Keep it super lean & focused!
    pub fn home_roulette_slots(&self) -> Vec<RouletteSlot> {
        let mut slots = Vec::new();
        if !self.top_folders.is_empty() {
            for f in self.top_folders.iter().take(5) {
                slots.push(RouletteSlot::new(
                    &f.name,
                    Action::OpenResolveItem {
                        name: f.name.clone(),
                        folder: String::new(),
                        is_folder: true,
                    },
                ));
            }
            if !self.recent_projects.is_empty() {
                slots.push(RouletteSlot::new("Recent", Action::OpenResolveRecentProjects));
            }
        } else {
            for p in self.recent_projects.iter().take(3) {
                slots.push(RouletteSlot::new(
                    &p.name,
                    Action::OpenResolveItem {
                        name: p.name.clone(),
                        folder: p.folder.clone(),
                        is_folder: false,
                    },
                ));
            }
        }
        if slots.is_empty() {
            return ResolvePage::ProjectManager.default_roulette();
        }
        slots
    }

    pub fn recent_projects_slots(&self) -> Vec<RouletteSlot> {
        let mut slots: Vec<RouletteSlot> = self
            .recent_projects
            .iter()
            .take(3)
            .map(|p| {
                RouletteSlot::new(
                    &p.name,
                    Action::OpenResolveItem {
                        name: p.name.clone(),
                        folder: p.folder.clone(),
                        is_folder: false,
                    },
                )
            })
            .collect();
        if !self.top_folders.is_empty() {
            slots.push(RouletteSlot::new("Folders", Action::OpenResolveHome));
        }
        slots
    }

    pub fn folder_projects_slots(&self, folder: &str) -> Vec<RouletteSlot> {
        let mut slots = Vec::new();
        if let Some(list) = self.projects_in_folder.get(folder) {
            for p in list.iter().take(6) {
                slots.push(RouletteSlot::new(
                    &p.name,
                    Action::OpenResolveItem {
                        name: p.name.clone(),
                        folder: folder.to_string(),
                        is_folder: false,
                    },
                ));
            }
        }
        slots.push(RouletteSlot::new("Back", Action::OpenResolveHome));
        slots
    }
}

pub fn page_switcher_slots() -> Vec<RouletteSlot> {
    ResolvePage::WORKSPACE_PAGES
        .iter()
        .map(|&p| RouletteSlot::new(p.label(), Action::SwitchResolvePage(p)))
        .collect()
}

fn mtime_secs(p: &Path) -> u64 {
    fs::metadata(p)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn newest_project_db_mtime(dir: &Path, depth: usize) -> (u64, usize) {
    if depth > 4 {
        return (0, 0);
    }
    let db = dir.join("Project.db");
    if db.exists() {
        return (mtime_secs(&db), 1);
    }
    let mut best = mtime_secs(dir);
    let mut count = 0usize;
    if let Ok(entries) = fs::read_dir(dir) {
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                let (m, c) = newest_project_db_mtime(&p, depth + 1);
                if c > 0 {
                    best = best.max(m);
                    count += c;
                }
            }
        }
    }
    (best, count)
}

fn resolve_prefs_dir() -> Option<PathBuf> {
    let appdata = std::env::var_os("APPDATA")?;
    Some(
        PathBuf::from(appdata)
            .join("Blackmagic Design")
            .join("DaVinci Resolve")
            .join("Preferences"),
    )
}

fn unescape_dblist_path(raw: &str) -> PathBuf {
    // Resolve escapes drive colon in dblist.conf on Windows, e.g. `C\Users\...` -> `C:\Users\...`
    if raw.len() >= 2 && raw.as_bytes()[0].is_ascii_alphabetic() && raw.as_bytes()[1] == b'\\' {
        let mut s = String::with_capacity(raw.len() + 1);
        s.push(raw.as_bytes()[0] as char);
        s.push(':');
        s.push_str(&raw[1..]);
        PathBuf::from(s)
    } else {
        PathBuf::from(raw)
    }
}

fn parse_dblist_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Some(prefs) = resolve_prefs_dir() {
        let dblist = prefs.join("dblist.conf");
        if let Ok(content) = fs::read_to_string(&dblist) {
            for line in content.lines() {
                let parts: Vec<&str> = line.split(':').collect();
                if parts.len() >= 2 && line.to_ascii_uppercase().contains("DISK") {
                    let path = unescape_dblist_path(parts[1].trim());
                    if path.exists() {
                        roots.push(path);
                    }
                }
            }
        }
        let default_lib = prefs
            .parent()
            .map(|p| p.join("Support").join("Resolve Project Library"));
        if let Some(dl) = default_lib {
            if dl.exists() && !roots.contains(&dl) {
                roots.push(dl);
            }
        }
    }
    roots
}

/// Parses `recentprojects.conf` returning `(project_name, folder_name)` in most-recent-first order.
fn parse_recent_projects() -> Vec<(String, String)> {
    let mut out = Vec::new();
    let Some(prefs) = resolve_prefs_dir() else {
        return out;
    };
    let path = prefs.join("recentprojects.conf");
    let Ok(content) = fs::read_to_string(&path) else {
        return out;
    };
    for line in content.lines() {
        let t = line.trim();
        if t.is_empty() {
            continue;
        }
        // Format: disk:<Db>:<Db>:<RelPath>:<ProjectName>:<FolderName>:<UUID>
        let parts: Vec<&str> = t.split(':').collect();
        if parts.len() >= 6 {
            let proj = parts[4].trim().to_string();
            let folder = parts[5].trim().to_string();
            if !proj.is_empty() {
                out.push((proj, folder));
            }
        }
    }
    out
}

pub fn discover_resolve_library() -> ResolveLibrary {
    let mut lib = ResolveLibrary::default();
    let recent_order = parse_recent_projects();

    let recent_project_rank = |name: &str, folder: &str| -> Option<usize> {
        recent_order
            .iter()
            .position(|(p, f)| p.eq_ignore_ascii_case(name) && f.eq_ignore_ascii_case(folder))
    };
    let recent_folder_rank = |folder: &str| -> Option<usize> {
        recent_order
            .iter()
            .position(|(_, f)| !f.is_empty() && f.eq_ignore_ascii_case(folder))
    };

    let roots = parse_dblist_roots();
    let Some(root) = roots.into_iter().next() else {
        return lib;
    };
    let users_dir = root.join("Resolve Projects").join("Users");
    let Ok(users) = fs::read_dir(&users_dir) else {
        return lib;
    };
    // Prefer `guest` or first user directory with a `Projects` subfolder.
    let mut projects_dir: Option<PathBuf> = None;
    for u in users.flatten() {
        let cand = u.path().join("Projects");
        if cand.is_dir() {
            let is_guest = u.file_name().to_string_lossy().eq_ignore_ascii_case("guest");
            if is_guest {
                projects_dir = Some(cand);
                break;
            }
            if projects_dir.is_none() {
                projects_dir = Some(cand);
            }
        }
    }
    let Some(pdir) = projects_dir else {
        return lib;
    };
    lib.library_root = Some(pdir.clone());

    let mut folders = Vec::new();
    let mut all_projects = Vec::new();

    if let Ok(entries) = fs::read_dir(&pdir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with('.') {
                continue;
            }
            let db = path.join("Project.db");
            if db.exists() {
                // Root-level project
                let m = mtime_secs(&db);
                let rr = recent_project_rank(&name, "");
                all_projects.push(ResolveEntry {
                    name,
                    folder: String::new(),
                    is_folder: false,
                    project_count: 1,
                    modified_secs: m,
                    recent_rank: rr,
                });
            } else {
                // Folder containing projects (or empty folder)
                let (newest_m, count) = newest_project_db_mtime(&path, 1);
                let rr = recent_folder_rank(&name);
                folders.push(ResolveEntry {
                    name: name.clone(),
                    folder: name.clone(),
                    is_folder: true,
                    project_count: count,
                    modified_secs: newest_m,
                    recent_rank: rr,
                });

                let mut inside = Vec::new();
                if let Ok(sub) = fs::read_dir(&path) {
                    for se in sub.flatten() {
                        let sp = se.path();
                        let sdb = sp.join("Project.db");
                        if sp.is_dir() && sdb.exists() {
                            let pname = se.file_name().to_string_lossy().to_string();
                            let pm = mtime_secs(&sdb);
                            let prr = recent_project_rank(&pname, &name);
                            let item = ResolveEntry {
                                name: pname,
                                folder: name.clone(),
                                is_folder: false,
                                project_count: 1,
                                modified_secs: pm,
                                recent_rank: prr,
                            };
                            inside.push(item.clone());
                            all_projects.push(item);
                        }
                    }
                }
                inside.sort_by(|a, b| {
                    b.modified_secs
                        .cmp(&a.modified_secs)
                        .then_with(|| a.recent_rank.unwrap_or(999).cmp(&b.recent_rank.unwrap_or(999)))
                });
                lib.projects_in_folder.insert(name, inside);
            }
        }
    }

    // Sort folders by newest activity (project DB mtime) then recentprojects rank.
    folders.sort_by(|a, b| {
        b.modified_secs
            .cmp(&a.modified_secs)
            .then_with(|| a.recent_rank.unwrap_or(999).cmp(&b.recent_rank.unwrap_or(999)))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    folders.truncate(5);
    lib.top_folders = folders;

    // Sort projects by recentprojects.conf rank first, then newest mtime.
    all_projects.sort_by(|a, b| {
        a.recent_rank
            .unwrap_or(999)
            .cmp(&b.recent_rank.unwrap_or(999))
            .then_with(|| b.modified_secs.cmp(&a.modified_secs))
    });
    lib.all_projects_count = all_projects.len();
    all_projects.truncate(3);
    lib.recent_projects = all_projects;

    lib
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_titles_and_pages() {
        assert_eq!(parse_resolve_title("Project Manager"), (true, None));
        assert_eq!(
            parse_resolve_title("DaVinci Resolve - Nanban Da"),
            (false, Some("Nanban Da".into()))
        );
        assert_eq!(
            parse_resolve_title("DaVinci Resolve Studio - Reel 4"),
            (false, Some("Reel 4".into()))
        );
        assert_eq!(ResolvePage::from_shift_digit(0x36), Some(ResolvePage::Color));
        assert_eq!(ResolvePage::from_shift_digit(0x32), Some(ResolvePage::Media));
    }

    #[test]
    fn unescape_windows_dblist() {
        assert_eq!(
            unescape_dblist_path(r"C\Users\DRJ\Resolve"),
            PathBuf::from(r"C:\Users\DRJ\Resolve")
        );
    }

    #[test]
    fn discover_local_resolve_library() {
        let lib = discover_resolve_library();
        // On machines with DaVinci Resolve installed, returns real folders/projects.
        if lib.library_root.is_some() {
            assert!(lib.top_folders.len() <= 5);
            assert!(lib.recent_projects.len() <= 3);
        }
    }
}
