// Test-only CPUI projection of the real contacts view/state, not a GDI screenshot.
use super::*;

struct ContactsFixture(NotifyApp);
impl App for ContactsFixture {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let (view, failed, loading, status) = {
            let d = self.0.contacts.lock().unwrap();
            let pins = self.0.popup_mgr.pinned_conversations().into_iter().collect();
            (d.view("", &pins, &|c| (
                self.0.filter_prefs.enabled(&c.account, &c.popup_key()),
                self.0.image_prefs.enabled(&c.account, &c.popup_key()),
            )), d.page_failed(), d.is_loading(), d.load_status_line())
        };
        ui.column().w_fill().p(16.0).gap(12.0).children(|ui| {
            ui.heading("Danh bạ");
            for (title, rows) in [("Đã ghim", view.pinned), ("Gần đây", view.recent)] {
                ui.heading(title);
                for row in rows {
                    ui.card().w_fill().p(12.0).gap(8.0).children(|ui| {
                        ui.text(&row.contact.name);
                        ui.row().gap(12.0).children(|ui| {
                            for (label, on) in [("Ghim", row.pinned), ("Lọc", row.filter_on), ("Tải ảnh", row.auto_on)] {
                                ui.text(format!("{label}: {}", if on { "BẬT" } else { "TẮT" }));
                            }
                        });
                    });
                }
            }
            if failed {
                ui.card().w_fill().p(12.0).gap(8.0).children(|ui| {
                    ui.text("Chưa tải hết danh bạ");
                    ui.text(&status);
                    if ui.button("Thử lại").clicked() { self.0.retry_contacts_directory(); }
                });
            } else if loading {
                ui.text(&status);
            }
        });
    }
}

fn capture(app: &mut ContactsFixture, name: &str) {
    let mut context = static_context();
    let mut target = Offscreen::new_transparent(720.0, 500.0, 1.0).unwrap();
    for _ in 0..4 { context.frame(&mut target, app); }
    save_render(&target, name);
}

#[test]
fn click_g3_render_contacts_states() {
    use zrust_notify_cpui::contacts::{LoadErrorKind, LoadState};
    let mut app = clickb_app_bound(7);
    app.observe_contact(&Message::display_only("work", "off", "Nguyễn Hoài An", "An", "Xin chào", "off", false, 2));
    let on = clickb_contact(&app);
    // Pick the original live group explicitly: search order is most-recent first.
    let on = app.contacts.lock().unwrap().search("").into_iter().find(|c| c.conversation_id == "live").unwrap_or(on);
    app.popup_mgr.set_pinned_conversations(vec![zrust_notify_cpui::contacts::pin_identity(&on)]);
    app.filter_prefs.set("work", &on.popup_key(), true).unwrap();
    app.image_prefs.set("work", &on.popup_key(), true).unwrap();
    {
        let d = app.contacts.lock().unwrap();
        let pins = app.popup_mgr.pinned_conversations().into_iter().collect();
        let v = d.view("", &pins, &|c| (app.filter_prefs.enabled("work", &c.popup_key()), app.image_prefs.enabled("work", &c.popup_key())));
        assert!(v.pinned[0].pinned && v.pinned[0].filter_on && v.pinned[0].auto_on);
        assert!(!v.recent[0].pinned && !v.recent[0].filter_on && !v.recent[0].auto_on);
    }
    let mut fixture = ContactsFixture(app);
    capture(&mut fixture, "click-h-render-toggles.png");
    assert!(fixture.0.contacts.lock().unwrap().start_load(7, "work"));
    fixture.0.apply_contacts_page(7, Err(zrust_notify_cpui::contacts::LoadFailure { kind: LoadErrorKind::EndpointMissing, message: "HTTP 404".into() }));
    capture(&mut fixture, "click-h-render-before-retry.png");
    let mut h = ToastHarness::with(ToastSetup::new().size(720, 500), fixture);
    for _ in 0..4 { h.frame(); }
    h.click(ToastRole::Button, "Thử lại");
    h.frame();
    assert_eq!(h.app.0.contacts.lock().unwrap().load_state(), &LoadState::Loading);
    capture(&mut h.app, "click-h-render-loading.png");
    // Consume the genuine loopback loader failure, keeping all existing rows.
    let deadline = Instant::now() + Duration::from_secs(5);
    while h.app.0.contacts.lock().unwrap().is_loading() && Instant::now() < deadline {
        for msg in h.app.0.bus.drain() {
            if let AppMsg::ContactsPage(generation, result) = msg { h.app.0.apply_contacts_page(generation, result); }
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(h.app.0.contacts.lock().unwrap().page_failed());
    assert_eq!(h.app.0.contacts.lock().unwrap().search("").len(), 2);
    capture(&mut h.app, "click-h-render-retry-failed.png");
    for _ in 0..4 { h.frame(); }
    h.click(ToastRole::Button, "Thử lại");
    h.frame();
    assert_eq!(h.app.0.contacts.lock().unwrap().load_state(), &LoadState::Loading, "retry remains clickable after failure");
    eprintln!("click-g3: flags ON/OFF asserted; retry click -> Loading -> genuine failure -> second retry click -> Loading; 2 rows preserved");
}
