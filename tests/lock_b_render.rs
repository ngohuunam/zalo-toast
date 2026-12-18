//! lock-b visual evidence: renders REAL CPUI production widgets (BubbleView /
//! PanelView) placed at coordinates resolved by the production durable-state
//! resolver for persisted states (bubble dragged position after collapse;
//! panel reopened at startup). Gated by LOCK_B_RENDER_DIR.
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

fn target(w: f32, h: f32, scale: f32) -> Offscreen {
    let mut fonts = FontSet::default();
    fonts.ui = vec![FontSpec::Name("Noto Sans".into())];
    Offscreen::with_fonts(w, h, scale, &fonts).unwrap()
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
fn lock_b_render_persist_states() {
    let Ok(dir) = std::env::var("LOCK_B_RENDER_DIR") else { return; };
    let dir = Path::new(&dir);
    std::fs::create_dir_all(dir).unwrap();

    // Logical work area 1280x720 (physical 2560x1440 at 200% DPI).
    let monitors = contacts_persist::logical_monitors(
        &[("\\\\.\\DISPLAY1".to_string(), true, (0, 0, 2560, 1440))],
        2.0,
    );
    assert_eq!(monitors[0].work, (0, 0, 1280, 720));
    assert_eq!(monitors[0].device, "\\\\.\\DISPLAY1");

    let mut state = ContactsState::default();
    state.mode = zrust_notify_cpui::contacts_panel_state::PersistMode::Panel;
    state.last_bubble = Some(LastBubble { device: "\\\\.\\DISPLAY1".into(), x: 820, y: 420 });
    state.bubble_positions.insert(
        "\\\\.\\DISPLAY1".into(),
        zrust_notify_cpui::winpos::SavedBubble { x: 820, y: 420 },
    );
    let state_file = dir.join("contacts-state.json");
    contacts_persist::save(&state_file, &state).unwrap();
    let loaded = contacts_persist::load(&state_file).unwrap().unwrap();
    assert_eq!(loaded, state, "durable round-trip");

    // Startup with persisted panel mode opens the panel, tray ✓ restored.
    let mut ps = PanelState::from_persisted_mode(loaded.mode);
    let start = ps.startup().unwrap();
    assert_eq!(start.effect, Effect::Open);
    assert!(start.load);
    assert!(ps.tray_checked(), "tray ✓ restored from durable enable state");
    println!("ENABLE_TRAY_CHECKED={}", ps.tray_checked());
    let panel_pos = monitors[0].work;

    // Collapse returns to Bubble mode; bubble resolves to the dragged position
    // even with selected monitor "" (toast monitor default).
    let collapse = ps.hide_panel().unwrap();
    assert_eq!(collapse.persist_mode, PersistMode::Bubble);
    let bubble_state = ContactsState { mode: PersistMode::Bubble, ..loaded.clone() };
    let (bx, by) = contacts_persist::resolve_bubble_position(&bubble_state, "", &monitors);
    assert_eq!((bx, by), (820.0, 420.0), "collapse uses dragged bubble position");
    println!("BUBBLE_POSITION={bx},{by}");

    let scale = 2.0f32;
    let cw = (1280.0 * scale) as u32;
    let ch = (720.0 * scale) as u32;

    // Bubble content rendered by the real production BubbleView, blitted at
    // the resolved logical position on the work-area canvas.
    {
        let mut theme = Theme::dark(); theme.motion = 0.0;
        let mut ctx = Context::new(theme);
        let mut t = target(44.0, 44.0, scale);
        let mut app = Bubble(BubbleView::default());
        for _ in 0..3 { ctx.frame(&mut t, &mut app); }
        let snap = t.snapshot();
        let mut canvas = work_canvas(cw, ch, 0x2a2f36);
        blit(&mut canvas, cw, &snap.pixels, snap.width, snap.height,
             (bx * scale) as u32, (by * scale) as u32);
        save_canvas(&canvas, cw, ch, &dir.join("lock-b-render-bubble.png"));
    }

    // Panel content rendered by the real production PanelView at the restored
    // panel placement (work-area top-left, logical) after a panel-state startup.
    {
        let mut theme = Theme::dark(); theme.motion = 0.0;
        theme.background = cpui::Color::hex(0x0b0d0f);
        let mut ctx = Context::new(theme);
        let mut t = target(360.0, 720.0, scale);
        let mut app = Panel(Default::default());
        for _ in 0..4 { ctx.frame(&mut t, &mut app); }
        let snap = t.snapshot();
        let mut canvas = work_canvas(cw, ch, 0x2a2f36);
        blit(&mut canvas, cw, &snap.pixels, snap.width, snap.height,
             (panel_pos.0 as f32 * scale) as u32, (panel_pos.1 as f32 * scale) as u32);
        save_canvas(&canvas, cw, ch, &dir.join("lock-b-render-panel.png"));
    }
    let _ = contacts_persist::state_path_in(dir);
}
