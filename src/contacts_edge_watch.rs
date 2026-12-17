//! Pure edge-watch logic for the contacts panel (show-b).
//!
//! The watcher polls the cursor ~150 ms ONLY while the panel mode is
//! `Hidden` (background enabled, panel not visible). While `Closed` or
//! `Open` the watcher thread blocks on a condvar and calls no Win32 API,
//! so it costs no CPU. The pure state machine below is testable on Linux;
//! the Win32 wrapper lives in the binary (`src/app.rs`).

use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use crate::contacts_panel_state::Mode;

/// Width of the left-edge activation strip, in physical screen pixels.
pub const EDGE_WIDTH: i32 = 8;
/// Poll interval while the panel is Hidden (cursor query is ~µs).
pub const POLL_MS: u64 = 150;

/// Left-edge hit test in physical pixels.
///
/// - x is measured from the monitor's REAL left edge (`bounds.0`, rcMonitor),
///   not the work-area left: a left-docked taskbar (work.left > bounds.left)
///   must not hide the real screen edge. Inside strip: `[left, left + edge)`.
/// - y must be inside the monitor work area (`work.1 .. work.3`), so the
///   pointer over a bottom/top taskbar does not activate the panel.
pub fn edge_hit(
    bounds: (i32, i32, i32, i32),
    work: (i32, i32, i32, i32),
    point: (i32, i32),
    edge: i32,
) -> bool {
    let edge = edge.max(1);
    point.0 >= bounds.0
        && point.0 < bounds.0.saturating_add(edge)
        && point.1 >= work.1
        && point.1 < work.3
}

/// Pure latch/armed state machine for edge activation.
///
/// - Polls (evaluates `tick`) only in `Hidden`; `Closed`/`Open` return false.
/// - Latch: one push per Hidden episode; after pushing it never pushes again
///   until the mode leaves Hidden.
/// - Armed: entering Hidden (startup, Esc hide, 1s hide) starts DISARMED. A
///   tick where the pointer is outside the zone arms it; only then can a hit
///   push. So escaping while the cursor is still on the edge does not
///   immediately re-open the panel — leave the zone and re-enter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EdgeWatch {
    mode: Mode,
    latch: bool,
    armed: bool,
}

impl Default for EdgeWatch {
    fn default() -> Self {
        Self::new()
    }
}

impl EdgeWatch {
    pub fn new() -> Self {
        EdgeWatch { mode: Mode::Closed, latch: false, armed: false }
    }

    pub fn mode(&self) -> Mode {
        self.mode
    }

    pub fn set_mode(&mut self, mode: Mode) {
        if mode != self.mode {
            self.mode = mode;
            self.latch = false;
            self.armed = false;
        }
    }

    pub fn is_latched(&self) -> bool {
        self.latch
    }

    /// One poll tick with the current edge-hit result. Returns true when the
    /// host must push `ContactsEdgeHover` exactly once.
    pub fn tick(&mut self, hit: bool) -> bool {
        if self.mode != Mode::Hidden {
            self.latch = false;
            self.armed = false;
            return false;
        }
        if !self.armed {
            if hit {
                return false;
            }
            self.armed = true;
            return false;
        }
        if hit && !self.latch {
            self.latch = true;
            return true;
        }
        false
    }
}

struct WatchMirror {
    mode: Mode,
    monitor: String,
    seq: u64,
}

/// Cross-thread mirror of the panel mode + selected monitor. The app thread
/// calls [`set`](Self::set) after every transition; the watcher thread waits
/// on the condvar while the mode is not Hidden.
#[derive(Clone)]
pub struct EdgeWatchHandle {
    inner: Arc<(Mutex<WatchMirror>, Condvar)>,
}

impl EdgeWatchHandle {
    pub fn new(mode: Mode, monitor: &str) -> Self {
        EdgeWatchHandle {
            inner: Arc::new((
                Mutex::new(WatchMirror { mode, monitor: monitor.to_string(), seq: 0 }),
                Condvar::new(),
            )),
        }
    }

    pub fn set(&self, mode: Mode, monitor: &str) {
        let (lock, cv) = &*self.inner;
        let mut g = lock.lock().unwrap_or_else(|p| p.into_inner());
        if g.mode != mode || g.monitor != monitor {
            g.mode = mode;
            g.monitor = monitor.to_string();
            g.seq = g.seq.wrapping_add(1);
            cv.notify_all();
        }
    }

    pub fn snapshot(&self) -> (Mode, String, u64) {
        let (lock, _) = &*self.inner;
        let g = lock.lock().unwrap_or_else(|p| p.into_inner());
        (g.mode, g.monitor.clone(), g.seq)
    }

    /// Blocks (condvar, zero wakeups) until the mode is Hidden, then returns
    /// the monitor and sequence snapshot.
    fn wait_hidden(&self) -> (String, u64) {
        let (lock, cv) = &*self.inner;
        let mut g = lock.lock().unwrap_or_else(|p| p.into_inner());
        loop {
            if g.mode == Mode::Hidden {
                return (g.monitor.clone(), g.seq);
            }
            g = cv.wait(g).unwrap_or_else(|p| p.into_inner());
        }
    }
}

/// Watcher loop (thin thread body). `poll_hit(monitor)` is called ONLY while
/// mode == Hidden, once per [`POLL_MS`]; `push()` is invoked on each accepted
/// edge hit (the caller pushes `AppMsg::ContactsEdgeHover`).
pub fn run_loop<P, F>(handle: &EdgeWatchHandle, mut poll_hit: P, mut push: F)
where
    P: FnMut(&str) -> bool,
    F: FnMut(),
{
    let mut watch = EdgeWatch::new();
    loop {
        let (monitor, seq) = handle.wait_hidden();
        // A new Hidden episode (new generation, including Hidden→Open→Hidden
        // that happened entirely between two polls) always starts disarmed;
        // never inherit latch/armed from an older episode.
        watch = EdgeWatch::new();
        watch.set_mode(Mode::Hidden);
        loop {
            let (mode, cur_monitor, cur_seq) = handle.snapshot();
            if mode != Mode::Hidden || cur_seq != seq {
                watch.set_mode(Mode::Closed);
                break;
            }
            let hit = poll_hit(if cur_monitor.is_empty() { &monitor } else { &cur_monitor });
            // The poll may have blocked long enough for the app to leave
            // Hidden (or switch monitor generation). Discard the stale hit
            // instead of pushing after the mode already moved on.
            let (after_mode, _, after_seq) = handle.snapshot();
            if after_mode != Mode::Hidden || after_seq != seq {
                break;
            }
            if watch.tick(hit) {
                push();
            }
            std::thread::sleep(Duration::from_millis(POLL_MS));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    const BOUNDS: (i32, i32, i32, i32) = (0, 0, 1920, 1080);
    const WORK: (i32, i32, i32, i32) = (0, 0, 1920, 1040);

    #[test]
    fn edge_hit_inside_width_and_x9_outside() {
        for x in 0..8 {
            assert!(edge_hit(BOUNDS, WORK, (x, 500), 8), "x={x}");
        }
        assert!(!edge_hit(BOUNDS, WORK, (8, 500), 8));
        assert!(!edge_hit(BOUNDS, WORK, (9, 500), 8));
        assert!(!edge_hit(BOUNDS, WORK, (-1, 500), 8));
    }

    #[test]
    fn edge_hit_y_outside_work_area_and_bottom_exclusive() {
        assert!(!edge_hit(BOUNDS, WORK, (0, -1), 8));
        assert!(edge_hit(BOUNDS, WORK, (0, 0), 8));
        assert!(edge_hit(BOUNDS, WORK, (7, 1039), 8));
        assert!(!edge_hit(BOUNDS, WORK, (0, 1040), 8), "taskbar below work area excluded");
        assert!(!edge_hit(BOUNDS, WORK, (0, 1080), 8));
    }

    #[test]
    fn edge_hit_negative_monitor_left() {
        let bounds = (-1920, 0, 0, 1080);
        let work = (-1920, 0, 0, 1040);
        for x in -1920..-1912 {
            assert!(edge_hit(bounds, work, (x, 300), 8), "x={x}");
        }
        assert!(!edge_hit(bounds, work, (-1912, 300), 8));
        assert!(!edge_hit(bounds, work, (-1911, 300), 8));
        assert!(!edge_hit(bounds, work, (0, 300), 8));
    }

    #[test]
    fn edge_hit_left_taskbar_uses_real_monitor_edge() {
        // Taskbar on the left, 60px wide: work.left = 60, bounds.left = 0.
        let work = (60, 0, 1920, 1040);
        assert!(edge_hit(BOUNDS, work, (0, 200), 8), "real screen edge activates");
        assert!(edge_hit(BOUNDS, work, (7, 200), 8));
        assert!(!edge_hit(BOUNDS, work, (8, 200), 8));
        assert!(!edge_hit(BOUNDS, work, (64, 200), 8), "inside taskbar, not the edge");
    }

    #[test]
    fn watcher_hidden_hit_pushes_once_latched() {
        let mut w = EdgeWatch::new();
        w.set_mode(Mode::Closed);
        assert!(!w.tick(true), "Closed never pushes");
        w.set_mode(Mode::Open);
        assert!(!w.tick(true), "Open never pushes");
        w.set_mode(Mode::Hidden);
        assert!(!w.tick(false), "first non-hit arms");
        assert!(w.tick(true), "Hidden + hit pushes");
        assert!(w.is_latched());
        assert!(!w.tick(true), "latched: no repeat push");
        assert!(!w.tick(true));
        // Leaving Hidden resets the latch; re-entering Hidden is disarmed.
        w.set_mode(Mode::Open);
        assert!(!w.tick(true));
        w.set_mode(Mode::Hidden);
        assert!(!w.tick(false));
        assert!(w.tick(true), "armed again after Open→Hidden and leave");
    }

    #[test]
    fn watcher_disarmed_after_escape_until_pointer_leaves_zone() {
        let mut w = EdgeWatch::new();
        w.set_mode(Mode::Hidden);
        assert!(!w.tick(false));
        assert!(w.tick(true));
        w.set_mode(Mode::Open);
        // Esc / 1s hide while the pointer is still at the edge: Hidden again,
        // pointer still inside → must NOT re-push.
        w.set_mode(Mode::Hidden);
        for _ in 0..10 {
            assert!(!w.tick(true), "still in zone after hide: disarmed");
        }
        assert!(!w.tick(false), "leave zone arms");
        assert!(w.tick(true), "re-enter zone pushes once");
        assert!(!w.tick(true));
    }

    #[test]
    fn shared_handle_wakes_only_for_hidden_and_run_loop_respects_mode() {
        let polls = Arc::new(AtomicUsize::new(0));
        let pushes = Arc::new(AtomicUsize::new(0));
        let hit = Arc::new(AtomicBool::new(false));
        let handle = EdgeWatchHandle::new(Mode::Closed, "main");
        {
            let handle = handle.clone();
            let polls = polls.clone();
            let pushes = pushes.clone();
            let hit = hit.clone();
            std::thread::spawn(move || {
                run_loop(
                    &handle,
                    |monitor| {
                        assert_eq!(monitor, "main");
                        polls.fetch_add(1, Ordering::SeqCst);
                        hit.load(Ordering::SeqCst)
                    },
                    || {
                        pushes.fetch_add(1, Ordering::SeqCst);
                    },
                );
            });
        }
        std::thread::sleep(Duration::from_millis(POLL_MS * 2));
        assert_eq!(polls.load(Ordering::SeqCst), 0, "Closed: watcher sleeps, no poll");
        handle.set(Mode::Open, "main");
        std::thread::sleep(Duration::from_millis(POLL_MS * 2));
        assert_eq!(polls.load(Ordering::SeqCst), 0, "Open: watcher sleeps, no poll");
        handle.set(Mode::Hidden, "main");
        std::thread::sleep(Duration::from_millis(POLL_MS * 2));
        let n = polls.load(Ordering::SeqCst);
        assert!(n >= 1, "Hidden polls");
        assert_eq!(pushes.load(Ordering::SeqCst), 0, "no hit yet");
        hit.store(true, Ordering::SeqCst);
        std::thread::sleep(Duration::from_millis(POLL_MS * 3));
        assert_eq!(pushes.load(Ordering::SeqCst), 1, "exactly one push (latch)");
        handle.set(Mode::Open, "main");
        std::thread::sleep(Duration::from_millis(POLL_MS * 2));
        let after_open = polls.load(Ordering::SeqCst);
        std::thread::sleep(Duration::from_millis(POLL_MS * 2));
        assert_eq!(polls.load(Ordering::SeqCst), after_open, "Open stops polling");
    }
}
