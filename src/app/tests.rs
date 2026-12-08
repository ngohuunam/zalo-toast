use super::*;
use cpui::{Context, Offscreen};

// CPUI exports ordinary ui.text as Role::Label/value, not a control label.
// Compare the complete value so newlines and trailing spaces remain significant.
fn assert_static_text(tree: &cpui::accesskit::TreeUpdate, expected: &str) {
    assert!(
        tree.nodes
            .iter()
            .any(|(_, node)| node.role() == cpui::accesskit::Role::Label
                && node.value() == Some(expected)),
        "missing static text {expected:?}"
    );
}

fn fields_restricted(text: &str) -> Message {
    let mut msg = message(text);
    msg.interaction = Some(zrust_notify_cpui::engine::Interaction {
        can_reply: Some(false),
        reason: "future_reason".into(),
        basis: "fixture".into(),
    });
    msg
}

#[test]
fn fields_popup_hides_all_restricted_reply_controls_but_keeps_reactions_and_legacy_card() {
    let mut app = popup();
    let restricted = app.0.popup_mgr.add(fields_restricted("restricted body"));
    app.0.popup_mgr.set_draft(restricted, "keep draft");
    // A retained quote must not leak preview/cancel controls when restricted.
    let mut context = static_context();
    settle(&mut app, &mut context);
    let tree = context.accessibility();
    for label in ["Gửi", "Gửi lại", "Trích dẫn", "Huỷ trích dẫn"] {
        assert!(
            !tree.nodes.iter().any(|(_, n)| n.label() == Some(label)),
            "unexpected {label}"
        );
    }
    assert!(!tree.nodes.iter().any(|(_, n)| matches!(
        n.role(),
        cpui::accesskit::Role::TextInput | cpui::accesskit::Role::PasswordInput
    )));
    for label in ["✕", "Cảm xúc…"] {
        assert!(
            tree.nodes.iter().any(|(_, n)| n.label() == Some(label)),
            "missing {label}"
        );
    }
    assert_static_text(&tree, "restricted body");
    app.0.popup_mgr.add(message("legacy body"));
    settle(&mut app, &mut context);
    let tree = context.accessibility();
    for (label, count) in [("Gửi", 1), ("Trích dẫn", 1), ("✕", 2), ("Cảm xúc…", 2)] {
        assert_eq!(
            tree.nodes
                .iter()
                .filter(|(_, n)| n.label() == Some(label))
                .count(),
            count,
            "{label}"
        );
    }
    assert_eq!(
        tree.nodes
            .iter()
            .filter(|(_, n)| matches!(
                n.role(),
                cpui::accesskit::Role::TextInput | cpui::accesskit::Role::PasswordInput
            ))
            .count(),
        1
    );
    assert_eq!(app.0.popup_mgr.snapshot()[0].draft, "keep draft");
}

struct MainSurface(NotifyApp);
impl App for MainSurface {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        self.0.main_ui(ui);
    }
}

#[test]
fn fields_main_surface_uses_exact_quote_or_last_target_and_preserves_hidden_draft() {
    for quoted in [false, true] {
        let mut app = MainSurface(popup().0);
        app.0.reply_text = "hidden draft".into();
        app.0.reply_quoted = quoted;
        app.0.last_msg = Some(if quoted {
            message("allowed last")
        } else {
            fields_restricted("restricted last")
        });
        app.0.quote_target = Some(if quoted {
            fields_restricted("restricted quote")
        } else {
            message("allowed quote")
        });
        let mut context = static_context();
        let mut target = Offscreen::new_transparent(720.0, 1600.0, 1.0).unwrap();
        for _ in 0..3 {
            context.frame(&mut target, &mut app);
        }
        let tree = context.accessibility();
        for label in ["Gửi trả lời", "Gửi lại trả lời", "Trích dẫn tin gốc"] {
            assert!(
                !tree.nodes.iter().any(|(_, n)| n.label() == Some(label)),
                "quoted={quoted}: {label}"
            );
        }
        assert!(!tree
            .nodes
            .iter()
            .any(|(_, n)| n.label().map_or(false, |s| s.starts_with("Trích dẫn "))));
        assert_eq!(
            tree.nodes
                .iter()
                .filter(|(_, n)| matches!(
                    n.role(),
                    cpui::accesskit::Role::TextInput | cpui::accesskit::Role::PasswordInput
                ))
                .count(),
            4,
            "only connection inputs remain"
        );
        assert_eq!(app.0.reply_text, "hidden draft");
        // An unrestricted exact target stays open despite the other restricted message.
        if quoted {
            app.0.quote_target = Some(message("allowed quote"));
        } else {
            app.0.last_msg = Some(message("allowed last"));
        }
        context.frame(&mut target, &mut app);
        let tree = context.accessibility();
        assert!(tree
            .nodes
            .iter()
            .any(|(_, n)| n.label() == Some("Gửi trả lời")));
    }
}

#[test]
fn fields_main_callback_guards_preserve_draft_quote_and_pending_key() {
    for quoted in [false, true] {
        let mut app = popup().0;
        let restricted = fields_restricted("restricted");
        app.last_msg = Some(if quoted {
            message("allowed last")
        } else {
            restricted.clone()
        });
        app.quote_target = Some(restricted.clone());
        app.reply_quoted = quoted;
        app.reply_text = "keep draft".into();
        app.pending_idem = "unchanged".into();
        app.send_window_reply();
        assert!(!app.reply_sending);
        assert_eq!(app.status, "Tin này không cho phép trả lời.");
        app.set_window_quote(true);
        assert_eq!(app.reply_quoted, quoted);
        assert_eq!(app.quote_target, Some(restricted));
        assert_eq!(app.reply_text, "keep draft");
        assert_eq!(app.pending_idem, "unchanged");
    }
}

#[test]
fn fields_main_119_completion_keeps_verbatim_error_quote_and_same_retry_key() {
    const ERROR: &str = "119 Không thể gửi tin nhắn (fixture)";
    for quoted in [false, true] {
        let mut app = MainSurface(popup().0);
        let msg = message("target");
        app.0.last_msg = Some(msg.clone());
        app.0.quote_target = if quoted { Some(msg.clone()) } else { None };
        app.0.reply_quoted = quoted;
        app.0.reply_text = "  giữ bản nháp  ".into();
        let key = app.0.window_reply_idem(&msg, "giữ bản nháp");
        app.0.reply_sending = true;
        app.0.finish_window_reply(
            key.clone(),
            app.0.reply_text.clone(),
            0,
            Err(failure("API_ERROR", ERROR)),
        );
        assert_eq!(app.0.status, ERROR);
        assert_eq!(app.0.reply_error.as_deref(), Some(ERROR));
        assert_eq!(app.0.reply_text, "  giữ bản nháp  ");
        assert_eq!(app.0.reply_quoted, quoted);
        assert_eq!(
            app.0.quote_target,
            if quoted { Some(msg.clone()) } else { None }
        );
        assert!(!app.0.reply_sending);
        assert!(app.0.last_msg.as_ref().unwrap().can_reply());
        assert_eq!(app.0.window_reply_idem(&msg, "giữ bản nháp"), key);
        let mut context = static_context();
        let mut target = Offscreen::new_transparent(720.0, 1600.0, 1.0).unwrap();
        for _ in 0..3 {
            context.frame(&mut target, &mut app);
        }
        assert!(context
            .accessibility()
            .nodes
            .iter()
            .any(|(_, n)| n.label() == Some("Gửi lại trả lời")));
        assert_ne!(app.0.window_reply_idem(&msg, "edited"), key);
    }
}

fn advisory(value: Option<bool>) -> zrust_notify_cpui::engine::Interaction {
    zrust_notify_cpui::engine::Interaction {
        can_reply: value,
        reason: "unknown-reason".into(),
        basis: "unknown-basis".into(),
    }
}

#[test]
fn window_effective_target_guards_send_and_quote_without_mutating_attempt() {
    let mut app = popup().0;
    let mut denied = message("denied");
    denied.interaction = Some(advisory(Some(false)));
    let allowed = message("allowed");
    app.last_msg = Some(allowed.clone());
    app.quote_target = Some(denied.clone());
    app.reply_quoted = true;
    app.reply_text = "  retained draft  ".into();
    app.pending_idem = "existing-key".into();
    app.pending_text = "prior payload".into();
    app.pending_target = Some(allowed.clone());
    app.reply_revision = 7;
    app.send_window_reply();
    assert_eq!(app.status, "Tin này không cho phép trả lời.");
    assert!(!app.reply_sending);
    assert_eq!(app.reply_text, "  retained draft  ");
    assert_eq!(app.pending_idem, "existing-key");
    assert_eq!(app.pending_text, "prior payload");
    assert_eq!(app.pending_target, Some(allowed.clone()));
    assert_eq!(app.quote_target, Some(denied.clone()));
    assert_eq!(app.reply_revision, 7);
    app.set_window_quote(false);
    app.last_msg = Some(denied);
    app.set_window_quote(true);
    assert!(!app.reply_quoted);
    assert!(app.quote_target.is_none());
    app.send_window_reply();
    assert_eq!(app.status, "Tin này không cho phép trả lời.");
    // Opposite permissions: quoted effective target wins over latest denied.
    app.reply_quoted = true;
    app.quote_target = Some(allowed);
    app.send_window_reply();
    assert_ne!(app.status, "Tin này không cho phép trả lời.");
    assert_eq!(app.pending_idem, "existing-key");
}

#[test]
fn window_119_preserves_exact_operation_for_explicit_retry() {
    const ERROR: &str = "API_ERROR: 119 Không gửi được tin.\nThông báo nguyên văn  ";
    let mut app = popup().0;
    let target = message("original");
    app.reply_text = "  nháp\n  nguyên văn  ".into();
    app.reply_quoted = true;
    app.quote_target = Some(target.clone());
    let key = app.window_reply_idem(&target, "nháp\n  nguyên văn");
    app.reply_sending = true;
    app.finish_window_reply(
        key.clone(),
        app.reply_text.clone(),
        0,
        Err(failure("API_ERROR", ERROR)),
    );
    assert_eq!(app.status, ERROR);
    assert_eq!(app.reply_error.as_deref(), Some(ERROR));
    assert_eq!(app.reply_text, "  nháp\n  nguyên văn  ");
    assert!(app.reply_quoted);
    assert_eq!(app.quote_target, Some(target.clone()));
    assert_eq!(app.pending_target, Some(target.clone()));
    assert!(app.pending_quoted);
    assert!(!app.reply_sending);
    assert_eq!(app.window_reply_idem(&target, "nháp\n  nguyên văn"), key);
    assert_ne!(app.window_reply_idem(&target, "edited"), key);
}

#[test]
fn popup_accessibility_omits_reply_controls_only_for_explicit_false() {
    for interaction in [
        None,
        Some(advisory(None)),
        Some(advisory(Some(true))),
        Some(advisory(Some(false))),
    ] {
        let mut app = popup();
        let mut msg = message("visible body");
        msg.interaction = interaction;
        let allowed = msg.can_reply();
        let id = app.0.popup_mgr.add(msg);
        app.0.popup_mgr.set_draft(id, "  retained draft  ");
        app.0.reaction_pickers.insert(id);
        let mut context = static_context();
        let mut target = Offscreen::new_transparent(380.0, 1600.0, 1.0).unwrap();
        for _ in 0..3 {
            context.frame(&mut target, &mut app);
        }
        let tree = context.accessibility();
        let inputs = tree
            .nodes
            .iter()
            .filter(|(_, n)| n.role() == cpui::accesskit::Role::TextInput)
            .count();
        assert_eq!(inputs, usize::from(allowed));
        for label in ["Gửi", "Trích dẫn"] {
            assert_eq!(
                tree.nodes.iter().any(|(_, n)| n.label() == Some(label)),
                allowed
            );
        }
        for label in ["Cảm xúc…", "heart", "pray", "✕"] {
            assert!(
                tree.nodes.iter().any(|(_, n)| n.label() == Some(label)),
                "missing {label}"
            );
        }
        assert_static_text(&tree, "visible body");
        assert_eq!(app.0.popup_mgr.snapshot()[0].draft, "  retained draft  ");
    }
}

struct Main(NotifyApp);
impl App for Main {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        self.0.main_ui(ui);
    }
}

#[test]
fn main_accessibility_uses_effective_target_and_retains_exact_error_and_retry_label() {
    const ERROR: &str = "API_ERROR: 119 Thông báo nguyên văn\nDòng hai  ";
    for quoted in [false, true] {
        for allowed in [false, true] {
            let mut app = Main(popup().0);
            let mut effective = message("effective");
            effective.interaction = Some(advisory(Some(allowed)));
            let mut other = message("other");
            other.interaction = Some(advisory(Some(!allowed)));
            app.0.last_msg = Some(if quoted { other } else { effective.clone() });
            app.0.reply_quoted = quoted;
            app.0.quote_target = if quoted {
                Some(effective.clone())
            } else {
                None
            };
            app.0.reply_text = "  retained  ".into();
            app.0.window_reply_idem(&effective, "retained");
            app.0.reply_error = Some(ERROR.into());
            app.0.status = "unrelated connection status".into();
            let mut context = static_context();
            let mut target = Offscreen::new_transparent(720.0, 1600.0, 1.0).unwrap();
            for _ in 0..3 {
                context.frame(&mut target, &mut app);
            }
            let tree = context.accessibility();
            // Four connection fields always exist; reply is the fifth.
            assert_eq!(
                tree.nodes
                    .iter()
                    .filter(|(_, n)| matches!(
                        n.role(),
                        cpui::accesskit::Role::TextInput | cpui::accesskit::Role::PasswordInput
                    ))
                    .count(),
                4 + usize::from(allowed)
            );
            assert_eq!(
                tree.nodes
                    .iter()
                    .any(|(_, n)| n.label() == Some("Gửi lại trả lời")),
                allowed
            );
            assert_eq!(
                tree.nodes
                    .iter()
                    .any(|(_, n)| n.label() == Some("Trích dẫn tin gốc")),
                allowed && !quoted
            );
            assert_eq!(
                tree.nodes
                    .iter()
                    .any(|(_, n)| n.label() == Some("Huỷ trích dẫn")),
                quoted
            );
            assert_static_text(&tree, ERROR);
            assert_eq!(app.0.reply_text, "  retained  ");
        }
    }
}

#[test]
fn popup_accessibility_shows_verbatim_119_and_explicit_retry() {
    const ERROR: &str = "API_ERROR: 119 Thông báo nguyên văn\nDòng hai  ";
    let mut app = popup();
    let id = app.0.popup_mgr.add(message("body"));
    app.0.popup_mgr.set_draft(id, "  retained  ");
    assert!(app.0.popup_mgr.begin_send(id).is_some());
    app.0
        .popup_mgr
        .send_failed(id, &failure("API_ERROR", ERROR));
    let mut context = static_context();
    let mut target = Offscreen::new_transparent(380.0, 1200.0, 1.0).unwrap();
    for _ in 0..3 {
        context.frame(&mut target, &mut app);
    }
    let tree = context.accessibility();
    assert_static_text(&tree, ERROR);
    for label in ["Gửi lại", "Cảm xúc…"] {
        assert!(
            tree.nodes.iter().any(|(_, n)| n.label() == Some(label)),
            "missing {label}"
        );
    }
    assert_eq!(app.0.popup_mgr.snapshot()[0].draft, "  retained  ");
}

#[test]
fn window_idem_binds_target_text_and_quote() {
    let mut app = popup().0;
    let mut m = message("original");
    let first = app.window_reply_idem(&m, "reply");
    assert_eq!(first, app.window_reply_idem(&m, "reply"));
    m.conversation_id = "other-target".into();
    let target = app.window_reply_idem(&m, "reply");
    assert_ne!(first, target);
    let text = app.window_reply_idem(&m, "changed");
    assert_ne!(target, text);
    app.reply_quoted = true;
    assert_ne!(text, app.window_reply_idem(&m, "changed"));
}

#[test]
fn window_completion_keeps_errors_and_newer_drafts_and_ignores_duplicates() {
    let mut app = popup().0;
    app.reply_text = "draft".into();
    app.pending_idem = "attempt".into();
    app.reply_sending = true;
    app.finish_window_reply(
        "attempt".into(),
        "draft".into(),
        0,
        Err(failure("FAIL", "verbatim failure")),
    );
    assert_eq!(app.reply_text, "draft");
    assert_eq!(app.pending_idem, "attempt");
    assert!(app.status.contains("verbatim failure"));
    app.reply_sending = true;
    app.reply_text = "newer draft".into();
    app.reply_revision = 1;
    app.finish_window_reply("attempt".into(), "draft".into(), 0, Ok(()));
    assert_eq!(app.reply_text, "newer draft");
    assert!(!app.reply_sending);
    app.finish_window_reply("attempt".into(), "newer draft".into(), 1, Ok(()));
    assert_eq!(app.reply_text, "newer draft");
    app.reply_sending = true;
    app.pending_idem = "second".into();
    app.finish_window_reply("second".into(), "newer draft".into(), 1, Ok(()));
    assert!(app.reply_text.is_empty());
}

#[test]
fn window_known_non_delivery_keeps_draft_quote_and_pending_operation() {
    let mut app = popup().0;
    let target = message("original");
    app.reply_text = "  keep quoted draft  ".into();
    app.reply_quoted = true;
    app.quote_target = Some(target.clone());
    app.pending_idem = "known-nondelivery".into();
    app.pending_text = "keep quoted draft".into();
    app.pending_target = Some(target.clone());
    app.pending_quoted = true;
    app.reply_sending = true;
    // Engine transport regression verifies this classification; exercise the
    // binary crate's completion boundary without exposing a parser as public API.
    let result = Err(failure(
        "NOT_DELIVERED",
        "Không giao được tin: upstream trả msgId \"0\".",
    ));
    assert!(result.is_err());
    app.finish_window_reply(
        "known-nondelivery".into(),
        app.reply_text.clone(),
        0,
        result,
    );
    assert!(!app.reply_sending);
    assert_eq!(app.reply_text, "  keep quoted draft  ");
    assert!(app.reply_quoted);
    assert_eq!(app.quote_target, Some(target.clone()));
    assert_eq!(app.pending_idem, "known-nondelivery");
    assert_eq!(app.pending_target, Some(target));
    assert_eq!(app.pending_text, "keep quoted draft");
    assert!(app.pending_quoted);
    assert!(app.status.contains("msgId \"0\""));
    assert_eq!(app.reply_error.as_deref(), Some(app.status.as_str()));
    assert!(!app.status.contains("thành công"));
}

#[test]
fn window_duplicate_callback_and_invalid_quote_do_not_send_or_discard_draft() {
    let mut app = popup().0;
    app.last_msg = Some(message("original"));
    app.reply_text = "keep this".into();
    app.reply_sending = true;
    app.status = "in flight".into();
    app.send_window_reply();
    app.set_window_quote(true);
    assert_eq!(app.status, "in flight");
    assert!(!app.reply_quoted);
    app.reply_sending = false;
    app.set_window_quote(true);
    assert!(!app.reply_quoted, "display-only messages cannot be quoted");
    assert_eq!(app.reply_text, "keep this");
    assert!(app.pending_idem.is_empty());
}

#[test]
fn popup_picker_exposes_all_seventeen_named_reactions() {
    let mut app = popup();
    let id = app.0.popup_mgr.show_demo();
    app.0.reaction_pickers.insert(id);
    let mut context = static_context();
    settle(&mut app, &mut context);
    let tree = context.accessibility();
    for icon in REACTION_ICONS {
        assert!(
            tree.nodes.iter().any(|(_, n)| n.label() == Some(icon)),
            "missing {icon}"
        );
    }
}
use std::time::Duration;

struct Popup(NotifyApp);

impl App for Popup {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        self.0.popup_ui(ui);
    }
}

fn popup() -> Popup {
    let bus = Arc::new(Bus::new());
    let conn: ConnSlot = Arc::new(Mutex::new(None));
    let popup_mgr = build_manager(&bus, &conn);
    Popup(NotifyApp {
        bus,
        popup_mgr,
        conn,
        session: None,
        epoch: 0,
        node_url: String::new(),
        token: String::new(),
        account: String::new(),
        thread: String::new(),
        trust_http: false,
        reply_text: String::new(),
        pending_text: String::new(),
        pending_idem: String::new(),
        pending_target: None,
        pending_quoted: false,
        reply_quoted: false,
        quote_target: None,
        reply_sending: false,
        reply_error: None,
        reply_revision: 0,
        reaction_pickers: HashSet::new(),
        status: String::new(),
        recent: Vec::new(),
        last_msg: None,
        editors: HashMap::new(),
        popup_open: true,
        toasts: ToastStack::default(),
        popup_size: (0.0, 0.0),
        popup_pos: (0.0, 0.0),
        started: true,
        want_quit: false,
        tray_ready: false,
        demo_on_start: false,
        tray_mode: false,
    })
}

fn static_context() -> Context {
    let mut theme = dark_theme();
    theme.motion = 0.0;
    Context::new(theme)
}

/// Let last-frame measurements and native size requests settle, as the real
/// window runner does. Keep the same Context so widget IDs/layout survive.
fn settle(app: &mut Popup, context: &mut Context) -> Offscreen {
    let mut size = (380.0, 240.0);
    let mut target = Offscreen::new_transparent(size.0, size.1, 1.0).unwrap();
    for _ in 0..8 {
        let output = context.frame(&mut target, app);
        assert!(
            !output.focus_window,
            "an arriving popup must not take focus"
        );
        if let Some(new_size) = output.window_size {
            size = new_size;
            target = Offscreen::new_transparent(size.0, size.1, 1.0).unwrap();
        }
    }
    assert!(app.0.popup_size.0 > 0.0 && app.0.popup_size.1 > 0.0);
    target
}

fn bright_pixels(target: &Offscreen, from_y: usize, to_y: usize) -> usize {
    let image = target.snapshot();
    image.pixels[from_y * image.width as usize..to_y * image.width as usize]
        .iter()
        .filter(|&&p| ((p >> 16) & 255).max((p >> 8) & 255).max(p & 255) > 120)
        .count()
}

// Optional artifact for reviewing the real CPUI CPU-rendered output; no GUI or network needed.
fn save_render(target: &Offscreen, name: &str) {
    let Some(dir) = std::env::var_os("ZRUST_POPUP_RENDER_DIR") else {
        return;
    };
    let image = target.snapshot();
    let bytes = image.width * image.height * 4;
    let mut bmp = Vec::new();
    bmp.extend_from_slice(b"BM");
    bmp.extend_from_slice(&(54 + bytes).to_le_bytes());
    bmp.extend_from_slice(&[0; 4]);
    bmp.extend_from_slice(&54u32.to_le_bytes());
    bmp.extend_from_slice(&40u32.to_le_bytes());
    bmp.extend_from_slice(&(image.width as i32).to_le_bytes());
    bmp.extend_from_slice(&(-(image.height as i32)).to_le_bytes());
    bmp.extend_from_slice(&1u16.to_le_bytes());
    bmp.extend_from_slice(&32u16.to_le_bytes());
    bmp.extend_from_slice(&[0; 24]);
    for pixel in &image.pixels {
        bmp.extend_from_slice(&pixel.to_le_bytes());
    }
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(PathBuf::from(dir).join(name), bmp).unwrap();
}

#[test]
fn two_demo_popups_paint_content_in_both_halves() {
    let mut app = popup();
    app.0.popup_mgr.show_demo();
    app.0.popup_mgr.show_demo();
    let mut context = static_context();
    let target = settle(&mut app, &mut context);
    save_render(&target, "two-demo-popups.bmp");
    let half = target.snapshot().height as usize / 2;
    let upper = bright_pixels(&target, 0, half);
    let lower = bright_pixels(&target, half, target.snapshot().height as usize);
    assert!(upper > 200, "first card is blank: {upper} bright pixels");
    assert!(lower > 200, "second card is blank: {lower} bright pixels");
    let tree = context.accessibility();
    for label in ["Gửi", "✕"] {
        let controls: Vec<_> = tree
            .nodes
            .iter()
            .filter(|(_, n)| n.label() == Some(label))
            .collect();
        assert_eq!(
            controls.len(),
            2,
            "both cards need a visible {label} button"
        );
        for (_, control) in controls {
            let bounds = control.bounds().unwrap();
            assert!(
                bounds.y0 >= 6.0 && bounds.y1 <= f64::from(app.0.popup_size.1 - 6.0),
                "{label} is clipped: {bounds:?}"
            );
        }
    }
    println!(
        "two demos: {:?}, bright pixels upper={upper} lower={lower}",
        app.0.popup_size
    );
}

#[test]
fn overflow_footer_remains_visible_with_a_scrollable_stack() {
    let mut app = popup();
    for _ in 0..6 {
        app.0.popup_mgr.show_demo();
    }
    let mut context = static_context();
    let mut target = Offscreen::new_transparent(380.0, 360.0, 1.0).unwrap();
    for _ in 0..3 {
        context.frame(&mut target, &mut app);
    }
    assert_eq!(app.0.popup_mgr.snapshot().len(), 5);
    assert_eq!(app.0.popup_mgr.overflow(), 1);
    let tree = context.accessibility();
    for label in ["+1 tin nữa — mở app để xem", "Tắt hết"] {
        let footer = tree
            .nodes
            .iter()
            .find(|(_, n)| n.label() == Some(label))
            .expect("footer missing");
        let bounds = footer.1.bounds().unwrap();
        assert!(
            bounds.y0 >= 6.0 && bounds.y1 <= 354.0,
            "footer is clipped: {bounds:?}"
        );
    }
    assert!(
        bright_pixels(&target, 0, 300) > 200,
        "scrolling cards are blank"
    );
    save_render(&target, "overflow-popup-stack.bmp");
}

#[test]
fn popup_surface_keeps_outer_pixels_transparent_and_cards_readable() {
    assert!(popup_options().transparent);
    assert!(!popup_options().focused);
    let mut app = popup();
    app.0.popup_mgr.show_demo();
    let mut context = static_context();
    let target = settle(&mut app, &mut context);
    let image = target.snapshot();
    assert_eq!(image.pixels[0] >> 24, 0, "window corner must show desktop");
    assert!(image.pixels.iter().filter(|p| **p >> 24 == 0).count() > 1000);
    assert!(
        image.pixels.iter().filter(|p| **p >> 24 > 200).count() > 1000,
        "individual cards still need a readable surface"
    );
    save_render(&target, "transparent-popup.bmp");
}

#[test]
fn geometry_fits_content_without_a_seventy_percent_cap_or_blank_minimum() {
    let (size, pos) = toast::geometry((0, 0, 1920, 1080), 1.0, 900.0);
    assert_eq!(size, (380.0, 900.0));
    assert_eq!(pos, (1530.0, 170.0));
    assert_eq!(toast::geometry((0, 0, 1920, 1080), 1.0, 40.0).0 .1, 40.0);
    assert_eq!(
        toast::geometry((-1920, 0, 0, 1080), 1.0, 3000.0).0 .1,
        1060.0
    );
    let (size, pos) = toast::geometry((0, 0, 640, 480), 2.0, 900.0);
    assert_eq!(size, (300.0, 220.0));
    assert_eq!(pos, (10.0, 10.0));
}

fn message(text: &str) -> Message {
    Message::display_only("", "", "Thông báo", "Người gửi", text, "", false, 0)
}

#[test]
fn measured_height_accounts_for_explicit_newlines_not_character_estimates() {
    let mut short = popup();
    short.0.popup_mgr.add(message("a b c d e f g h"));
    let mut context = static_context();
    settle(&mut short, &mut context);
    let short_height = short.0.popup_size.1;
    let mut multiline = popup();
    multiline.0.popup_mgr.add(message("a\nb\nc\nd\ne\nf\ng\nh"));
    let mut context = static_context();
    settle(&mut multiline, &mut context);
    assert!(
        multiline.0.popup_size.1 > short_height + 80.0,
        "actual multiline height must grow: short={short_height}, multiline={:?}",
        multiline.0.popup_size
    );
}

#[test]
fn dismiss_all_button_clears_drafts_overflow_and_accepts_future_notifications() {
    let mut app = popup();
    for _ in 0..6 {
        let id = app.0.popup_mgr.show_demo();
        app.0.popup_mgr.set_draft(id, "nháp");
    }
    let mut context = static_context();
    let mut target = settle(&mut app, &mut context);
    let tree = context.accessibility();
    let bounds = tree
        .nodes
        .iter()
        .find(|(_, n)| n.label() == Some("Tắt hết"))
        .unwrap()
        .1
        .bounds()
        .unwrap();
    context.input.pointer = Some((
        ((bounds.x0 + bounds.x1) / 2.0) as f32,
        ((bounds.y0 + bounds.y1) / 2.0) as f32,
    ));
    context.input.pressed = true;
    context.frame(&mut target, &mut app);
    context.input.released = true;
    context.frame(&mut target, &mut app);
    assert!(app.0.popup_mgr.snapshot().is_empty());
    assert_eq!(app.0.popup_mgr.overflow(), 0);
    assert!(context.frame(&mut target, &mut app).close_window);
    assert!(app.0.editors.is_empty());
    app.0.popup_mgr.show_demo();
    assert_eq!(app.0.popup_mgr.snapshot().len(), 1);
    assert!(app.0.popup_mgr.snapshot()[0].draft.is_empty());
}

#[test]
fn animation_retains_exit_content_then_removes_it_and_reduced_motion_is_immediate() {
    let mgr = Manager::new(None);
    mgr.show_demo();
    let now = Instant::now();
    let mut stack = ToastStack::default();
    stack.sync(&mgr.snapshot(), now, true);
    assert_eq!(stack.items[0].progress(now, true), 0.0);
    let middle = now + toast::ENTER / 2;
    assert!((0.0..1.0).contains(&stack.items[0].progress(middle, true)));
    assert_eq!(stack.items[0].progress(now + toast::ENTER, true), 1.0);
    mgr.clear();
    let start = now + toast::ENTER;
    stack.sync(&mgr.snapshot(), start, true);
    assert_eq!(
        stack.items.len(),
        1,
        "retain render snapshot after delivery-state removal"
    );
    let middle = start + toast::EXIT / 2;
    stack.sync(&[], middle, true);
    assert!((0.0..1.0).contains(&stack.items[0].progress(middle, true)));
    stack.sync(&[], start + toast::EXIT, true);
    assert!(stack.items.is_empty());
    mgr.show_demo();
    stack.sync(&mgr.snapshot(), now, false);
    assert_eq!(stack.items[0].progress(now, false), 1.0);
    stack.sync(&[], now, false);
    assert!(
        stack.items.is_empty(),
        "reduced motion cannot wait for an animation event"
    );
}

#[test]
fn ui_keeps_last_card_window_open_during_exit_and_closes_afterwards() {
    // Native system animation may be disabled; pure transition coverage above
    // is deterministic on either setting, while this exercises the real UI path.
    if !winutil::animations_enabled() {
        return;
    }
    let mut app = popup();
    app.0.popup_mgr.show_demo();
    let mut context = Context::new(dark_theme());
    let mut target = Offscreen::new_transparent(380.0, 240.0, 1.0).unwrap();
    context.frame(&mut target, &mut app);
    app.0.toasts.items[0].entered = Instant::now() - Duration::from_secs(1);
    context.frame(&mut target, &mut app);
    app.0.popup_mgr.clear();
    let output = context.frame(&mut target, &mut app);
    assert!(!output.close_window);
    assert!(output.repaint);
    assert!(
        bright_pixels(&target, 0, 240) > 200,
        "exit snapshot must still render"
    );
    app.0.toasts.items[0].exit.as_mut().unwrap().0 = Instant::now() - Duration::from_secs(1);
    assert!(context.frame(&mut target, &mut app).close_window);
}
