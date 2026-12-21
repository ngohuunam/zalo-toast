//! tcf-w2 executable regressions for the three owner bugs:
//! 1) composer click -> focus -> accepts typed text + focus ring pixels;
//! 2) RAM seed survives failed/empty history fetch (and error is not Empty);
//! 3) clearing the saved filter persists -> restart -> still unfiltered.

pub use zrust_notify_cpui::chat_history;
pub use zrust_notify_cpui::chat_history::{
    ChatHistory, HistoryMessage, HistoryStatus,
};
pub use zrust_notify_cpui::chat_persist;
pub use zrust_notify_cpui::chatwindow;
#[path = "../src/chatwindow_cpui.rs"]
mod chatwindow_cpui;

use chatwindow::ChatVm;
use chatwindow_cpui::{Action, ChatWindowView};
use cpui::{App, Context, FontSet, FontSpec, Offscreen, Theme, Ui};
use std::io::{Read, Write};
use std::net::TcpListener;
use zrust_notify_cpui::cards::{Manager, ToastFilter};
use zrust_notify_cpui::engine::{Message, Options as EngineOptions, Session};
use zrust_notify_cpui::settings::{self, Settings};

fn seeded(id: &str, ts: i64, text: &str) -> HistoryMessage {
    HistoryMessage {
        msg_id: id.into(),
        cli_msg_id: String::new(),
        ts,
        text: text.into(),
        sender_name: "An".into(),
        from_uid: "u1".into(),
        is_self: false,
        is_group: false,
        msg_type: "text".into(),
        media: None,
        deleted: false,
        is_action: false,
        source: "sse".into(),
        quote: None,
    }
}

fn msg(account: &str, room: &str, text: &str) -> Message {
    Message::display_only(account, room, &format!("Room {room}"), "Sender", text, "", true, 1)
}

struct FocusFx {
    vm: ChatVm,
    view: ChatWindowView,
}

impl App for FocusFx {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        self.view.ui(ui, &self.vm, 1_797_739_200_000);
    }
}

#[test]
fn composer_click_focus_type_and_ring() {
    let mut c = chat_history::ConversationHistory::default();
    c.status = HistoryStatus::Loaded;
    c.loaded_once = true;
    let cvm = ChatVm::from_history("acc", "conv", "Nhà Nhung", &c, true, false, true);
    let mut fonts = FontSet::default();
    fonts.ui = vec![FontSpec::Name("Noto Sans".into())];
    let mk = || {
        let target = Offscreen::with_fonts(720., 860., 1., &fonts).unwrap();
        let mut theme = Theme::dark();
        theme.motion = 0.;
        (target, Context::new(theme))
    };
    // Without click: typing is rejected, no focus ring.
    let (mut t0, mut c0) = mk();
    let mut fx0 = FocusFx { vm: cvm.clone(), view: ChatWindowView::default() };
    c0.input.text = "ignored".into();
    c0.frame(&mut t0, &mut fx0);
    assert_eq!(fx0.view.composer.draft, "");
    let before = t0.snapshot().pixels.to_vec();

    // Click inside the composer input rect.
    let (mut t1, mut c1) = mk();
    let mut fx1 = FocusFx { vm: cvm.clone(), view: ChatWindowView::default() };
    c1.input.pointer = Some((120.0, 820.0));
    c1.input.down = true;
    c1.input.pressed = true;
    c1.frame(&mut t1, &mut fx1);
    c1.input.pressed = false;
    c1.input.down = false;
    c1.input.released = true;
    c1.frame(&mut t1, &mut fx1);
    assert!(fx1.view.composer_focused, "click must focus composer");
    assert_ne!(before, t1.snapshot().pixels, "focus ring must paint");

    // Type after focus.
    c1.input.released = false;
    c1.input.pointer = None;
    c1.input.text = "Xin chào".into();
    c1.frame(&mut t1, &mut fx1);
    assert_eq!(fx1.view.composer.draft, "Xin chào");
    assert!(fx1
        .view
        .drain_actions()
        .any(|a| matches!(a, Action::DraftChanged(t) if t == "Xin chào")));
}

#[test]
fn ram_seed_survives_history_error_and_empty_page() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let server = std::thread::spawn(move || {
        for (idx, (code, body)) in [
            (404u16, r#"{"ok":false,"error":{"code":"NOT_FOUND","message":"no history"}}"#),
            (200u16, r#"{"ok":true,"data":{"messages":[]}}"#),
        ]
        .into_iter()
        .enumerate()
        {
            let (mut s, _) = listener.accept().unwrap();
            let mut buf = [0u8; 8192];
            let _ = s.read(&mut buf);
            let reason = if code == 200 { "OK" } else { "Not Found" };
            let resp = format!(
                "HTTP/1.1 {code} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            s.write_all(resp.as_bytes()).unwrap();
            s.flush().unwrap();
            if idx == 1 {
                break;
            }
        }
    });
    let dir = std::env::temp_dir().join(format!("tcf-w2-seed-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let session = Session::new(
        EngineOptions {
            node_url: format!("http://{addr}"),
            token: "synthetic".into(),
            account: "work".into(),
            thread: String::new(),
            client_id: String::new(),
            trust_private_http: false,
        },
        &dir,
    )
    .unwrap();

    let store = ChatHistory::new();
    assert_eq!(
        store.seed_ram(
            "work",
            "conv1",
            vec![seeded("ram1", 1_000, "tin toast 1"), seeded("ram2", 2_000, "tin toast 2")],
            true,
        ),
        2
    );
    let seeded_state = store.snapshot("work", "conv1");
    assert_eq!(seeded_state.status, HistoryStatus::Loaded);
    assert_eq!(seeded_state.messages.len(), 2);
    assert!(!seeded_state.loaded_once, "seed still fetches history");
    let loading_vm = ChatVm::from_history("work", "conv1", "Room", &seeded_state, true, false, true);
    assert_ne!(loading_vm.ui_state(), chatwindow::ChatUiState::Empty);
    store.open(&session, "work", "conv1"); // 404
    let failed = store.snapshot("work", "conv1");
    assert!(matches!(failed.status, HistoryStatus::Error(_)));
    assert_eq!(failed.messages.len(), 2, "history error must keep seeded RAM");
    let cvm = ChatVm::from_history("work", "conv1", "Room", &failed, true, false, true);
    assert!(cvm.error_text().is_some(), "error must be visible, not swallowed");
    assert_ne!(cvm.ui_state(), chatwindow::ChatUiState::Empty);

    store.retry(&session, "work", "conv1"); // 200 empty page
    let empty_ok = store.snapshot("work", "conv1");
    assert_eq!(empty_ok.status, HistoryStatus::Loaded);
    assert_eq!(empty_ok.messages.len(), 2, "empty history page must keep seeded RAM");
    assert_ne!(
        ChatVm::from_history("work", "conv1", "Room", &empty_ok, true, false, true).ui_state(),
        chatwindow::ChatUiState::Empty
    );

    // Without any seed a 404 is Error (not Empty), verified via unit test too.

    let _ = server.join();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn clearing_filter_persists_through_restart() {
    let dir = std::env::temp_dir().join(format!("tcf-w2-filter-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(".env");
    let chosen = ToastFilter::for_contact(
        "huunam",
        "6712731855601959899",
        true,
        "Hỗ Trợ API.TRUNGGDUNGTH.TOP",
    );
    let m = Manager::new(None);
    m.add(msg("huunam", "6712731855601959899", "one"));
    m.add(msg("huunam", "other", "two"));
    m.set_filter(chosen);
    assert_eq!(m.snapshot().len(), 1);
    settings::save(&path, &Settings { toast_filter: m.filter(), ..Default::default() }).unwrap();
    let loaded = settings::load(&path).unwrap().unwrap().toast_filter;
    assert!(loaded.enabled && loaded.selected);
    let cleared = loaded.clear_selected();
    settings::save(&path, &Settings { toast_filter: cleared, ..Default::default() }).unwrap();

    let restarted = settings::load(&path).unwrap().unwrap().toast_filter;
    assert!(!restarted.enabled && !restarted.selected);
    assert!(restarted.account.is_empty() && restarted.conversation.is_empty());
    assert!(restarted.keyword.is_empty() && restarted.selected_name.is_empty());
    let re = Manager::new(None);
    re.add(msg("huunam", "6712731855601959899", "one"));
    re.add(msg("huunam", "other", "two"));
    re.set_filter(restarted);
    assert_eq!(re.snapshot().len(), 2);
    assert_eq!(re.filtered_count(), 0);
    let _ = std::fs::remove_dir_all(&dir);
}
