//! tfd-w1 red regressions: popup filtering must default OFF across startup/update
//! and a Danh bạ row click must not arm the global "Lọc thông báo" filter.
//!
//! Owner report 2026-12-22 (v0.1.45): after every update "Lọc thông báo" is
//! ticked for one conversation (Nhà Nè Nha, ID 3806282590532374561, huunam)
//! with 17 messages filtered. Root paths guarded here:
//! 1) old .env legacy @pin filter state loaded via ToastFilter::from_legacy
//!    keeps enabled=true and becomes an only-conversation filter on startup;
//! 2) clicking a contact row (Action::Select -> ContactSelected ->
//!    select_contact) applies ToastFilter::for_contact(enabled=true) and
//!    persists it to .env.

use zrust_notify_cpui::cards::{Manager, ToastFilter};
use zrust_notify_cpui::engine::Message;
use zrust_notify_cpui::settings::{self, Settings};
use zrust_notify_cpui::image_prefs::ImagePrefs;

const APP: &str = include_str!("../src/app.rs");

fn msg(account: &str, room: &str, text: &str) -> Message {
    Message::display_only(account, room, &format!("Room {room}"), "Sender", text, "", true, 1)
}

#[test]
fn legacy_pin_filter_state_does_not_arm_on_startup() {
    let dir = std::env::temp_dir().join(format!("tfd-w1-legacy-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(".env");
    // Old state before the owner's update: legacy @pin keyword in the .env
    // filter (contacts-a shape), enabled=true, plus the conversation's pin id.
    let legacy = concat!(
        "ZRUST_NOTIFY_NODE_URL=\"http://127.0.0.1:8790\"\n",
        "ZRUST_NOTIFY_TOKEN=\"synthetic\"\n",
        "ZRUST_NOTIFY_ACCOUNT_ID=\"huunam\"\n",
        "ZRUST_NOTIFY_PINNED_CONVERSATIONS='[\"[1,\\\"huunam\\\",\\\"3806282590532374561\\\",false]\"]'\n",
        "ZRUST_NOTIFY_TOAST_FILTER='{\"enabled\":true,\"keyword\":\"@pin:[1,\\\"huunam\\\",\\\"3806282590532374561\\\",false]\",\"conversation\":\"3806282590532374561\",\"account\":\"huunam\"}'\n",
    );
    std::fs::write(&path, legacy).unwrap();

    let loaded = settings::load(&path).unwrap().expect(".env must load");
    let filter = loaded.toast_filter;
    assert!(
        !filter.enabled,
        "old @pin/filter state must not tick 'Lọc thông báo' on startup/update: {filter:?}"
    );
    assert!(
        !filter.selected && filter.conversation.is_empty() && filter.account.is_empty(),
        "old @pin state must not be promoted into an only-conversation selector: {filter:?}"
    );

    // Executable effect: with both conversations present, none may be hidden.
    let manager = Manager::new(None);
    manager.add(msg("huunam", "3806282590532374561", "Nhà Nè Nha message"));
    manager.add(msg("huunam", "other-conversation", "other message"));
    manager.set_filter(filter);
    assert_eq!(manager.filtered_count(), 0, "startup with old state must filter 0 messages");
    assert_eq!(manager.snapshot().len(), 2, "both conversations must stay visible");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn contact_row_select_must_not_arm_popup_filter() {
    let start = APP.find("fn select_contact(").expect("select_contact exists");
    let rest = &APP[start..];
    let end = rest.find("\n    }").map(|i| i + 6).unwrap_or(rest.len());
    let body = &rest[..end];
    assert!(
        !body.contains(".filter()"),
        "clicking a Danh bạ row must not apply contact.filter() (enabled=true only-conversation) and persist it: {body}"
    );
    assert!(
        !body.contains("set_filter("),
        "row selection must not arm the global popup filter: {body}"
    );

    // The contact helper itself is still expected to describe an exact
    // selector if used explicitly, but it must not be the row-click path.
    let chosen = ToastFilter::for_contact("huunam", "3806282590532374561", true, "Nhà Nè Nha");
    assert!(chosen.enabled);
}

// ---- tfd-w2 four owner-rule cases (a-d) ----

#[test]
fn tfd_w2_a_old_pin_and_filter_state_does_not_enable_filtering() {
    let dir = std::env::temp_dir().join(format!("tfd-w2-a-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(".env");
    let old = concat!(
        "ZRUST_NOTIFY_NODE_URL=\"http://127.0.0.1:8790\"\n",
        "ZRUST_NOTIFY_TOKEN=\"synthetic\"\n",
        "ZRUST_NOTIFY_PINNED_CONVERSATIONS='[\"[1,\\\"huunam\\\",\\\"3806282590532374561\\\",false]\"]'\n",
        "ZRUST_NOTIFY_TOAST_FILTER='{\"enabled\":true,\"keyword\":\"\",\"conversation\":\"3806282590532374561\",\"account\":\"huunam\",\"selected\":true,\"selected_group\":false,\"selected_name\":\"Nhà Nè Nha\"}'\n",
    );
    std::fs::write(&path, old).unwrap();
    let loaded = settings::load(&path).unwrap().unwrap();
    assert!(!loaded.toast_filter.enabled, "old pin/filter state must not enable filter");
    assert!(!loaded.toast_filter.selected, "old only-conversation state must not be promoted");
    assert!(loaded.toast_filter.account.is_empty() && loaded.toast_filter.conversation.is_empty());
    assert_eq!(loaded.pinned_conversations.len(), 1, "pins stay pins, independent of filter");
    let m = Manager::new(None);
    m.add(msg("huunam", "3806282590532374561", "one"));
    m.add(msg("huunam", "other-conversation", "two"));
    m.set_filter(loaded.toast_filter);
    assert_eq!(m.filtered_count(), 0);
    assert_eq!(m.snapshot().len(), 2);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn tfd_w2_b_old_schema_version_state_does_not_tick_on_update() {
    let dir = std::env::temp_dir().join(format!("tfd-w2-b-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(".env");
    // Explicit old schema version 1 (pre-fix build), enabled + selector.
    let old = concat!(
        "ZRUST_NOTIFY_TOAST_FILTER='{\"version\":1,\"enabled\":true,\"keyword\":\"\",\"conversation\":\"3806282590532374561\",\"account\":\"huunam\",\"selected\":true,\"selected_group\":false,\"selected_name\":\"Nhà Nè Nha\"}'\n",
    );
    std::fs::write(&path, old).unwrap();
    let filter = settings::load(&path).unwrap().unwrap().toast_filter;
    assert_eq!(filter, ToastFilter::default());
    assert!(!filter.enabled && !filter.selected);
    let m = Manager::new(None);
    m.add(msg("huunam", "3806282590532374561", "one"));
    m.add(msg("huunam", "other-conversation", "two"));
    m.set_filter(filter);
    assert_eq!(m.filtered_count(), 0);
    assert_eq!(m.snapshot().len(), 2);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn tfd_w2_c_owner_enable_filters_persists_and_survives_restart() {
    let dir = std::env::temp_dir().join(format!("tfd-w2-c-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(".env");
    // Owner explicitly enables + selects a conversation in the current schema.
    let chosen = ToastFilter::for_contact("huunam", "3806282590532374561", true, "Nhà Nè Nha");
    let s = Settings { toast_filter: chosen.clone(), ..Default::default() };
    settings::save(&path, &s).unwrap();
    let loaded = settings::load(&path).unwrap().unwrap().toast_filter;
    assert!(loaded.enabled, "owner-enabled filter must stay enabled");
    assert!(loaded.selected && loaded.conversation == "3806282590532374561");
    assert_eq!(loaded.version, zrust_notify_cpui::cards::FILTER_SCHEMA_VERSION);
    let m = Manager::new(None);
    m.add(msg("huunam", "3806282590532374561", "matching conversation"));
    m.add(msg("huunam", "other-conversation", "filtered out"));
    m.set_filter(loaded);
    assert_eq!(m.snapshot().len(), 1);
    assert_eq!(m.filtered_count(), 1);
    // Restart: load same saved file again into a fresh manager.
    let restarted = settings::load(&path).unwrap().unwrap().toast_filter;
    assert!(restarted.enabled && restarted.selected, "restart must keep owner's explicit choice");
    let r = Manager::new(None);
    r.add(msg("huunam", "3806282590532374561", "matching conversation"));
    r.add(msg("huunam", "other-conversation", "filtered out"));
    r.set_filter(restarted);
    assert_eq!(r.snapshot().len(), 1);
    assert_eq!(r.filtered_count(), 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn tfd_w2_d_clear_persists_and_restart_does_not_return() {
    let dir = std::env::temp_dir().join(format!("tfd-w2-d-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(".env");
    // Saved owner-enabled filter in BOTH stores (.env global + toast-filters.json).
    let chosen = ToastFilter::for_contact("huunam", "3806282590532374561", true, "Nhà Nè Nha");
    settings::save(&path, &Settings { toast_filter: chosen.clone(), ..Default::default() }).unwrap();
    let (mut prefs, err) = ImagePrefs::load_filters(&path);
    assert!(err.is_none());
    prefs.set("huunam", "direct:3806282590532374561", true).unwrap();
    assert!(prefs.enabled("huunam", "direct:3806282590532374561"));

    // Owner clicks Xoá: clear_selected + persist .env + clear toast-filters.json.
    let loaded = settings::load(&path).unwrap().unwrap().toast_filter;
    let cleared = loaded.clear_selected();
    settings::save(&path, &Settings { toast_filter: cleared, ..Default::default() }).unwrap();
    prefs.clear().unwrap();

    // Restart: neither store resurrects.
    let restarted = settings::load(&path).unwrap().unwrap().toast_filter;
    assert!(!restarted.enabled && !restarted.selected);
    assert!(restarted.keyword.is_empty() && restarted.account.is_empty() && restarted.conversation.is_empty());
    assert!(restarted.selected_name.is_empty() && restarted.selected_group.is_none());
    let (reloaded_prefs, err) = ImagePrefs::load_filters(&path);
    assert!(err.is_none());
    assert!(!reloaded_prefs.enabled("huunam", "direct:3806282590532374561"));
    let r = Manager::new(None);
    r.add(msg("huunam", "3806282590532374561", "one"));
    r.add(msg("huunam", "other-conversation", "two"));
    r.set_filter(restarted);
    assert_eq!(r.snapshot().len(), 2);
    assert_eq!(r.filtered_count(), 0);
    let _ = std::fs::remove_dir_all(&dir);
}
