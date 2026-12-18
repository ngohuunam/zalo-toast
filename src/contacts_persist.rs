//! Durable Danh bạ (contacts) state: enabled flag, panel/bubble mode and
//! bubble positions live OUTSIDE the install directory in
//! `%APPDATA%\zalo-toast\contacts-state.json` so updater replacements of the
//! executable/install folder never drop them. Writes are atomic (tmp file,
//! sync_all, rename); missing/corrupt files fall back to safe defaults, and
//! legacy `.env` values are migrated when the durable file does not exist yet.
//!
//! Pure geometry/selection helpers are platform independent so Linux tests can
//! cover the exact root-cause fix (bubble restore no longer keyed by the
//! selected toast monitor, which defaults to ""/primary).

use crate::contacts_panel_state::PersistMode;
use crate::settings::Settings;
use crate::winpos::{logical_work_area, BubblePositions, SavedBubble, WorkArea};
use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// APPDATA subfolder + file name for durable contacts state.
pub const STATE_DIR: &str = "zalo-toast";
pub const STATE_FILE: &str = "contacts-state.json";
/// Bubble edge length in logical px, matching `contacts_bubble::BUBBLE_SIZE`.
pub const BUBBLE_SIZE: i32 = 44;

/// Last dragged bubble position plus the monitor device it was dropped on.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LastBubble {
    pub device: String,
    pub x: i32,
    pub y: i32,
}

/// Durable contacts state written to `contacts-state.json`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContactsState {
    /// Legacy mirror flag: true = background disabled (tray ✓ cleared).
    #[serde(default)]
    pub contacts_closed: bool,
    /// Persisted panel/bubble mode; `Closed` implies `contacts_closed=true`.
    #[serde(default)]
    pub mode: PersistMode,
    /// Per-monitor saved bubble positions (logical px), kept for rollback and
    /// compatibility with the legacy `.env` map.
    #[serde(default)]
    pub bubble_positions: BubblePositions,
    /// Most recent drop: authoritative for collapse/restart restore.
    #[serde(default)]
    pub last_bubble: Option<LastBubble>,
}

impl Default for ContactsState {
    fn default() -> Self {
        Self {
            contacts_closed: false,
            mode: PersistMode::Bubble,
            bubble_positions: BubblePositions::default(),
            last_bubble: None,
        }
    }
}

impl ContactsState {
    /// `mode` is the source of truth; keep the legacy flag consistent.
    pub fn normalized(mut self) -> Self {
        if self.mode == PersistMode::Closed || self.contacts_closed {
            self.mode = PersistMode::Closed;
            self.contacts_closed = true;
        } else {
            self.contacts_closed = false;
        }
        self
    }
}

/// Values read from the legacy `.env` settings during migration.
#[derive(Clone, Debug, Default)]
pub struct LegacyContacts {
    pub contacts_closed: bool,
    pub bubble_positions: BubblePositions,
    pub selected_monitor: String,
}

impl LegacyContacts {
    pub fn from_settings(settings: &Settings) -> Self {
        Self {
            contacts_closed: settings.contacts_closed,
            bubble_positions: settings.bubble_positions.clone(),
            selected_monitor: settings.monitor.clone(),
        }
    }
}

/// `%APPDATA%\zalo-toast\contacts-state.json` for the given APPDATA root.
pub fn state_path_in(appdata: &Path) -> PathBuf {
    appdata.join(STATE_DIR).join(STATE_FILE)
}

/// Durable state path resolved from APPDATA (never the install directory).
pub fn default_state_path() -> Option<PathBuf> {
    let appdata = std::env::var_os("APPDATA")?;
    if appdata.is_empty() {
        return None;
    }
    Some(state_path_in(Path::new(&appdata)))
}

/// Build durable state from legacy `.env` values (migration).
pub fn from_legacy(legacy: &LegacyContacts) -> ContactsState {
    let mode = if legacy.contacts_closed { PersistMode::Closed } else { PersistMode::Bubble };
    let last_bubble = legacy
        .bubble_positions
        .iter()
        .find(|(device, _)| !legacy.selected_monitor.is_empty() && *device == &legacy.selected_monitor)
        .or_else(|| legacy.bubble_positions.iter().next())
        .map(|(device, b)| LastBubble { device: device.clone(), x: b.x, y: b.y });
    ContactsState {
        contacts_closed: legacy.contacts_closed,
        mode,
        bubble_positions: legacy.bubble_positions.clone(),
        last_bubble,
    }
    .normalized()
}

/// Read the durable state file: missing → `Ok(None)`, corrupt/unreadable → Err.
pub fn load(path: &Path) -> Result<Option<ContactsState>, &'static str> {
    match fs::read_to_string(path) {
        Ok(input) => serde_json::from_str::<ContactsState>(&input)
            .map(|state| Some(state.normalized()))
            .map_err(|_| "File trạng thái Danh bạ hỏng; dùng mặc định an toàn."),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(_) => Err("Không đọc được file trạng thái Danh bạ; dùng mặc định an toàn."),
    }
}

/// Atomic write: temp file beside destination, sync_all, rename. Corrupt
/// existing state never blocks writing a fresh valid state (the caller has
/// already fallen back to a safe default).
pub fn save(path: &Path, state: &ContactsState) -> Result<(), &'static str> {
    let state = state.clone().normalized();
    let body = serde_json::to_string(&state)
        .map_err(|_| "Không mã hóa được trạng thái Danh bạ.")?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|_| "Không tạo được thư mục trạng thái Danh bạ; chưa lưu.")?;
    }
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let name = format!(
        ".{}.{}-{}.tmp",
        path.file_name().and_then(|n| n.to_str()).unwrap_or(STATE_FILE),
        std::process::id(),
        SEQ.fetch_add(1, Ordering::Relaxed)
    );
    let temp = path.with_file_name(name);
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options
        .open(&temp)
        .map_err(|_| "Không tạo được file tạm trạng thái Danh bạ; chưa lưu.")?;
    let result = (|| {
        file.write_all(body.as_bytes())?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
        return Err("Không lưu được file trạng thái Danh bạ; file cũ được giữ nguyên.");
    }
    Ok(())
}

/// Load durable state, migrating legacy `.env` values when the file is
/// missing (and immediately writing the migrated file). A corrupt file yields
/// safe defaults without crashing.
pub fn load_or_migrate(path: &Path, legacy: &LegacyContacts) -> ContactsState {
    match load(path) {
        Ok(Some(state)) => state,
        Ok(None) => {
            let state = from_legacy(legacy);
            let _ = save(path, &state);
            state
        }
        Err(_) => ContactsState::default().normalized(),
    }
}

/// Current monitor in logical px for restore/clamp decisions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MonitorArea {
    pub device: String,
    pub primary: bool,
    pub work: WorkArea,
}

/// Clamp a bubble top-left (logical px) fully inside `work` (44x44).
pub fn clamp_bubble_to(work: WorkArea, x: i32, y: i32) -> (f32, f32) {
    let (left, top, right, bottom) = work;
    let max_x = (right - BUBBLE_SIZE).max(left);
    let max_y = (bottom - BUBBLE_SIZE).max(top);
    (x.clamp(left, max_x) as f32, y.clamp(top, max_y) as f32)
}

/// Default left-dock, vertically centred bubble position in `work`.
pub fn default_bubble_position(work: WorkArea) -> (f32, f32) {
    let (left, top, right, bottom) = work;
    let y = top + (bottom - top - BUBBLE_SIZE) / 2;
    let max_y = (bottom - BUBBLE_SIZE).max(top);
    ((left.min((right - BUBBLE_SIZE).max(left))) as f32, y.clamp(top, max_y) as f32)
}

/// Resolve the bubble restore position from persisted state:
/// 1. `last_bubble` (device + x/y) is authoritative and is clamped to that
///    device's current work area; if that monitor is gone, the saved x/y is
///    clamped into the fallback (selected → primary → first) monitor so the
///    bubble stays visible instead of reverting to the default dock.
/// 2. else a per-monitor entry for the selected device, then for the fallback
///    device, then any saved entry (clamped to its monitor or the fallback).
/// 3. else the default left-dock position on the fallback monitor.
///
/// The selected device is the user's toast-monitor setting (often "" meaning
/// primary) and is NOT trusted as the bubble's own device — fixing the old
/// key mismatch bug where drops saved under `\\.\DISPLAY1` were looked up
/// under "".
pub fn resolve_bubble_position(
    state: &ContactsState,
    selected_device: &str,
    monitors: &[MonitorArea],
) -> (f32, f32) {
    let work_for = |device: &str| monitors.iter().find(|m| m.device == device).map(|m| m.work);
    let fallback_monitor = monitors
        .iter()
        .find(|m| !selected_device.is_empty() && m.device == selected_device)
        .or_else(|| monitors.iter().find(|m| m.primary))
        .or_else(|| monitors.first());
    let fallback_work = fallback_monitor.map(|m| m.work).unwrap_or((0, 0, 1920, 1040));

    if let Some(last) = &state.last_bubble {
        let work = work_for(&last.device).unwrap_or(fallback_work);
        return clamp_bubble_to(work, last.x, last.y);
    }
    if !selected_device.is_empty() {
        if let Some(saved) = state.bubble_positions.get(selected_device) {
            let work = work_for(selected_device).unwrap_or(fallback_work);
            return clamp_bubble_to(work, saved.x, saved.y);
        }
    }
    if let Some(m) = fallback_monitor {
        if let Some(saved) = state.bubble_positions.get(&m.device) {
            return clamp_bubble_to(m.work, saved.x, saved.y);
        }
    }
    if let Some((device, saved)) = state.bubble_positions.iter().next() {
        let work = work_for(device).unwrap_or(fallback_work);
        return clamp_bubble_to(work, saved.x, saved.y);
    }
    default_bubble_position(fallback_work)
}

/// Convert a Win32 physical monitor list (device, primary, physical work
/// area) into logical-px [`MonitorArea`]s using the supplied DPI scale.
pub fn logical_monitors(
    monitors: &[(String, bool, WorkArea)],
    scale: f32,
) -> Vec<MonitorArea> {
    monitors
        .iter()
        .map(|(device, primary, area)| MonitorArea {
            device: device.clone(),
            primary: *primary,
            work: logical_work_area(*area, scale),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contacts_panel_state::{Effect, Mode, PanelState};

    struct Temp(PathBuf);
    impl Temp {
        fn new(tag: &str) -> Self {
            static SEQ: AtomicU64 = AtomicU64::new(0);
            let dir = std::env::temp_dir().join(format!(
                "zrust-contacts-persist-{}-{}-{}-{}",
                tag,
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos(),
                SEQ.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
        fn state_path(&self) -> PathBuf {
            self.0.join("appdata").join(STATE_DIR).join(STATE_FILE)
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn monitors() -> Vec<MonitorArea> {
        vec![
            MonitorArea { device: r"\\.\DISPLAY1".into(), primary: true, work: (0, 0, 1920, 1040) },
            MonitorArea { device: r"\\.\DISPLAY2".into(), primary: false, work: (1920, 0, 3840, 1040) },
        ]
    }

    #[test]
    fn state_path_is_in_appdata_zalo_toast_not_install_dir() {
        let p = state_path_in(Path::new(r"C:\Users\Nam\AppData\Roaming"));
        assert_eq!(p, PathBuf::from(r"C:\Users\Nam\AppData\Roaming").join("zalo-toast").join("contacts-state.json"));
        assert!(!p.starts_with(r"C:\Users\Nam\AppData\Local\ZaloToast"));
    }

    #[test]
    fn roundtrip_positions_enable_mode_and_last_bubble() {
        let temp = Temp::new("roundtrip");
        let path = temp.state_path();
        let mut state = ContactsState {
            contacts_closed: false,
            mode: PersistMode::Panel,
            bubble_positions: BubblePositions::default(),
            last_bubble: Some(LastBubble { device: r"\\.\DISPLAY2".into(), x: 2300, y: 480 }),
        };
        state.bubble_positions.insert(r"\\.\DISPLAY2".into(), SavedBubble { x: 2300, y: 480 });
        save(&path, &state).unwrap();
        let loaded = load(&path).unwrap().unwrap();
        assert_eq!(loaded, state);
        assert_eq!(loaded.mode, PersistMode::Panel);
        assert!(!loaded.contacts_closed);
        assert_eq!(loaded.last_bubble.as_ref().unwrap().device, r"\\.\DISPLAY2");
        // No temp file left behind.
        let leftovers: Vec<_> = fs::read_dir(path.parent().unwrap()).unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
            .collect();
        assert!(leftovers.is_empty(), "atomic rename removes temp file");
    }

    #[test]
    fn corrupt_and_missing_files_are_safe_defaults_without_crash() {
        let temp = Temp::new("corrupt");
        let path = temp.state_path();
        assert_eq!(load(&path).unwrap(), None);
        let legacy = LegacyContacts::default();
        let migrated = load_or_migrate(&path, &legacy);
        assert_eq!(migrated.mode, PersistMode::Bubble);
        assert!(!migrated.contacts_closed);
        assert!(path.exists(), "missing file migrated + written");
        // Corrupt JSON: no panic, safe default (enabled bubble), and a later
        // save recovers the file atomically.
        fs::write(&path, "{ not json").unwrap();
        assert!(load(&path).is_err());
        let fallback = load_or_migrate(&path, &legacy);
        assert_eq!(fallback, ContactsState::default());
        save(&path, &fallback).unwrap();
        assert_eq!(load(&path).unwrap().unwrap(), ContactsState::default());
    }

    #[test]
    fn migrate_legacy_env_closed_enable_positions_and_selected_monitor() {
        let temp = Temp::new("migrate");
        let path = temp.state_path();
        let mut legacy = LegacyContacts {
            contacts_closed: false,
            bubble_positions: BubblePositions::default(),
            selected_monitor: String::new(),
        };
        legacy.bubble_positions.insert(r"\\.\DISPLAY1".into(), SavedBubble { x: 700, y: 300 });
        let migrated = load_or_migrate(&path, &legacy);
        assert_eq!(migrated.mode, PersistMode::Bubble);
        assert!(!migrated.contacts_closed);
        assert_eq!(migrated.bubble_positions.get(r"\\.\DISPLAY1"), Some(&SavedBubble { x: 700, y: 300 }));
        assert_eq!(migrated.last_bubble, Some(LastBubble { device: r"\\.\DISPLAY1".into(), x: 700, y: 300 }));
        assert!(path.exists());

        // Legacy closed=true without a state file → Closed/disabled, ✓ cleared.
        let temp2 = Temp::new("migrate-closed");
        let path2 = temp2.state_path();
        let legacy2 = LegacyContacts {
            contacts_closed: true,
            bubble_positions: BubblePositions::default(),
            selected_monitor: String::new(),
        };
        let migrated2 = load_or_migrate(&path2, &legacy2);
        assert_eq!(migrated2.mode, PersistMode::Closed);
        assert!(migrated2.contacts_closed);
        let mut state = PanelState::from_persisted_mode(migrated2.mode);
        assert_eq!(state.startup(), None);
        assert!(!state.tray_checked());
    }

    #[test]
    fn root_bug_drop_on_display1_restored_with_empty_selected_monitor() {
        // Regression for lock-a trace: drop persisted under \\.\DISPLAY1 while
        // self.monitor ("") is the toast default. Collapse/restart must return
        // to the dragged position, not the default left dock.
        let temp = Temp::new("root-bug");
        let path = temp.state_path();
        let mut state = ContactsState::default();
        state.last_bubble = Some(LastBubble { device: r"\\.\DISPLAY1".into(), x: 700, y: 300 });
        state.bubble_positions.insert(r"\\.\DISPLAY1".into(), SavedBubble { x: 700, y: 300 });
        save(&path, &state).unwrap();
        let loaded = load(&path).unwrap().unwrap();
        let (x, y) = resolve_bubble_position(&loaded, "", &monitors());
        assert_eq!((x, y), (700.0, 300.0), "selected monitor \"\" must not hide the drag position");
        // Same result after a panel round-trip (Open → Collapse).
        let mut ps = PanelState::from_persisted_mode(loaded.mode);
        assert_eq!(ps.startup().unwrap().effect, Effect::ShowBubble);
        let open = ps.bubble_clicked().unwrap();
        assert_eq!(open.effect, Effect::Open);
        assert_eq!(open.persist_mode, PersistMode::Panel);
        let collapse = ps.hide_panel().unwrap();
        assert_eq!(collapse.effect, Effect::Collapse);
        assert_eq!(collapse.persist_mode, PersistMode::Bubble);
        let after = ContactsState { mode: collapse.persist_mode, ..loaded };
        assert_eq!(resolve_bubble_position(&after, "", &monitors()), (700.0, 300.0));
    }

    #[test]
    fn dragged_to_second_monitor_restores_clamped_to_that_monitor() {
        let mut state = ContactsState::default();
        state.last_bubble = Some(LastBubble { device: r"\\.\DISPLAY2".into(), x: 2300, y: 480 });
        // Selected monitor stays primary; bubble must stay on DISPLAY2.
        let (x, y) = resolve_bubble_position(&state, r"\\.\DISPLAY1", &monitors());
        assert_eq!((x, y), (2300.0, 480.0));
        assert!(x >= 1920.0 && x + BUBBLE_SIZE as f32 <= 3840.0);
    }

    #[test]
    fn removed_monitor_position_is_clamped_into_visible_fallback_monitor() {
        let mut state = ContactsState::default();
        state.last_bubble = Some(LastBubble { device: r"\\.\DISPLAY9".into(), x: 3500, y: 900 });
        let only_primary = &monitors()[..1];
        let (x, y) = resolve_bubble_position(&state, "", only_primary);
        assert!(x >= 0.0 && x <= 1920.0 - BUBBLE_SIZE as f32, "x visible: {x}");
        assert!(y >= 0.0 && y <= 1040.0 - BUBBLE_SIZE as f32, "y visible: {y}");
        assert_eq!((x, y), (1920.0 - 44.0, 900.0), "x pulled in, y already visible");
        // Completely outside any monitor with negative-origin fallback.
        let left = vec![MonitorArea { device: "L".into(), primary: true, work: (-1920, 100, 0, 900) }];
        let mut s2 = ContactsState::default();
        s2.last_bubble = Some(LastBubble { device: "gone".into(), x: 50, y: -500 });
        let (x, y) = resolve_bubble_position(&s2, "", &left);
        assert_eq!((x, y), (-44.0, 100.0), "pulled to right edge of left monitor");
    }

    #[test]
    fn dpi_scale_conversion_then_clamp_on_restore() {
        // Physical 2560x1440 work area at 200% DPI → logical 1280x720.
        let areas = logical_monitors(
            &[("D1".into(), true, (0, 0, 2560, 1400))],
            2.0,
        );
        assert_eq!(areas[0].work, (0, 0, 1280, 700));
        let mut state = ContactsState::default();
        state.last_bubble = Some(LastBubble { device: "D1".into(), x: 1100, y: 650 });
        let (x, y) = resolve_bubble_position(&state, "", &areas);
        assert_eq!((x, y), (1100.0, 650.0));
        // Saved logical position beyond the logical work area clamps.
        state.last_bubble = Some(LastBubble { device: "D1".into(), x: 5000, y: 5000 });
        let (x, y) = resolve_bubble_position(&state, "", &areas);
        assert_eq!((x, y), (1280.0 - 44.0, 700.0 - 44.0));
    }

    #[test]
    fn missing_entries_fall_back_to_default_left_dock_per_selected_then_primary() {
        let state = ContactsState::default();
        let (x, y) = resolve_bubble_position(&state, "", &monitors());
        assert_eq!((x, y), (0.0, (1040.0 - 44.0) / 2.0));
        let manual = vec![MonitorArea { device: "P".into(), primary: true, work: (0, 0, 1920, 1040) }];
        let (x, y) = resolve_bubble_position(&state, "", &manual);
        assert_eq!((x, y), (0.0, 498.0));
        // Empty monitor list still yields a finite in-range position.
        let (x, y) = resolve_bubble_position(&state, "", &[]);
        assert!(x.is_finite() && y.is_finite() && x >= 0.0 && y >= 0.0);
    }

    #[test]
    fn per_monitor_positions_without_last_bubble_still_prefer_selected_or_primary() {
        let mut state = ContactsState::default();
        state.bubble_positions.insert(r"\\.\DISPLAY1".into(), SavedBubble { x: 640, y: 320 });
        state.bubble_positions.insert(r"\\.\DISPLAY2".into(), SavedBubble { x: 2000, y: 200 });
        assert_eq!(resolve_bubble_position(&state, "", &monitors()), (640.0, 320.0));
        assert_eq!(resolve_bubble_position(&state, r"\\.\DISPLAY2", &monitors()), (2000.0, 200.0));
    }

    #[test]
    fn panel_mode_persists_and_startup_restores_panel_state() {
        let mut state = PanelState::from_persisted_mode(PersistMode::Panel);
        let start = state.startup().unwrap();
        assert_eq!(start.effect, Effect::Open);
        assert!(start.load, "restored panel loads the directory");
        assert!(!start.focus, "startup restore must not steal focus");
        assert_eq!(state.mode(), Mode::Open);
        assert!(state.tray_checked(), "tray ✓ restored when enabled");
        assert_eq!(start.persist_mode, PersistMode::Panel);
        let collapse = state.hide_panel().unwrap();
        assert_eq!(collapse.effect, Effect::Collapse);
        assert_eq!(collapse.persist_mode, PersistMode::Bubble);
        assert_eq!(state.mode(), Mode::Hidden);
        assert_eq!(state.persisted_mode(), PersistMode::Bubble);
    }
}
