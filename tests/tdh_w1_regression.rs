//! tdh-w1 focused regressions for locked group media clicks and chat link state.
pub use zrust_notify_cpui::{chat_history, chat_persist, chatwindow, image_viewer, winpos};
use zrust_notify_cpui::chat_history::{ConversationHistory, HistoryMedia, HistoryMessage, HistoryStatus};
use zrust_notify_cpui::chatwindow::ChatVm;
#[path = "../src/chatwindow_cpui.rs"]
mod chatwindow_cpui;
use chatwindow_cpui::{Action, ChatWindowView};
use cpui::{App, Context, FontSet, FontSpec, Offscreen, Theme, Ui};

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

struct Fx {
    vm: ChatVm,
    view: ChatWindowView,
}
impl App for Fx {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        self.view.ui(ui, &self.vm, 1_797_739_200_000);
    }
}

#[test]
fn tdh_w1_locked_group_photo_chip_click_emits_download_with_message_index() {
    let mut fonts = FontSet::default();
    fonts.ui = vec![FontSpec::Name("Noto Sans".into())];
    let mut target = Offscreen::with_fonts(720., 860., 1., &fonts).unwrap();
    let mut theme = Theme::dark();
    theme.motion = 0.;
    let mut ctx = Context::new(theme);
    let mut fx = Fx { vm: locked_photo(), view: ChatWindowView::default() };

    // Locate the visible download chip by its production hover hit-test
    // instead of duplicating wrapped-text geometry in the test.
    let mut point = None;
    'scan: for y in (80..320).step_by(2) {
        for x in (20..700).step_by(2) {
            ctx.input.pointer = Some((x as f32, y as f32));
            ctx.frame(&mut target, &mut fx);
            if fx.view.hover == Some(Action::Download(0)) {
                point = Some((x as f32, y as f32));
                break 'scan;
            }
        }
    }
    let point = point.expect("locked group's visible download chip must be hover-targetable");
    eprintln!("download chip scan point: {point:?}");
    ctx.input.pointer = Some(point);
    ctx.input.down = true;
    ctx.input.pressed = true;
    ctx.frame(&mut target, &mut fx);
    ctx.input.pressed = false;
    ctx.input.released = true;
    ctx.input.down = false;
    ctx.frame(&mut target, &mut fx);

    let action = fx.view.drain_actions().find(|a| *a == Action::Download(0));
    assert!(
        action.is_some(),
        "locked group must still route the media chip click to Download(0)"
    );
    let message = &fx.vm.messages[0];
    assert_eq!(
        zrust_notify_cpui::chatwindow::download_command(message),
        Some(zrust_notify_cpui::chatwindow::MediaAction::Download {
            href: "https://cdn.example/locked-photo.jpg?sig=synthetic".into(),
            title: "locked-photo.jpg".into(),
        }),
        "the clicked message must preserve its href into the download command"
    );
}

#[test]
fn tdh_w1_locked_group_download_chip_must_show_hover_feedback() {
    let mut fonts = FontSet::default();
    fonts.ui = vec![FontSpec::Name("Noto Sans".into())];
    let mut target = Offscreen::with_fonts(720., 860., 1., &fonts).unwrap();
    let mut theme = Theme::dark();
    theme.motion = 0.;
    let mut ctx = Context::new(theme);
    let mut fx = Fx { vm: locked_photo(), view: ChatWindowView::default() };

    // Find a point that production hit-testing maps to the download chip.
    let mut point = None;
    'scan: for y in (80..320).step_by(2) {
        for x in (20..700).step_by(2) {
            ctx.input.pointer = Some((x as f32, y as f32));
            ctx.frame(&mut target, &mut fx);
            if fx.view.hover == Some(Action::Download(0)) {
                point = Some((x as f32, y as f32));
                break 'scan;
            }
        }
    }
    let (px, py) = point.expect("locked group's visible download chip must be hover-targetable");

    ctx.input.pointer = None;
    ctx.frame(&mut target, &mut fx);
    let resting = target.snapshot();
    let resting_pixels = resting.pixels.clone();

    ctx.input.pointer = Some((px, py));
    ctx.frame(&mut target, &mut fx);
    let hovered = target.snapshot();

    let x0 = (px as u32).saturating_sub(20).min(hovered.width);
    let y0 = (py as u32).saturating_sub(6).min(hovered.height);
    let x1 = (px as u32 + 20).min(hovered.width);
    let y1 = (py as u32 + 6).min(hovered.height);
    let mut changed = false;
    for y in y0..y1 {
        for x in x0..x1 {
            let i = (y * hovered.width + x) as usize;
            if resting_pixels.get(i) != hovered.pixels.get(i) {
                changed = true;
                break;
            }
        }
        if changed { break; }
    }
    assert!(changed, "hovering the locked-group download chip must produce visible hover feedback");
}
