//! tdh-w2 focused tests for chat hover/repaint, keyboard focus, and the
//! "Thu ve toast" icon geometry. Tests only; production stays untouched.
pub use zrust_notify_cpui::{chat_history, chat_persist, chatwindow, winpos};
use zrust_notify_cpui::chat_history::{ConversationHistory, HistoryMedia, HistoryMessage, HistoryStatus};
use zrust_notify_cpui::chatwindow::ChatVm;
#[path = "../src/chatwindow_cpui.rs"]
mod chatwindow_cpui;
use chatwindow_cpui::{Action, ChatWindowView};
use cpui::{App, Context, FontSet, FontSpec, Offscreen, Theme, Ui};

const W: f32 = 720.0;
const H: f32 = 860.0;
const BG: u32 = 0x232327; // idle button surface

fn locked_photo() -> ChatVm {
    let mut c = ConversationHistory::default();
    c.status = HistoryStatus::Loaded;
    c.loaded_once = true;
    c.messages.push(HistoryMessage {
        msg_id: "photo-1".into(),
        cli_msg_id: String::new(),
        ts: 1_797_739_200_000,
        text: String::new(),
        sender_name: "Lan".into(),
        from_uid: "u-1".into(),
        is_self: false,
        is_group: true,
        msg_type: "image".into(),
        media: Some(HistoryMedia {
            href: "https://cdn.example/locked-photo.jpg?sig=synthetic".into(),
            thumb: String::new(),
            width: 1200,
            height: 800,
        }),
        deleted: false,
        is_action: false,
        source: "history".into(),
        quote: None,
    });
    ChatVm::from_history("synthetic-account", "locked-group", "Nhóm khóa", &c, true, false, false)
}

fn empty_vm() -> ChatVm {
    let mut c = ConversationHistory::default();
    c.status = HistoryStatus::Loaded;
    c.loaded_once = true;
    ChatVm::from_history("synthetic-account", "conv-1", "Nhóm", &c, true, true, true)
        .with_storage(5, 4096)
}

struct Fx {
    vm: ChatVm,
    view: ChatWindowView,
}
impl App for Fx {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        self.view.ui(ui, &self.vm, 1_797_739_200_000);
    }
}

struct Harness {
    target: Offscreen,
    ctx: Context,
    fx: Fx,
}
impl Harness {
    fn new(vm: ChatVm, view: ChatWindowView) -> Self {
        let mut fonts = FontSet::default();
        fonts.ui = vec![FontSpec::Name("Noto Sans".into())];
        let target = Offscreen::with_fonts(W, H, 1., &fonts).unwrap();
        let mut theme = Theme::dark();
        theme.motion = 0.;
        Harness {
            target,
            ctx: Context::new(theme),
            fx: Fx { vm, view },
        }
    }
    fn frame(&mut self, pointer: Option<(f32, f32)>, down: bool, pressed: bool) -> Vec<u32> {
        self.ctx.input.pointer = pointer;
        self.ctx.input.down = down;
        self.ctx.input.pressed = pressed;
        self.ctx.input.released = false;
        self.ctx.frame(&mut self.target, &mut self.fx);
        self.ctx.input.pressed = false;
        self.target.snapshot().pixels.clone()
    }
}

fn roi_changed(a: &[u32], b: &[u32], w: u32, r: (u32, u32, u32, u32)) -> bool {
    let (x0, y0, x1, y1) = r;
    for y in y0..y1 {
        for x in x0..x1 {
            let i = (y * w + x) as usize;
            if a.get(i) != b.get(i) {
                return true;
            }
        }
    }
    false
}

#[test]
fn tdh_w2_chat_header_buttons_have_distinct_hover_press_focus_styles() {
    // Geometry of the header buttons at 720x860; each rect is (x, y, w, h).
    let buttons = [
        (Action::ToggleSave, (320u32, 16, 468, 48)),
        (Action::Minimize, (476, 16, 608, 48)),
        (Action::Close, (616, 16, 700, 48)),
        (Action::ToggleMenu, (286, 16, 314, 48)),
    ];
    let mut h = Harness::new(empty_vm(), ChatWindowView::default());
    h.frame(None, false, false);
    let idle = h.target.snapshot().pixels.clone();
    for (action, rect) in buttons {
        let center = ((rect.0 + rect.2) as f32 / 2.0, (rect.1 + rect.3) as f32 / 2.0);
        let hover_px = h.frame(Some(center), false, false);
        assert_eq!(h.fx.view.hover, Some(action.clone()), "hit-test must report {action:?}");
        assert!(
            roi_changed(&idle, &hover_px, W as u32, rect),
            "{action:?} must visibly change style on hover"
        );
        let press_px = h.frame(Some(center), true, true);
        assert!(
            roi_changed(&hover_px, &press_px, W as u32, rect),
            "{action:?} pressed style must differ from hover"
        );
        // Focus style must also be distinct from idle/hover/press.
        let mut focused = Harness::new(empty_vm(), ChatWindowView::default());
        focused.fx.view.set_focus(Some(action.clone()));
        let focus_px = focused.frame(None, false, false);
        assert!(
            roi_changed(&idle, &focus_px, W as u32, rect),
            "{action:?} focus style must be visible"
        );
        assert!(
            roi_changed(&hover_px, &focus_px, W as u32, rect),
            "{action:?} focus style must differ from hover"
        );
        assert!(
            roi_changed(&press_px, &focus_px, W as u32, rect),
            "{action:?} focus style must differ from pressed"
        );
    }
}

#[test]
fn tdh_w2_chat_canvas_must_request_repaint_on_pointer_move_between_buttons() {
    let mut h = Harness::new(empty_vm(), ChatWindowView::default());
    // Frame with pointer over Lưu local, then move to Thu về toast without clicking.
    h.frame(Some((394.0, 32.0)), false, false);
    h.ctx.input.pointer = Some((542.0, 32.0));
    assert!(
        h.ctx.pointer_moved(),
        "moving between custom-painted chat buttons must request a CPUI redraw (track_pointer/hover_changed)"
    );
}

#[test]
fn tdh_w2_chat_keyboard_tab_must_reach_header_buttons() {
    let mut h = Harness::new(empty_vm(), ChatWindowView::default());
    h.frame(None, false, false);
    assert!(h.fx.view.focus.is_none(), "no button focused before Tab");
    h.ctx.input.keys.push(cpui::Key::Tab);
    h.frame(None, false, false);
    h.ctx.input.keys.clear();
    assert!(
        h.fx.view.focus.is_some(),
        "Tab must move keyboard focus to a chat window button (focus-visible state)"
    );
}

fn find_download_chip_point(h: &mut Harness) -> (f32, f32) {
    for y in (80..320).step_by(2) {
        for x in (20..700).step_by(2) {
            h.frame(Some((x as f32, y as f32)), false, false);
            if h.fx.view.hover == Some(Action::Download(0)) {
                // First hit on the 60x18 chip is its top-left; use its center.
                return (x as f32 + 30.0, y as f32 + 9.0);
            }
        }
    }
    panic!("locked group's visible download chip must be hover-targetable");
}

#[test]
fn tdh_w2_chat_download_chip_must_have_hover_press_focus_feedback() {
    let mut h = Harness::new(locked_photo(), ChatWindowView::default());
    let p = find_download_chip_point(&mut h);
    let chip_roi = ((p.0 - 32.0).max(0.0) as u32, (p.1 - 12.0).max(0.0) as u32, (p.0 + 32.0) as u32, (p.1 + 14.0) as u32);
    h.frame(None, false, false);
    let idle = h.target.snapshot().pixels.clone();
    let hover = h.frame(Some(p), false, false);
    assert_eq!(h.fx.view.hover, Some(Action::Download(0)));
    assert!(
        roi_changed(&idle, &hover, W as u32, chip_roi),
        "download chip must visibly change style on hover"
    );
    let pressed = h.frame(Some(p), true, true);
    assert!(
        roi_changed(&hover, &pressed, W as u32, chip_roi),
        "download chip pressed style must differ from hover"
    );
    let mut focused = Harness::new(locked_photo(), ChatWindowView::default());
    focused.fx.view.set_focus(Some(Action::Download(0)));
    let focus = focused.frame(None, false, false);
    assert!(
        roi_changed(&idle, &focus, W as u32, chip_roi),
        "download chip focus style must be visible"
    );
}

#[test]
fn tdh_w2_minimize_toast_icon_must_match_vector_spec_geometry() {
    // "Thu ve toast" button rect at 720x860 is x=476..608, y=16..48.
    // Spec: 24x24 icon cell at btn.x+4,btn.y+4; 16x16 vector at cell.x+4,cell.y+4.
    let mut h = Harness::new(empty_vm(), ChatWindowView::default());
    h.frame(None, false, false);
    let px = h.target.snapshot().pixels.clone();
    let x0 = 480u32;
    let y0 = 20u32;
    let x1 = 501u32; // stop before the label at btn.x+26=502
    let y1 = 44u32;
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (u32::MAX, u32::MAX, 0u32, 0u32);
    let mut ink = 0u32;
    for y in y0..y1 {
        for x in x0..x1 {
            let c = px[(y * W as u32 + x) as usize] & 0xFFFFFF;
            let r = (c >> 16) & 255;
            let g = (c >> 8) & 255;
            let b = c & 255;
            // Button fill is 0x232327; any brighter/teal ink belongs to the icon.
            if c != BG && (r as u16 + g as u16 + b as u16) > 160 {
                ink += 1;
                min_x = min_x.min(x);
                max_x = max_x.max(x);
                min_y = min_y.min(y);
                max_y = max_y.max(y);
            }
        }
    }
    assert!(ink > 10, "minimize-toast icon must render visible vector ink (found {ink} px)");
    let bw = max_x - min_x + 1;
    let bh = max_y - min_y + 1;
    let cx = (min_x + max_x) as f32 / 2.0;
    let cy = (min_y + max_y) as f32 / 2.0;
    let expected_cx = 492.0f32; // center of button/icon cell
    let expected_cy = 32.0f32;
    assert!(
        (4..=8).contains(&bw) && (3..=7).contains(&bh),
        "icon ink bbox must match 16px viewBox-24 vector spec (expected ~7x5 px, got {bw}x{bh}, bbox=({min_x},{min_y})..({max_x},{max_y}), ink={ink})"
    );
    assert!(
        (cx - expected_cx).abs() <= 1.5 && (cy - expected_cy).abs() <= 1.5,
        "icon must be optically centered in the 24x24 cell at ({expected_cx},{expected_cy}); got center ({cx},{cy}), bbox=({min_x},{min_y})..({max_x},{max_y})"
    );
    assert!(
        min_x >= x0 && max_x < x1 && min_y >= y0 && max_y < y1,
        "icon must stay inside its 24x24 cell"
    );
}
