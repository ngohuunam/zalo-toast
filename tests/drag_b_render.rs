//! drag-b visual gate: renders REAL CPUI 0.4.0 production widgets offscreen.
#![allow(dead_code)]
#[path = "../src/contacts_bubble.rs"]
mod contacts_bubble;
#[path = "../src/app_icon.rs"]
mod app_icon;
mod contacts { pub use zrust_notify_cpui::contacts::*; }
#[path = "../src/contacts_cpui.rs"]
mod contacts_cpui;
use contacts_bubble::{BubbleView, bubble_tip_ui, bubble_tip_position};
use cpui::{App, Context, FontSet, FontSpec, Offscreen, Theme, Ui};
use std::path::Path;

fn target(w: f32, h: f32, scale: f32) -> Offscreen {
    let mut fonts = FontSet::default();
    fonts.ui = vec![FontSpec::Name("Noto Sans".into())];
    Offscreen::with_fonts(w, h, scale, &fonts).unwrap()
}
fn save(t: &Offscreen, path: &Path) {
    let s = t.snapshot();
    let mut bytes = Vec::new();
    for px in &s.pixels {
        bytes.extend_from_slice(&[((px >> 16) & 255) as u8, ((px >> 8) & 255) as u8, (px & 255) as u8, 255]);
    }
    image::save_buffer(path, &bytes, s.width, s.height, image::ColorType::Rgba8).unwrap();
    println!("wrote {} {}x{}", path.display(), s.width, s.height);
}
struct Bubble(BubbleView);
impl App for Bubble {
    fn ui(&mut self, ui: &mut Ui<'_>) { let _ = self.0.ui(ui, 0); }
}
struct Tip;
impl App for Tip {
    fn ui(&mut self, ui: &mut Ui<'_>) { bubble_tip_ui(ui); }
}
struct Panel(contacts_cpui::PanelView);
impl App for Panel {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        self.0.ui(ui, &zrust_notify_cpui::contacts::ContactsView::default(), 0, 86_400_000 + 36_000_000);
    }
}
fn bubble_frame(dir: &Path, name: &str, setup: impl Fn(&mut Context)) {
    let mut theme = Theme::dark();
    theme.motion = 0.0;
    let mut ctx = Context::new(theme);
    let mut t = target(44.0, 44.0, 4.0);
    let mut app = Bubble(BubbleView::default());
    setup(&mut ctx);
    for _ in 0..3 { ctx.frame(&mut t, &mut app); }
    save(&t, &dir.join(name));
}
#[test]
fn drag_b_render_harness() {
    let Ok(dir) = std::env::var("DRAG_B_RENDER_DIR") else { return; };
    let dir = Path::new(&dir);
    std::fs::create_dir_all(dir).unwrap();
    bubble_frame(dir, "bubble-rest.png", |_| {});
    bubble_frame(dir, "bubble-hover.png", |c| { c.input.pointer = Some((22.0, 22.0)); });
    // Pressed: pointer down inside without moving beyond 4px.
    {
        let mut theme = Theme::dark(); theme.motion = 0.0;
        let mut ctx = Context::new(theme);
        let mut t = target(44.0, 44.0, 4.0);
        let mut app = Bubble(BubbleView::default());
        ctx.input.pointer = Some((22.0, 22.0));
        ctx.input.down = true; ctx.input.pressed = true;
        ctx.frame(&mut t, &mut app);
        ctx.input.pressed = false;
        for _ in 0..3 { ctx.frame(&mut t, &mut app); }
        save(&t, &dir.join("bubble-pressed.png"));
    }
    // Dragging: pressed then moved > 4 logical px → ui.drag_window()/Grabbing frame.
    {
        let mut theme = Theme::dark(); theme.motion = 0.0;
        let mut ctx = Context::new(theme);
        let mut t = target(44.0, 44.0, 4.0);
        let mut app = Bubble(BubbleView::default());
        ctx.input.pointer = Some((10.0, 10.0));
        ctx.input.down = true; ctx.input.pressed = true;
        ctx.frame(&mut t, &mut app);
        ctx.input.pressed = false;
        ctx.input.pointer = Some((26.0, 10.0));
        ctx.frame(&mut t, &mut app);
        save(&t, &dir.join("bubble-dragging.png"));
    }
    // Separate tooltip window content (S2) at 1x logical rendered at 2x.
    {
        let mut theme = Theme::dark(); theme.motion = 0.0;
        let mut ctx = Context::new(theme);
        let mut t = target(contacts_bubble::BUBBLE_TIP_W, contacts_bubble::BUBBLE_TIP_H, 2.0);
        let mut app = Tip;
        for _ in 0..3 { ctx.frame(&mut t, &mut app); }
        save(&t, &dir.join("tooltip.png"));
    }
    // Open contacts panel (production PanelView, real CPUI render).
    {
        let mut theme = Theme::dark(); theme.motion = 0.0;
        theme.background = cpui::Color::hex(0x0b0d0f);
        let mut ctx = Context::new(theme);
        let mut t = target(360.0, 720.0, 1.0);
        let mut app = Panel(Default::default());
        for _ in 0..4 { ctx.frame(&mut t, &mut app); }
        save(&t, &dir.join("panel-open.png"));
    }
    // Tray four colour icons (production app_icon::connection_icon_rgba).
    for (name, icon) in [
        ("tray-green.png", app_icon::ConnectionIcon::Green),
        ("tray-yellow.png", app_icon::ConnectionIcon::Yellow),
        ("tray-red.png", app_icon::ConnectionIcon::Red),
        ("tray-gray.png", app_icon::ConnectionIcon::Gray),
    ] {
        let b = app_icon::connection_icon_rgba(icon, 64).unwrap();
        image::save_buffer(dir.join(name), &b.rgba, b.width, b.height, image::ColorType::Rgba8).unwrap();
        println!("wrote {} {}x{}", name, b.width, b.height);
    }
    // Four tooltip-edge geometry cases (actual production function).
    for (name, bubble, work) in [
        ("left", (0.0, 498.0), (0, 0, 1920, 1040)),
        ("right", (1920.0 - 44.0, 498.0), (0, 0, 1920, 1040)),
        ("top", (0.0, 0.0), (0, 0, 1920, 1040)),
        ("bottom", (0.0, 1040.0 - 44.0), (0, 0, 1920, 1040)),
    ] {
        println!("EDGE {name} {:?}", bubble_tip_position(bubble, work));
    }
}
