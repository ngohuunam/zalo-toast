//! bub-b visual proof: drives the REAL BubbleView through the CPUI 0.4.0
//! forced-down=false drag contract, persists the settled drop position with
//! the production durable-state format, then renders the real production
//! BubbleView / PanelView at the resolved coordinates. Gated by BUB_B_RENDER_DIR.
#![allow(dead_code)]
#[path = "../src/contacts_bubble.rs"]
mod contacts_bubble;
#[path = "../src/app_icon.rs"]
mod app_icon;
mod contacts { pub use zrust_notify_cpui::contacts::*; }
#[path = "../src/contacts_cpui.rs"]
mod contacts_cpui;
use contacts_bubble::BubbleView;
use cpui::{App, Context, FontSet, FontSpec, Offscreen, Theme, Ui};
use std::path::Path;
use zrust_notify_cpui::contacts_panel_state::{Effect, PanelState, PersistMode};
use zrust_notify_cpui::contacts_persist::{self, ContactsState, LastBubble};
use zrust_notify_cpui::winpos::SavedBubble;

fn target(w: f32, h: f32, scale: f32) -> Offscreen {
    let mut fonts = FontSet::default();
    fonts.ui = vec![FontSpec::Name("Noto Sans".into())];
    Offscreen::with_fonts(w, h, scale, &fonts).unwrap()
}

struct DragProbe {
    view: BubbleView,
    now: i64,
    drops: Vec<Option<(f32, f32)>>,
}
impl App for DragProbe {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let _ = self.view.ui(ui, self.now);
        if self.view.take_dropped() {
            self.drops.push(self.view.dropped_at().or_else(|| ui.window_position()));
        }
        self.now += 16;
    }
}

struct Bubble(BubbleView);
impl App for Bubble {
    fn ui(&mut self, ui: &mut Ui<'_>) { let _ = self.0.ui(ui, 0); }
}
struct Panel(contacts_cpui::PanelView);
impl App for Panel {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        self.0.ui(ui, &zrust_notify_cpui::contacts::ContactsView::default(), 0, 86_400_000 + 36_000_000);
    }
}

fn save_canvas(canvas: &[u32], w: u32, h: u32, path: &Path) {
    let bytes: Vec<u8> = canvas.iter().flat_map(|px| {
        [((px >> 16) & 255) as u8, ((px >> 8) & 255) as u8, (px & 255) as u8, 255]
    }).collect();
    image::save_buffer(path, &bytes, w, h, image::ColorType::Rgba8).unwrap();
    println!("wrote {} {}x{}", path.display(), w, h);
}

fn blit(canvas: &mut [u32], cw: u32, src: &[u32], sw: u32, sh: u32, ox: u32, oy: u32) {
    for y in 0..sh {
        for x in 0..sw {
            let cx = ox + x;
            let cy = oy + y;
            if cx < cw && cy < cw {
                let idx = (cy * cw + cx) as usize;
                if idx < canvas.len() {
                    canvas[idx] = src[(y * sw + x) as usize];
                }
            }
        }
    }
}

fn work_canvas(w: u32, h: u32, border: u32) -> Vec<u32> {
    let mut canvas = vec![0x0b0d0fu32; (w * h) as usize];
    for x in 0..w {
        canvas[x as usize] = border;
        canvas[((h - 1) * w + x) as usize] = border;
    }
    for y in 0..h {
        canvas[(y * w) as usize] = border;
        canvas[(y * w + (w - 1)) as usize] = border;
    }
    canvas
}

#[test]
fn bub_b_render_drag_panel_collapse_sequence() {
    let Ok(dir) = std::env::var("BUB_B_RENDER_DIR") else { return; };
    let dir = Path::new(&dir);
    std::fs::create_dir_all(dir).unwrap();

    // 1. Drive the real BubbleView through CPUI 0.4.0's forced down=false.
    let mut theme = Theme::dark();
    theme.motion = 0.0;
    let mut h = cpui_test::Harness::with(
        cpui_test::Setup::new().size(44, 44).theme(theme),
        DragProbe { view: BubbleView::default(), now: 0, drops: Vec::new() },
    );
    h.ctx.set_window_position(Some((0.0, 498.0)));
    for _ in 0..2 { h.frame(); }
    h.press_at((10.0, 10.0));
    let out = h.move_to((22.0, 10.0));
    assert!(out.drag_window);
    h.ctx.input.down = false; // CPUI view.rs:663-667
    h.ctx.set_window_position(Some((0.0, 498.0)));
    h.frame();
    assert!(h.app.drops.is_empty());
    h.ctx.set_window_position(Some((320.0, 300.0)));
    for _ in 0..3 { h.frame(); }
    assert!(h.app.drops.is_empty());
    h.ctx.set_window_position(Some((700.0, 300.0)));
    for _ in 0..20 { h.frame(); }
    assert_eq!(h.app.drops.last().copied(), Some(Some((700.0, 300.0))));
    let dropped = (700.0, 300.0);

    // 2. Save the dropped position in the production durable-state schema
    //    (panel open, as after the click that follows the drag).
    let monitors = contacts_persist::logical_monitors(
        &[("\\\\.\\DISPLAY1".to_string(), true, (0, 0, 2560, 1440))],
        2.0,
    );
    assert_eq!(monitors[0].work, (0, 0, 1280, 720));
    let mut state = ContactsState::default();
    state.mode = PersistMode::Panel;
    state.last_bubble = Some(LastBubble { device: "\\\\.\\DISPLAY1".into(), x: 700, y: 300 });
    state.bubble_positions.insert(
        "\\\\.\\DISPLAY1".into(),
        SavedBubble { x: 700, y: 300 },
    );
    let state_file = dir.join("bub-b-render-state.json");
    contacts_persist::save(&state_file, &state).unwrap();
    let loaded = contacts_persist::load(&state_file).unwrap().unwrap();
    assert_eq!(loaded, state);
    let mut ps = PanelState::from_persisted_mode(loaded.mode);
    let start = ps.startup().unwrap();
    assert_eq!(start.effect, Effect::Open);
    assert!(ps.tray_checked(), "enable state restored");
    let collapse = ps.hide_panel().unwrap();
    assert_eq!(collapse.persist_mode, PersistMode::Bubble);
    let bubble_state = ContactsState { mode: PersistMode::Bubble, ..loaded.clone() };
    let (bx, by) = contacts_persist::resolve_bubble_position(&bubble_state, "", &monitors);
    assert_eq!((bx, by), dropped, "collapse resolves to the dropped position");
    println!("BUB_B_COORDS dropped=({:.0},{:.0}) collapse=({:.0},{:.0}) panel=(0,0)", dropped.0, dropped.1, bx, by);

    let scale = 2.0f32;
    let cw = (1280.0 * scale) as u32;
    let ch = (720.0 * scale) as u32;

    // 3a. Bubble at dropped position.
    {
        let mut theme = Theme::dark();
        theme.motion = 0.0;
        let mut ctx = Context::new(theme);
        let mut t = target(44.0, 44.0, scale);
        let mut app = Bubble(BubbleView::default());
        for _ in 0..3 { ctx.frame(&mut t, &mut app); }
        let snap = t.snapshot();
        let mut canvas = work_canvas(cw, ch, 0x2a2f36);
        blit(&mut canvas, cw, &snap.pixels, snap.width, snap.height,
             (bx * scale) as u32, (by * scale) as u32);
        save_canvas(&canvas, cw, ch, &dir.join("bub-b-render-1-bubble-dragged.png"));
    }

    // 3b. Panel open (production PanelView at work-area origin).
    {
        let mut theme = Theme::dark();
        theme.motion = 0.0;
        theme.background = cpui::Color::hex(0x0b0d0f);
        let mut ctx = Context::new(theme);
        let mut t = target(360.0, 720.0, scale);
        let mut app = Panel(Default::default());
        for _ in 0..4 { ctx.frame(&mut t, &mut app); }
        let snap = t.snapshot();
        let mut canvas = work_canvas(cw, ch, 0x2a2f36);
        blit(&mut canvas, cw, &snap.pixels, snap.width, snap.height, 0, 0);
        save_canvas(&canvas, cw, ch, &dir.join("bub-b-render-2-panel-open.png"));
    }

    // 3c. Bubble collapsed back to the same dropped position.
    {
        let mut theme = Theme::dark();
        theme.motion = 0.0;
        let mut ctx = Context::new(theme);
        let mut t = target(44.0, 44.0, scale);
        let mut app = Bubble(BubbleView::default());
        for _ in 0..3 { ctx.frame(&mut t, &mut app); }
        let snap = t.snapshot();
        let mut canvas = work_canvas(cw, ch, 0x2a2f36);
        blit(&mut canvas, cw, &snap.pixels, snap.width, snap.height,
             (bx * scale) as u32, (by * scale) as u32);
        save_canvas(&canvas, cw, ch, &dir.join("bub-b-render-3-bubble-collapsed.png"));
    }
}
