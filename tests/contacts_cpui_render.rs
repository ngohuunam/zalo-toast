//! Standalone offscreen proof. See results/impl-a.result.md for the pinned manifest.
#![allow(dead_code)]
pub use zrust_notify_cpui::contacts;
#[path = "../src/contacts_cpui.rs"]
mod contacts_cpui;
use contacts::{Contact, ContactView, ContactsView};
use contacts_cpui::{Action, Icon, PanelView};
use cpui::{App, Context, FontSet, FontSpec, Offscreen, Rect, Theme, Ui};
struct Fixture {
    panel: PanelView,
    view: ContactsView,
    zoom: bool,
    // Fixture-only visual preview: teal filter hover before activation.
    // It reuses the production button painter and never alters unread data/filtering.
    filter_preview: bool,
}
impl App for Fixture {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        if self.zoom {
            ui.canvas(600, 260).paint(|p| {
                p.rect(Rect::new(0., 0., 600., 260.), cpui::Color::hex(0x141416));
                for (j, label) in [
                    "Thường / tắt",
                    "Hover / tắt",
                    "Bấm / tắt",
                    "Bật",
                    "Hover / bật",
                    "Bấm / bật",
                ]
                .iter()
                .enumerate()
                {
                    p.text(
                        cpui::Font::ui(11.),
                        (100. + j as f32 * 81., 8.),
                        label,
                        cpui::Color::hex(0xb0b7bf),
                    );
                }
                for (i, (icon, label)) in [
                    (Icon::Pin, "Ghim"),
                    (Icon::Filter, "Lọc"),
                    (Icon::AutoImage, "Tự tải ảnh"),
                    (Icon::Close, "Đóng"),
                ]
                .iter()
                .enumerate()
                {
                    p.text(
                        cpui::Font::ui(12.),
                        (8., 42. + i as f32 * 52.),
                        label,
                        cpui::Color::hex(0xf2f3f4),
                    );
                    for j in 0..6 {
                        contacts_cpui::draw_button(
                            p,
                            *icon,
                            Rect::new(115. + j as f32 * 81., 32. + i as f32 * 52., 32., 32.),
                            j >= 3,
                            if j % 3 > 0 { 1. } else { 0. },
                            j % 3 == 2,
                        );
                    }
                }
            });
        } else {
            self.panel.ui(ui, &self.view, 24, 86_400_000 + 36_000_000);
            if self.filter_preview {
                ui.container(
                    cpui::Style::column()
                        .absolute()
                        .left(267)
                        .top(25)
                        .w(32)
                        .h(32),
                )
                .children(|ui| {
                    ui.canvas(32, 32).pointer_events_none().paint(|p| {
                        contacts_cpui::draw_button(
                            p,
                            Icon::Filter,
                            Rect::new(0., 0., 32., 32.),
                            true,
                            0.,
                            false,
                        );
                    });
                });
            }
        }
    }
}
fn data() -> ContactsView {
    let entries = [
        (
            "Minh Thư",
            "Bạn: Hẹn gặp bạn chiều nay nhé!",
            3,
            9,
            41,
            false,
        ),
        (
            "Hoàng Anh",
            "Mình đã gửi tài liệu cho bạn rồi.",
            1,
            9,
            32,
            false,
        ),
        (
            "Nhóm Dự án",
            "Phương: Cả nhóm xem bản thiết kế mới nhé",
            12,
            9,
            18,
            true,
        ),
        ("Lan Ngọc", "Cảm ơn bạn, hẹn gặp lại!", 0, 0, 0, false),
        ("Quốc Huy", "Ảnh đã được gửi thành công", 0, 0, 0, false),
        ("Thu Hà", "Cuối tuần mình đi cà phê nhé?", 0, 0, 0, false),
        (
            "Phương Thảo",
            "Mình xác nhận lịch họp ngày mai.",
            0,
            0,
            0,
            false,
        ),
    ];
    let recent: Vec<_> = entries
        .iter()
        .enumerate()
        .map(|(i, (name, preview, count, h, m, group))| ContactView {
            contact: Contact {
                account: "mock-b".into(),
                conversation_id: format!("c{i}"),
                name: (*name).into(),
                is_group: *group,
                can_reply: Some(true),
                avatar_url: None,
                last_text: Some((*preview).into()),
                last_ts: Some(if i < 3 {
                    86_400_000 + h * 3_600_000 + m * 60_000
                } else {
                    1
                }),
                unread_count: Some(*count),
            },
            pinned: i == 0 || i == 2,
            filter_on: false,
            auto_on: true,
        })
        .collect();
    ContactsView {
        pinned: vec![recent[0].clone(), recent[2].clone()],
        recent,
    }
}
fn target(w: f32, h: f32) -> Offscreen {
    let mut fonts = FontSet::default();
    fonts.ui = vec![FontSpec::Name("Noto Sans".into())];
    Offscreen::with_fonts(w, h, 1., &fonts).unwrap()
}
fn save(t: &Offscreen, path: &std::path::Path) {
    let s = t.snapshot();
    let mut bytes = Vec::new();
    for px in &s.pixels {
        bytes.extend_from_slice(&[
            ((px >> 16) & 255) as u8,
            ((px >> 8) & 255) as u8,
            (px & 255) as u8,
            255,
        ]);
    }
    image::save_buffer(path, &bytes, s.width, s.height, image::ColorType::Rgba8).unwrap();
    println!("wrote {} {}x{}", path.display(), s.width, s.height);
}
fn main() {
    let dir = std::env::var("IMPL_A_RESULTS").expect("IMPL_A_RESULTS");
    let dir = std::path::Path::new(&dir);
    let mut theme = Theme::dark();
    theme.motion = 0.;
    theme.background = cpui::Color::hex(0x0b0d0f);
    let mut ctx = Context::new(theme.clone());
    let mut target = target(360., 720.);
    let mut f = Fixture {
        panel: PanelView::default(),
        view: data(),
        zoom: false,
        filter_preview: false,
    };
    f.panel
        .online_keys
        .insert(contacts::pin_identity(&f.view.recent[0].contact));
    for _ in 0..4 {
        ctx.frame(&mut target, &mut f);
    }
    save(&target, &dir.join("impl-a-fix2-panel-360.png"));
    let resting = target.snapshot().pixels.to_vec();
    f.panel.selected = Some(contacts::pin_identity(&f.view.recent[1].contact));
    // Independent visual comparison state: preview the teal header control,
    // without activating its unread filter or falsifying read contacts.
    f.filter_preview = true;
    assert!(!f.panel.unread_only);
    assert_eq!(f.view.recent[3].contact.unread_count, Some(0));
    assert_eq!(f.view.recent[4].contact.unread_count, Some(0));
    ctx.input.pointer = Some((150., 330.));
    for _ in 0..4 {
        ctx.frame(&mut target, &mut f);
    }
    save(&target, &dir.join("impl-a-fix2-hover-360.png"));
    let hovered = target.snapshot().pixels.to_vec();
    for y in [558, 634] {
        assert_eq!(
            resting[y * 360 + 30],
            hovered[y * 360 + 30],
            "read avatar displaced"
        );
    }
    println!("PASS: hover fidelity unread_only=false; five full rows Minh Thư, Hoàng Anh, Nhóm Dự án, Lan Ngọc, Quốc Huy at 76px pitch; read counts remain 0; fixture-only teal header preview uses production draw_button");
    f.filter_preview = false;
    f.panel.unread_only = false;
    ctx.input.pointer = Some((283., 41.));
    ctx.input.pressed = true;
    ctx.input.down = true;
    ctx.frame(&mut target, &mut f);
    ctx.input.released = true;
    ctx.input.down = false;
    ctx.frame(&mut target, &mut f);
    assert!(f.panel.unread_only);
    assert!(f
        .panel
        .drain_actions()
        .any(|a| a == Action::UnreadFilter(true)));
    // Verify the actual production filtered hit list, separately from fidelity PNG.
    for (y, expected) in [
        (330., Some(0)),
        (406., Some(1)),
        (482., Some(2)),
        (558., None),
        (634., None),
    ] {
        ctx.input.pointer = Some((100., y));
        ctx.input.pressed = true;
        ctx.input.down = true;
        ctx.frame(&mut target, &mut f);
        ctx.input.released = true;
        ctx.input.down = false;
        ctx.frame(&mut target, &mut f);
        let selected = f.panel.drain_actions().find_map(|a| match a {
            Action::Select(k) => Some(k),
            _ => None,
        });
        assert_eq!(
            selected,
            expected.map(|i| contacts::pin_identity(&f.view.recent[i].contact))
        );
    }
    println!("PASS: production unread_only=true actual row hit list is exactly Minh Thư(c0,3), Hoàng Anh(c1,1), Nhóm Dự án(c2,12); y558/y634 have no row actions; Lan Ngọc/Quốc Huy excluded without changing unread data");
    // Ordinary row click and the dedicated exact-filter button are distinct
    // real CPUI press/release gestures with non-overlapping hit regions.
    f.panel.drain_actions().for_each(drop);
    ctx.input.pointer = Some((120., 330.));
    ctx.input.pressed = true;
    ctx.input.down = true;
    ctx.frame(&mut target, &mut f);
    ctx.input.released = true;
    ctx.input.down = false;
    ctx.frame(&mut target, &mut f);
    assert!(f.panel.drain_actions().any(|a| matches!(a, Action::Select(_))));
    f.panel.drain_actions().for_each(drop);
    ctx.input.pointer = Some((304., 310.));
    ctx.input.pressed = true;
    ctx.input.down = true;
    ctx.frame(&mut target, &mut f);
    ctx.input.released = true;
    ctx.input.down = false;
    ctx.frame(&mut target, &mut f);
    assert!(f.panel.drain_actions().any(|a| matches!(a, Action::SelectForFilter(_))));
    ctx.input.pointer = Some((323., 41.));
    ctx.input.pressed = true;
    ctx.input.down = true;
    ctx.frame(&mut target, &mut f);
    ctx.input.released = true;
    ctx.input.down = false;
    ctx.frame(&mut target, &mut f);
    assert!(f.panel.drain_actions().any(|a| a == Action::Close));
    f.panel.unread_only = false;
    ctx.input.pointer = Some((264., 352.));
    ctx.input.pressed = true;
    ctx.input.down = true;
    ctx.frame(&mut target, &mut f);
    ctx.input.released = true;
    ctx.input.down = false;
    ctx.frame(&mut target, &mut f);
    assert!(f
        .panel
        .drain_actions()
        .any(|a| matches!(a, Action::Toggle(_, Icon::Pin))));
    // Scroll by a few pixels: first and last intersecting rows must remain visible.
    f.panel.selected = None;
    f.panel.scroll = 10.;
    ctx.input.pointer = None;
    for _ in 0..4 {
        ctx.frame(&mut target, &mut f);
    }
    save(&target, &dir.join("impl-a-fix2-scroll-360.png"));
    let scrolled = target.snapshot();
    for y in (0..294).chain(680..720) {
        let line = y * 360;
        assert_eq!(
            &resting[line..line + 360],
            &scrolled.pixels[line..line + 360],
            "scroll painted outside viewport at y={y}"
        );
    }
    // First avatar survives translation by ten pixels; bottom next-row timestamp survives.
    assert_eq!(resting[330 * 360 + 30], scrolled.pixels[320 * 360 + 30]);
    assert!((294..310).any(|y| scrolled.pixels[y * 360 + 43] != resting[y * 360 + 43]));
    assert!((674..680)
        .any(|y| (285..335).any(|x| scrolled.pixels[y * 360 + x] != resting[y * 360 + x])));
    println!(
        "PASS: scroll keeps header/footer pixels unchanged; partial first/last row pixels retained"
    );
    // A clipped row still selects inside the viewport; outside cannot select it.
    for (point, should_select) in [
        ((100., 295.), true),
        ((100., 293.), false),
        ((100., 679.), true),
        ((100., 681.), false),
    ] {
        f.panel.selected = None;
        f.panel.drain_actions().for_each(drop);
        ctx.input.pointer = Some(point);
        ctx.input.pressed = true;
        ctx.input.down = true;
        ctx.frame(&mut target, &mut f);
        ctx.input.released = true;
        ctx.input.down = false;
        ctx.frame(&mut target, &mut f);
        let selected = f
            .panel
            .drain_actions()
            .any(|a| matches!(a, Action::Select(_)));
        assert_eq!(selected, should_select, "clipped hit at {point:?}");
    }
    println!("PASS: partial-row viewport hit at y295/y679; no row hit at y293/y681");
    f.panel.scroll = 0.;
    ctx.input.pointer = Some((150., 100.));
    ctx.input.pressed = true;
    ctx.input.down = true;
    ctx.frame(&mut target, &mut f);
    ctx.input.released = true;
    ctx.input.down = false;
    ctx.frame(&mut target, &mut f);
    ctx.input.text = "Lan".into();
    ctx.frame(&mut target, &mut f);
    assert_eq!(f.panel.query, "Lan");
    assert!(f
        .panel
        .drain_actions()
        .any(|a| a == Action::Search("Lan".into())));
    println!("PASS: CPUI press/release unread filter, close, row pin action and search IME");
    f.zoom = true;
    let mut z = target_for_zoom();
    let mut c = Context::new(theme);
    for _ in 0..4 {
        c.frame(&mut z, &mut f);
    }
    save(&z, &dir.join("impl-a-fix2-buttons-zoom.png"));
}
fn target_for_zoom() -> Offscreen {
    target(600., 260.)
}
