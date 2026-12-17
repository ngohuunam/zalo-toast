// ATOM FILE-B: download button for every attachment with an href.
// Geometry (no reflow), state/interaction, locked group, every file kind and
// the real-CPUI render board. Runs in the Linux offscreen harness + Windows CI.

fn file_attachment(href: &str, title: &str) -> Attachment {
    Attachment { href: href.into(), title: title.into() }
}

fn file_source(account: &str, conv: &str, title: &str, href: &str, ts: i64) -> Message {
    let mut m = Message::display_only(
        account, conv, "Nhóm tài liệu", "Người gửi",
        &format!("[File] {title}"), &format!("msg-{conv}-{ts}"), true, ts,
    );
    m.attachment = Some(file_attachment(href, title));
    m
}

fn file_key_of(m: &Message) -> String {
    file_key(m, m.attachment.as_ref().unwrap())
}

fn wait_file_state(app: &mut Popup, _id: u64, key: &str, want: fn(&FileDownloadState) -> bool) -> FileDownloadState {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let state = app.0.file_downloads.state(key);
        if want(&state) {
            return state;
        }
        assert!(Instant::now() < deadline, "file download state never reached: {state:?}");
        std::thread::sleep(Duration::from_millis(10));
        let mut context = static_context();
        let mut target = Offscreen::new_transparent(380.0, 400.0, 1.0).unwrap();
        context.frame(&mut target, app);
    }
}

#[test]
fn file_b_inline_button_geometry_no_reflow_and_interaction() {
    // Plain row baseline with the exact same text and no attachment.
    let mut plain = popup();
    let plain_id = plain.0.popup_mgr.add(Message::display_only(
        "acct", "room", "Nhóm tài liệu", "Người gửi", "[File] report.pdf", "msg-plain", true, 1,
    ));
    let mut plain_context = static_context();
    let _plain_target = settle(&mut plain, &mut plain_context);
    let plain_row = plain.0.message_rows[&(plain_id, 0)];
    let plain_card = plain.0.picker_card_rects[&plain_id];

    let mut app = popup();
    // Deliberately invalid URL: click must reach Failed without depending on network.
    let source = file_source("acct", "room", "report.pdf", "not-a-url", 1);
    let key = file_key_of(&source);
    let id = app.0.popup_mgr.add(source);
    let mut context = static_context();
    let mut target = settle(&mut app, &mut context);
    for _ in 0..4 { context.frame(&mut target, &mut app); }

    let layout = |app: &Popup| (
        app.0.picker_card_rects[&id],
        app.0.history_viewports[&id],
        app.0.message_rows[&(id, 0)],
        app.0.file_toggle_rects.get(&(id, 0)).copied(),
        app.0.popup_size,
    );
    let before = layout(&app);
    let (card, history, row, button, _) = before;
    let button = button.expect("file download button rect missing");
    println!("file-b geometry: card {card:?} plain card {plain_card:?} row {row:?} plain row {plain_row:?} btn {button:?}");
    assert_eq!(row.3, 22.0, "file row stays one 22px line");
    assert_eq!(row.3, plain_row.3, "file row height equals plain row");
    assert_eq!(card.3, plain_card.3, "adding the attachment button never grows the card");
    assert_eq!((button.2, button.3), (22.0, 22.0), "download button is 22x22");
    assert_eq!(button.1, row.1, "button top matches the first text line");
    assert!(button.0 > row.0 && button.0 + button.2 <= row.0 + row.2);
    assert!(row.1 >= history.1);
    // Card with only file rows must not grow the auto-image toggle.
    let tree = context.accessibility();
    assert!(!tree.nodes.iter().any(|(_, n)| n.label() == Some("Tự tải ảnh")));
    assert!(tree.nodes.iter().any(|(_, n)| n.label() == Some("↓") || n.value() == Some("↓")));

    // Hover row: actions appear but never intersect the file button; geometry frozen.
    hover_message_row(&mut app, &mut context, &mut target, id, 0);
    assert_eq!(layout(&app), before, "row hover must not reflow");
    for rects in app.0.action_overlay_rects.values() {
        for a in rects {
            let overlap = a.0 < button.0 + button.2 && a.0 + a.2 > button.0
                && a.1 < button.1 + button.3 && a.1 + a.3 > button.1;
            assert!(!overlap, "file button {button:?} intersects react/reply overlay {a:?}");
        }
    }
    // Hover the button itself (pointer over the download glyph).
    context.input.pointer = Some((button.0 + button.2 / 2.0, button.1 + button.3 / 2.0));
    for _ in 0..3 { context.frame(&mut target, &mut app); }
    assert_eq!(layout(&app), before, "button hover must not reflow");

    // Left click starts one manual download; no reading/composer/picker opens.
    context.input.pressed = true;
    context.frame(&mut target, &mut app);
    context.input.released = true;
    context.frame(&mut target, &mut app);
    let failed = wait_file_state(&mut app, id, &key, |s| matches!(s, FileDownloadState::Failed { .. }));
    let FileDownloadState::Failed { reason } = &failed else { unreachable!() };
    assert!(reason.contains("Địa chỉ") || reason.contains("HTTPS"), "clear Vietnamese error: {reason}");
    for _ in 0..4 { context.frame(&mut target, &mut app); }
    assert_eq!(layout(&app), before, "Failed glyph must not change geometry");
    assert!(app.0.composer_open.is_empty(), "file click must not open composer");
    assert!(app.0.reaction_pickers.is_empty(), "file click must not open reaction picker");
    assert!(app.0.toasts.items.iter().all(|t| t.read_messages.is_empty()), "file click must not toggle reading");
    let tree = context.accessibility();
    assert!(tree.nodes.iter().any(|(_, n)| n.label() == Some("!") || n.value() == Some("!")), "failed glyph !");
    // Retry is a left click again (Failed -> Loading -> Failed), still no reflow.
    context.input.pointer = Some((button.0 + button.2 / 2.0, button.1 + button.3 / 2.0));
    context.input.pressed = true;
    context.frame(&mut target, &mut app);
    context.input.released = true;
    context.frame(&mut target, &mut app);
    let _ = wait_file_state(&mut app, id, &key, |s| matches!(s, FileDownloadState::Failed { .. }));
    assert_eq!(layout(&app), before, "retry keeps geometry");

    // Right click on the button is a no-op (never toggles auto image prefs).
    let prefs_before = format!("{:?}", app.0.image_prefs);
    context.input.pointer = Some((button.0 + button.2 / 2.0, button.1 + button.3 / 2.0));
    context.input.secondary = true;
    context.frame(&mut target, &mut app);
    context.input.secondary = false;
    context.frame(&mut target, &mut app);
    assert_eq!(format!("{:?}", app.0.image_prefs), prefs_before, "right click on file button must not change image prefs");
    assert_eq!(layout(&app), before, "right click keeps geometry");

    // Clicking the row body (away from the button) still opens reading.
    let body_x = row.0 + 12.0;
    context.input.pointer = Some((body_x, row.1 + row.3 / 2.0));
    context.input.pressed = true;
    context.frame(&mut target, &mut app);
    context.input.released = true;
    context.frame(&mut target, &mut app);
    for _ in 0..4 { context.frame(&mut target, &mut app); }
    assert!(app.0.toasts.items.iter().any(|t| !t.read_messages.is_empty() || t.expanded), "body click still opens reading");
    assert!(app.0.composer_open.is_empty(), "body click on a file row must not open composer");
}

#[test]
fn file_b_locked_group_keeps_download_without_reply_react_composer() {
    let mut app = popup();
    let mut source = fields_restricted("[File] report.pdf");
    source.account = "acct".into();
    source.conversation_id = "locked".into();
    source.is_group = true;
    source.attachment = Some(file_attachment("not-a-url", "report.pdf"));
    let key = file_key_of(&source);
    let id = app.0.popup_mgr.add(source);
    let mut context = static_context();
    let mut target = Offscreen::new_transparent(380.0, 720.0, 1.0).unwrap();
    for _ in 0..10 { context.frame(&mut target, &mut app); }
    let rect = app.0.file_toggle_rects.get(&(id, 0)).copied().expect("locked group still gets the file button");
    assert_eq!((rect.2, rect.3), (22.0, 22.0));
    // Hover the row: react/reply controls stay hidden; the download button stays.
    let (x, y, _, h) = app.0.message_rows[&(id, 0)];
    context.input.pointer = Some((x + 2.0, y + h / 2.0));
    for _ in 0..4 { context.frame(&mut target, &mut app); }
    let tree = context.accessibility();
    for label in ["☺", "Trả lời", "↶", ">"] {
        assert!(!tree.nodes.iter().any(|(_, n)| n.label() == Some(label)), "locked group must not show {label}");
    }
    assert!(tree.nodes.iter().any(|(_, n)| n.label() == Some("↓") || n.value() == Some("↓")));
    // Click the download button: still downloads (reaches Failed on invalid URL).
    context.input.pointer = Some((rect.0 + rect.2 / 2.0, rect.1 + rect.3 / 2.0));
    context.input.pressed = true;
    context.frame(&mut target, &mut app);
    context.input.released = true;
    context.frame(&mut target, &mut app);
    let _ = wait_file_state(&mut app, id, &key, |s| matches!(s, FileDownloadState::Failed { .. }));
    assert!(app.0.composer_open.is_empty());
    assert!(app.0.reaction_pickers.is_empty());
    assert!(app.0.toasts.items.iter().all(|t| !t.expanded));
}

#[test]
fn file_b_every_main_type_gets_the_same_button_and_images_never_get_two() {
    let kinds = [
        ("Bang_ke_lam_san.pdf", "https://cdn.test/a.pdf"),
        ("hop_dong.docx", "https://cdn.test/b.docx"),
        ("bang_luong.xlsx", "https://cdn.test/c.xlsx"),
        ("archive.zip", "https://cdn.test/d.zip"),
        ("rar-file.rar", "https://cdn.test/e.rar"),
        ("clip.mp4", "https://cdn.test/f.mp4"),
        ("voice.mp3", "https://cdn.test/g.mp3"),
        ("no_extension_file", "https://cdn.test/h"),
    ];
    for (i, (title, href)) in kinds.iter().enumerate() {
        let mut app = popup();
        let source = file_source("acct", &format!("conv{i}"), title, href, i as i64 + 1);
        let id = app.0.popup_mgr.add(source);
        let mut context = static_context();
        let mut target = settle(&mut app, &mut context);
        for _ in 0..3 { context.frame(&mut target, &mut app); }
        let rect = app.0.file_toggle_rects.get(&(id, 0)).copied()
            .unwrap_or_else(|| panic!("missing download button for {title}"));
        assert_eq!((rect.2, rect.3), (22.0, 22.0), "{title}");
        let row = app.0.message_rows[&(id, 0)];
        assert!(row.3 >= 22.0, "{title} row height");
        assert_eq!(rect.1, row.1, "{title} button aligned to first line");
        let tree = context.accessibility();
        assert!(tree.nodes.iter().any(|(_, n)| n.label() == Some("↓") || n.value() == Some("↓")), "{title} ↓");
        // Cards containing only files never expose the image auto-load toggle.
        assert!(!tree.nodes.iter().any(|(_, n)| n.label() == Some("Tự tải ảnh")), "{title}");
    }
    // A photo row keeps exactly its own one download button, no file button.
    let mut app = popup();
    let mut photo = Message::display_only("acct", "photo", "Room", "A", "[Ảnh]", "photo-1", true, 1);
    photo.media = Some(zrust_notify_cpui::engine::Media {
        href: "https://example.invalid/photo.png".into(),
        thumb: "https://example.invalid/photo-thumb.png".into(),
        width: 0, height: 0,
    });
    let id = app.0.popup_mgr.add(photo);
    let mut context = static_context();
    let mut target = settle(&mut app, &mut context);
    for _ in 0..4 { context.frame(&mut target, &mut app); }
    assert!(!app.0.file_toggle_rects.contains_key(&(id, 0)), "photo must not get a file button");
    assert_eq!(app.0.image_toggle_rects.len(), 1, "photo keeps its image download button");
    let tree = context.accessibility();
    assert_eq!(tree.nodes.iter().filter(|(_, n)| n.label() == Some("↓")).count(), 1, "photo has exactly one ↓ button");
}

#[test]
fn file_b_missing_href_renders_no_button() {
    let mut app = popup();
    let mut source = Message::display_only("acct", "nohref", "Room", "A", "[File] no-href.pdf", "m1", true, 1);
    source.attachment = None;
    let id = app.0.popup_mgr.add(source);
    let mut context = static_context();
    let mut target = settle(&mut app, &mut context);
    for _ in 0..3 { context.frame(&mut target, &mut app); }
    assert!(!app.0.file_toggle_rects.contains_key(&(id, 0)));
    let tree = context.accessibility();
    assert!(!tree.nodes.iter().any(|(_, n)| n.label() == Some("↓")));
}

#[test]
fn file_b_tooltip_surfaces_every_state_and_full_path() {
    let key = "k";
    assert_eq!(FileDownloadState::Idle.tooltip("a.pdf"), "Tải a.pdf");
    let loading = FileDownloadState::Loading { received: 1, total: Some(4) };
    assert_eq!(loading.tooltip("a.pdf"), "Đang tải a.pdf… 25%");
    let unknown = FileDownloadState::Loading { received: 1, total: None };
    assert_eq!(unknown.tooltip("a.pdf"), "Đang tải a.pdf…");
    let saved = FileDownloadState::Saved { path: std::path::PathBuf::from(r"C:\Users\Nam\Downloads\a.pdf") };
    assert_eq!(saved.tooltip("a.pdf"), r"Đã lưu: C:\Users\Nam\Downloads\a.pdf");
    let failed = FileDownloadState::Failed { reason: "File vượt giới hạn 100 MiB".into() };
    assert_eq!(failed.tooltip("a.pdf"), "Tải lỗi: File vượt giới hạn 100 MiB. Bấm để thử lại.");
    // App-level: inject Loading/Saved/Failed states, button glyphs match and
    // Saved with a missing file resets to Idle on re-click instead of downloading.
    let mut app = popup();
    let source = file_source("acct", "states", "a.pdf", "not-a-url", 1);
    let key = file_key_of(&source);
    let id = app.0.popup_mgr.add(source);
    let mut context = static_context();
    let mut target = settle(&mut app, &mut context);
    for state in [
        FileDownloadState::Loading { received: 2, total: Some(4) },
        FileDownloadState::Saved { path: std::env::temp_dir().join("file-b-does-not-exist.pdf") },
        FileDownloadState::Failed { reason: "HTTP 500".into() },
    ] {
        app.0.file_downloads.set_state(&key, state);
        for _ in 0..3 { context.frame(&mut target, &mut app); }
        assert_eq!(app.0.file_toggle_rects[&(id, 0)], (app.0.file_toggle_rects[&(id, 0)]), "rect stays present");
        let r = app.0.file_toggle_rects[&(id, 0)];
        assert_eq!((r.2, r.3), (22.0, 22.0));
    }
    let tree = context.accessibility();
    assert!(tree.nodes.iter().any(|(_, n)| n.label() == Some("!") || n.value() == Some("!")));
    // Saved but file gone: left click resets to Idle (no new download).
    app.0.file_downloads.set_state(&key, FileDownloadState::Saved { path: std::env::temp_dir().join("file-b-missing-saved.pdf") });
    for _ in 0..3 { context.frame(&mut target, &mut app); }
    let rect = app.0.file_toggle_rects[&(id, 0)];
    context.input.pointer = Some((rect.0 + 11.0, rect.1 + 11.0));
    context.input.pressed = true;
    context.frame(&mut target, &mut app);
    context.input.released = true;
    context.frame(&mut target, &mut app);
    assert_eq!(app.0.file_downloads.state(&key), FileDownloadState::Idle, "missing saved file returns to Idle");
}

#[test]
fn file_b_render_board_2400_all_states_and_types() {
    // Build real CPUI offscreen renders (380 logical px at 2x) for every state
    // required by the brief, then compose one 2400px board PNG.
    fn panel(app: &mut Popup, hover: Option<(u64, usize)>) -> (Vec<u32>, u32, u32) {
        let mut context = static_context();
        let settled = settle(app, &mut context);
        let (w, h) = app.0.popup_size;
        let mut owned = Offscreen::new_transparent(w, h, 2.0).ok();
        for _ in 0..3 { context.frame(owned.as_mut().unwrap(), app); }
        let mut target = owned.unwrap_or(settled);
        for _ in 0..4 { context.frame(&mut target, app); }
        if let Some((id, idx)) = hover {
            hover_message_row(app, &mut context, &mut target, id, idx);
            for _ in 0..4 { context.frame(&mut target, app); }
        }
        let img = target.snapshot();
        (img.pixels.clone(), img.width, img.height)
    }
    let file_app = |items: &[(&str, &str)]| -> (Popup, u64, String) {
        let mut app = popup();
        let mut id = 0;
        let mut key = String::new();
        for (i, (title, href)) in items.iter().enumerate() {
            let source = file_source("acct", "board", title, href, i as i64 + 1);
            if i == 0 { key = file_key_of(&source); }
            id = app.0.popup_mgr.add(source);
        }
        (app, id, key)
    };
    let all_types = [
        ("Bang_ke_lam_san.pdf", "https://cdn.test/a.pdf"),
        ("hop_dong.docx", "https://cdn.test/b.docx"),
        ("bang_luong.xlsx", "https://cdn.test/c.xlsx"),
        ("archive.zip", "https://cdn.test/d.zip"),
        ("rar-file.rar", "https://cdn.test/e.rar"),
        ("video_clip.mp4", "https://cdn.test/f.mp4"),
        ("ghi_am.mp3", "https://cdn.test/g.mp3"),
        ("khong_duoi", "https://cdn.test/h"),
    ];
    // Idle: two cards of 4 rows so every main type is visible without scrolling.
    let mut app_idle = popup();
    let mut id_idle = 0;
    for (ci, chunk) in all_types.chunks(4).enumerate() {
        for (i, (title, href)) in chunk.iter().enumerate() {
            let source = file_source("acct", &format!("idle{ci}"), title, href, (ci * 10 + i) as i64 + 1);
            id_idle = app_idle.0.popup_mgr.add(source);
        }
    }
    let idle = panel(&mut app_idle, None);

    // Hover row + hover button.
    let (mut app_hover, id_hover, _) = file_app(&all_types[..3]);
    let hover = panel(&mut app_hover, Some((id_hover, 0)));

    // Loading: one with Content-Length %, one without.
    let (mut app_loading, _, _) = file_app(&[("Bao_cao_nam.pdf", "https://cdn.test/a.pdf"), ("du_lieu.xlsx", "https://cdn.test/b.xlsx"), ("tep_khac.bin", "https://cdn.test/c.bin")]);
    let keys: Vec<String> = app_loading.0.popup_mgr.snapshot()[0].messages.iter().map(|m| file_key_of(m)).collect();
    app_loading.0.file_downloads.set_state(&keys[0], FileDownloadState::Loading { received: 35, total: Some(100) });
    app_loading.0.file_downloads.set_state(&keys[1], FileDownloadState::Loading { received: 120_000, total: None });
    let loading = panel(&mut app_loading, None);

    // Saved (✓) with full paths in tooltip.
    let (mut app_saved, _, _) = file_app(&[("Bang_ke.pdf", "https://cdn.test/a.pdf"), ("hop_dong.docx", "https://cdn.test/b.docx"), ("video_clip.mp4", "https://cdn.test/c.mp4")]);
    let keys: Vec<String> = app_saved.0.popup_mgr.snapshot()[0].messages.iter().map(|m| file_key_of(m)).collect();
    for (i, (title, _)) in [("Bang_ke.pdf", 0), ("hop_dong.docx", 1), ("video_clip.mp4", 2)].iter().enumerate() {
        app_saved.0.file_downloads.set_state(&keys[i], FileDownloadState::Saved {
            path: std::path::PathBuf::from(format!(r"C:\Users\Nam\Downloads\{title}")),
        });
    }
    let saved = panel(&mut app_saved, None);

    // Failed (!) retry with clear Vietnamese reasons.
    let (mut app_failed, _, _) = file_app(&[("archive.zip", "https://cdn.test/a.zip"), ("voice.mp3", "https://cdn.test/b.mp3"), ("no_ext", "https://cdn.test/c")]);
    let keys: Vec<String> = app_failed.0.popup_mgr.snapshot()[0].messages.iter().map(|m| file_key_of(m)).collect();
    app_failed.0.file_downloads.set_state(&keys[0], FileDownloadState::Failed { reason: "HTTP 500".into() });
    app_failed.0.file_downloads.set_state(&keys[1], FileDownloadState::Failed { reason: "liên kết hết hạn hoặc không còn truy cập được".into() });
    app_failed.0.file_downloads.set_state(&keys[2], FileDownloadState::Failed { reason: "File vượt giới hạn 100 MiB".into() });
    let failed = panel(&mut app_failed, None);

    // Locked group: no react/reply/composer, download button still present.
    let mut app_locked = popup();
    let mut locked = fields_restricted("[File] Bao_cao_locked.pdf");
    locked.account = "acct".into();
    locked.conversation_id = "locked".into();
    locked.is_group = true;
    locked.attachment = Some(file_attachment("https://cdn.test/l.pdf", "Bao_cao_locked.pdf"));
    app_locked.0.popup_mgr.add(locked);
    let locked_panel = panel(&mut app_locked, None);

    // Compact dimmed one-line preview.
    let (mut app_compact, _, _) = file_app(&[("Bang_ke_dai_ten_file_bao_cao_tong_hop_cuoi_nam_2026.pdf", "https://cdn.test/a.pdf")]);
    let mut compact_ctx = static_context();
    let _ = settle(&mut app_compact, &mut compact_ctx);
    app_compact.0.toasts.items[0].dim_at = Some(Instant::now() - Duration::from_secs(1));
    let compact = panel(&mut app_compact, None);

    // Expanded reading fulltext: button in top-right, never covers text.
    let mut app_expanded = popup();
    let long_text = "[File] Bao_cao_tong_hop_cuoi_nam_2026.pdf\nDong mo ta rat dai de kiem tra doc mo rong nhieu dong: bao cao gom 3 phan chinh, phu luc A va phu luc B, kem bang so lieu chi tiet cho tung phong ban va ghi chu phap ly o cuoi tai lieu.";
    let mut expanded_source = Message::display_only("acct", "expanded", "Nhóm tài liệu", "Người gửi", long_text, "msg-expanded", true, 1);
    expanded_source.attachment = Some(file_attachment("https://cdn.test/exp.pdf", "Bao_cao_tong_hop_cuoi_nam_2026.pdf"));
    let exp_id = app_expanded.0.popup_mgr.add(expanded_source.clone());
    let exp_key = file_key_of(&expanded_source);
    app_expanded.0.file_downloads.set_state(&exp_key, FileDownloadState::Saved {
        path: std::path::PathBuf::from(r"C:\Users\Nam\Downloads\Bao_cao_tong_hop_cuoi_nam_2026.pdf"),
    });
    let mut exp_context = static_context();
    let mut exp_target = settle(&mut app_expanded, &mut exp_context);
    let exp_toast = &mut app_expanded.0.toasts.items[0];
    exp_toast.read_messages.push(expanded_source);
    exp_toast.expanded = true;
    for _ in 0..8 { exp_context.frame(&mut exp_target, &mut app_expanded); }
    let expanded = {
        let img = exp_target.snapshot();
        (img.pixels.clone(), img.width, img.height)
    };
    let _ = (id_idle, exp_id);

    // Compose the 2400px board (2x snapshots, 760px wide).
    const W: u32 = 2400;
    const BG: [u8; 4] = [18, 22, 28, 255];
    let gap = 40u32;
    let col_x = [gap, gap + 760 + gap, gap + 2 * (760 + gap)];
    let rows = [
        vec![idle.clone(), hover.clone(), loading.clone()],
        vec![saved.clone(), failed.clone(), locked_panel.clone()],
        vec![compact.clone(), expanded.clone()],
    ];
    let mut placed: Vec<(u32, u32, (Vec<u32>, u32, u32))> = Vec::new();
    let mut height = gap;
    for row in &rows {
        let mut x = col_x[0];
        let mut row_h = 0;
        for p in row {
            placed.push((x, height, p.clone()));
            x += p.1 + gap;
            row_h = row_h.max(p.2);
        }
        height += row_h + gap;
    }
    let canvas_h = height.min(2800);
    let mut canvas = image::RgbaImage::from_pixel(W, canvas_h, image::Rgba(BG));
    for (x, y, (pixels, pw, ph)) in placed {
        for py in 0..ph {
            for px in 0..pw {
                let sx = x + px;
                let sy = y + py;
                if sx >= W || sy >= canvas_h { continue; }
                let p = pixels[(py * pw + px) as usize];
                let a = ((p >> 24) & 0xFF) as u8;
                let r = ((p >> 16) & 0xFF) as u8;
                let g = ((p >> 8) & 0xFF) as u8;
                let b = (p & 0xFF) as u8;
                if a == 0 { continue; }
                let bg = canvas.get_pixel(sx, sy);
                let blend = |fg: u8, bg: u8, a: u8| -> u8 {
                    ((fg as u16 * a as u16 + bg as u16 * (255 - a as u16)) / 255) as u8
                };
                canvas.put_pixel(sx, sy, image::Rgba([
                    blend(r, bg[0], a), blend(g, bg[1], a), blend(b, bg[2], a), 255,
                ]));
            }
        }
    }
    if let Some(dir) = std::env::var_os("ZRUST_POPUP_RENDER_DIR") {
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        canvas.save(dir.join("file-b-render-2400.png")).unwrap();
    }
    // Sanity: every panel is non-empty and the board is 2400px wide.
    for (name, p) in [("idle", &idle), ("hover", &hover), ("loading", &loading), ("saved", &saved), ("failed", &failed), ("locked", &locked_panel), ("compact", &compact), ("expanded", &expanded)] {
        assert!(p.1 > 0 && p.2 > 0, "{name} empty render");
    }
    assert_eq!(canvas.width(), 2400);
}
