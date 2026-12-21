//! tcf regression tests for toast-chatfix: composer focus hit target, RAM seed
//! before chat window opens, and clearing the saved toast filter.

const APP: &str = include_str!("../src/app.rs");
const CHAT_CPUI: &str = include_str!("../src/chatwindow_cpui.rs");

use zrust_notify_cpui::cards::{Manager, ToastFilter};
use zrust_notify_cpui::engine::Message;
use zrust_notify_cpui::settings::{self, Settings};

fn body_after<'a>(source: &'a str, marker: &str) -> &'a str {
    let start = source.find(marker).expect("function marker exists");
    &source[start..]
}

fn msg(account: &str, room: &str, text: &str) -> Message {
    Message::display_only(account, room, &format!("Room {room}"), "Sender", text, "", true, 1)
}

#[test]
fn composer_click_target_must_route_focus_to_editor() {
    let input = body_after(CHAT_CPUI, "// Composer hit rects + reply lane.");
    let input = input.split("// Media hits").next().unwrap();
    assert!(
        input.contains("hits.push((input_r"),
        "composer input has no hit target; click cannot focus the custom-drawn editor"
    );
}

#[test]
fn toast_message_must_seed_history_before_chat_window_opens() {
    let delivery = body_after(APP, "fn deliver_message(");
    let delivery = delivery.split("impl NotifyApp").next().unwrap_or(delivery);
    let window_check = delivery.find("if self.chat_windows.has_window").expect("window branch");
    let seed = delivery.find("self.chat_history.apply_sse");
    assert!(
        seed.is_some_and(|at| at < window_check),
        "RAM toast messages must enter ChatHistory before the has_window branch"
    );
}

#[test]
fn clearing_selected_filter_reopen_regression() {
    // Guard the UI branch: click Xoá must clear + persist immediately, not only
    // via the end-of-frame diff.
    let clear = body_after(APP, "if ui.button(\"Xoá\").ghost().clicked()");
    let clear = clear.split("ui.row().w_fill()").next().unwrap_or(clear);
    assert!(clear.contains("clear_selected"));
    assert!(clear.contains("save_toast_preferences"), "Xoá must persist immediately");

    // Executable roundtrip: saved selected filter -> Xoá -> restart -> still unfiltered.
    let dir = std::env::temp_dir().join(format!("tcf-w1-clear-filter-{}", std::process::id()));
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
    m.add(msg("huunam", "6712731855601959899", "visible while selected"));
    m.add(msg("huunam", "other-conv", "hidden while selected"));
    m.set_filter(chosen.clone());
    assert_eq!(m.snapshot().len(), 1, "selected filter narrows conversations");
    assert_eq!(m.filtered_count(), 1);

    settings::save(
        &path,
        &Settings { toast_filter: m.filter(), ..Default::default() },
    )
    .unwrap();

    // Reopen saved state, then owner clicks Xoá.
    let loaded = settings::load(&path).unwrap().unwrap();
    let manager = Manager::new(None);
    manager.add(msg("huunam", "6712731855601959899", "visible while selected"));
    manager.add(msg("huunam", "other-conv", "hidden while selected"));
    manager.set_filter(loaded.toast_filter);
    assert_eq!(manager.snapshot().len(), 1);
    let cleared = manager.filter().clear_selected();
    manager.set_filter(cleared.clone());
    settings::save(
        &path,
        &Settings { toast_filter: cleared, ..Default::default() },
    )
    .unwrap();

    // Restart: reload .env into a fresh manager; filter stays completely off.
    let restarted = settings::load(&path).unwrap().unwrap().toast_filter;
    assert!(!restarted.enabled, "cleared filter must stay disabled after restart");
    assert!(!restarted.selected);
    assert!(restarted.keyword.is_empty());
    assert!(restarted.account.is_empty());
    assert!(restarted.conversation.is_empty());
    assert!(restarted.selected_name.is_empty());
    assert!(restarted.selected_group.is_none());
    let re = Manager::new(None);
    re.add(msg("huunam", "6712731855601959899", "visible while selected"));
    re.add(msg("huunam", "other-conv", "hidden while selected"));
    re.set_filter(restarted);
    assert_eq!(re.snapshot().len(), 2, "restarted app must not reapply filter");
    assert_eq!(re.filtered_count(), 0);

    let _ = std::fs::remove_dir_all(&dir);
}
