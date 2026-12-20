use super::*;

struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        static SEQ: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "zrust-settings-{}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
            SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }
    fn path(&self) -> PathBuf {
        self.0.join(".env")
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn missing_file_and_empty_file_use_defaults() {
    let temp = Temp::new();
    assert!(load(&temp.path()).unwrap().is_none());
    fs::write(temp.path(), "# empty\n").unwrap();
    assert!(load(&temp.path()).unwrap().unwrap() == Settings::default());
}

#[test]
fn roundtrip_preserves_all_fields_blank_filters_and_http_choice() {
    let temp = Temp::new();
    let mut original = Settings {
        node_url: "http://192.168.1.2:8790/prefix".to_string(),
        token: "synthetic-test-only".to_string(),
        account: String::new(),
        thread: String::new(),
        trust_http: true,
        monitor: r"\\.\DISPLAY2".to_string(),
        ..Settings::default()
    };
    save(&temp.path(), &original).unwrap();
    assert!(load(&temp.path()).unwrap().unwrap() == original);
    original.account = "account".to_string();
    original.thread = "conversation".to_string();
    original.trust_http = false;
    save(&temp.path(), &original).unwrap();
    assert!(load(&temp.path()).unwrap().unwrap() == original);
}

#[test]
fn escaping_roundtrips_quotes_backslashes_dollars_hash_unicode_and_whitespace() {
    let temp = Temp::new();
    let original = Settings {
        token: " quote\" slash\\ # hash $literal ${NO_EXPANSION} ' tab\tline\nreturn\r tiếng Việt "
            .to_string(),
        ..Settings::default()
    };
    save(&temp.path(), &original).unwrap();
    assert!(load(&temp.path()).unwrap().unwrap() == original);
}

#[test]
fn accepts_export_bom_crlf_comments_single_quotes_and_last_duplicate() {
    let parsed = parse("\u{feff}export ZRUST_NOTIFY_NODE_URL = 'https://example.test/a#b' # note\r\nZRUST_NOTIFY_TOKEN=first\r\nZRUST_NOTIFY_TOKEN=second#literal # comment\r\nZRUST_NOTIFY_ACCOUNT_ID=''\r\nZRUST_NOTIFY_TRUST_PRIVATE_HTTP=true\r\n").unwrap();
    assert_eq!(parsed.node_url, "https://example.test/a#b");
    assert_eq!(parsed.token, "second#literal");
    assert!(parsed.account.is_empty());
    assert!(parsed.trust_http);
}

#[test]
fn save_preserves_other_variables_and_comments_exactly_and_removes_duplicate_app_keys() {
    let temp = Temp::new();
    let unrelated = "# retain comments\r\nOTHER=\"value # literal\"\r\nexport CUSTOM='${LITERAL}'\r\nUNKNOWN_WITHOUT_EQUALS\r\n";
    fs::write(
        temp.path(),
        format!("{unrelated}ZRUST_NOTIFY_TOKEN=old\r\nexport ZRUST_NOTIFY_TOKEN=duplicate\r\n"),
    )
    .unwrap();
    save(&temp.path(), &Settings::default()).unwrap();
    let output = fs::read_to_string(temp.path()).unwrap();
    assert!(output.starts_with(unrelated));
    assert_eq!(output.matches("ZRUST_NOTIFY_TOKEN=").count(), 1);
    save(&temp.path(), &Settings::default()).unwrap();
    assert_eq!(fs::read_to_string(temp.path()).unwrap(), output);
    assert_eq!(
        fs::read_dir(&temp.0).unwrap().count(),
        1,
        "no leftover temporary credentials"
    );
}

#[test]
fn preserves_unrelated_last_line_without_newline() {
    let temp = Temp::new();
    fs::write(temp.path(), "OTHER=keep").unwrap();
    save(&temp.path(), &Settings::default()).unwrap();
    assert!(fs::read_to_string(temp.path())
        .unwrap()
        .starts_with("OTHER=keep\n"));
}

#[test]
fn malformed_app_values_do_not_load_or_overwrite_and_errors_never_echo_values() {
    let temp = Temp::new();
    for input in [
        "ZRUST_NOTIFY_TOKEN=\"synthetic-private-value",
        "ZRUST_NOTIFY_TOKEN=\"synthetic-private-value\"junk",
        "ZRUST_NOTIFY_TOKEN=\"synthetic-private-value\\q\"",
        "ZRUST_NOTIFY_TOKEN synthetic-private-value",
        "ZRUST_NOTIFY_TRUST_PRIVATE_HTTP=synthetic-private-value",
    ] {
        fs::write(temp.path(), input).unwrap();
        let error = load(&temp.path()).err().expect("corrupt app key must fail");
        assert!(!error.contains("synthetic-private-value"));
        assert!(save(&temp.path(), &Settings::default()).is_err());
        assert_eq!(fs::read_to_string(temp.path()).unwrap(), input);
    }
}

#[test]
fn non_utf8_and_unreadable_paths_fail_without_replacing_existing_data() {
    let temp = Temp::new();
    fs::write(temp.path(), [0xff, 0xfe]).unwrap();
    assert!(load(&temp.path()).is_err());
    assert!(save(&temp.path(), &Settings::default()).is_err());
    assert_eq!(fs::read(temp.path()).unwrap(), [0xff, 0xfe]);
    assert!(load(&temp.0).is_err());
    assert!(save(&temp.0, &Settings::default()).is_err());
    assert!(save(&temp.0.join("missing").join(".env"), &Settings::default()).is_err());
}

#[test]
fn resolves_next_to_executable_not_working_directory() {
    assert_eq!(
        path_for_executable(Path::new("deploy/Zrust.NotifyCpui.exe")),
        Some(PathBuf::from("deploy/.env"))
    );
}

#[test]
fn changelog_seen_roundtrip_and_old_file_without_key_loads() {
    let temp = Temp::new();
    // Old .env without the new key still loads (default empty).
    fs::write(temp.path(), "ZRUST_NOTIFY_NODE_URL=\"http://127.0.0.1:8790\"\n").unwrap();
    let loaded = load(&temp.path()).unwrap().unwrap();
    assert_eq!(loaded.changelog_seen_version, "");
    let mut s = Settings::default();
    s.changelog_seen_version = "0.1.29".into();
    save(&temp.path(), &s).unwrap();
    assert_eq!(load(&temp.path()).unwrap().unwrap().changelog_seen_version, "0.1.29");
}

#[test]
fn window_positions_roundtrip_per_monitor_and_old_file_defaults_empty() {
    let temp = Temp::new();
    fs::write(temp.path(), "ZRUST_NOTIFY_NODE_URL=\"http://127.0.0.1:8790\"\n").unwrap();
    let loaded = load(&temp.path()).unwrap().unwrap();
    assert!(loaded.window_positions.is_empty());
    assert_eq!(loaded.window_monitor, "");

    let mut s = Settings::default();
    s.node_url = "http://192.168.1.2:8790".into();
    s.window_positions.insert(
        r"\\.\DISPLAY1".into(),
        crate::winpos::SavedWindow { x: 120, y: 24, w: 720, h: 900 },
    );
    s.window_positions.insert(
        r"\\.\DISPLAY2".into(),
        crate::winpos::SavedWindow { x: -1900, y: -180, w: 800, h: 700 },
    );
    s.window_monitor = r"\\.\DISPLAY2".into();
    save(&temp.path(), &s).unwrap();
    let back = load(&temp.path()).unwrap().unwrap();
    assert_eq!(back.window_positions, s.window_positions);
    assert_eq!(back.window_monitor, r"\\.\DISPLAY2");
    assert_eq!(back.node_url, "http://192.168.1.2:8790");
    let mut again = back.clone();
    again.window_monitor = r"\\.\DISPLAY1".into();
    save(&temp.path(), &again).unwrap();
    let back2 = load(&temp.path()).unwrap().unwrap();
    assert_eq!(back2.window_positions.len(), 2);
    assert_eq!(back2.window_monitor, r"\\.\DISPLAY1");
}

#[test]
fn corrupt_window_positions_json_does_not_load_or_overwrite_settings() {
    let temp = Temp::new();
    let valid_json = serde_json::to_string(&crate::winpos::WindowPositions::from([
        (r"\\.\DISPLAY1".to_string(), crate::winpos::SavedWindow { x: 10, y: 20, w: 720, h: 900 }),
    ])).unwrap();
    let good = format!(
        "KEEP_ME=1\nZRUST_NOTIFY_NODE_URL=\"http://127.0.0.1:8790\"\nZRUST_NOTIFY_WINDOW_POSITIONS={}\nZRUST_NOTIFY_WINDOW_MONITOR={}\n",
        quoted(&valid_json), quoted(r"\\.\DISPLAY1")
    );
    fs::write(temp.path(), &good).unwrap();
    let ok = load(&temp.path()).unwrap().unwrap();
    assert_eq!(ok.window_positions.len(), 1);
    assert_eq!(ok.window_positions[r"\\.\DISPLAY1"].y, 20);

    // Malformed JSON (truncated / type mismatch / array / null) is rejected
    // as a whole: load errors, other settings are not applied, save refuses
    // to overwrite and the file stays byte-identical.
    for bad in ["{not json", "[]", r#"{"\\.\DISPLAY1":{"x":"left"}}"#, "null"] {
        let text = format!(
            "KEEP_ME=1\nZRUST_NOTIFY_NODE_URL=\"http://127.0.0.1:8790\"\nZRUST_NOTIFY_WINDOW_POSITIONS={}\n",
            quoted(bad)
        );
        fs::write(temp.path(), &text).unwrap();
        assert!(load(&temp.path()).is_err(), "bad value must be rejected: {bad}");
        assert!(save(&temp.path(), &Settings::default()).is_err());
        assert_eq!(fs::read_to_string(temp.path()).unwrap(), text);
    }
}

#[test]
fn window_positions_without_w_h_still_parse_for_forward_compat() {
    let temp = Temp::new();
    let json = serde_json::json!({ r"\\.\DISPLAY1": { "x": 5, "y": 6 } }).to_string();
    fs::write(
        temp.path(),
        format!("ZRUST_NOTIFY_WINDOW_POSITIONS={}\n", quoted(&json)),
    ).unwrap();
    let loaded = load(&temp.path()).unwrap().unwrap();
    let entry = loaded.window_positions[r"\\.\DISPLAY1"];
    assert_eq!((entry.x, entry.y, entry.w, entry.h), (5, 6, 0, 0));
}

#[test]
fn bubble_positions_roundtrip_preserve_other_keys_and_corrupt_not_overwritten() {
    let temp = Temp::new();
    fs::write(temp.path(), "# keep me\nCUSTOM_KEY=value\n").unwrap();
    let mut original = Settings::default();
    original.bubble_positions.insert(
        r"\\.\DISPLAY1".into(),
        crate::winpos::SavedBubble { x: 640, y: 320 },
    );
    original.token = "synthetic-token".into();
    save(&temp.path(), &original).unwrap();
    let text = fs::read_to_string(temp.path()).unwrap();
    assert!(text.contains("ZRUST_NOTIFY_BUBBLE_POSITIONS="));
    assert!(text.contains("CUSTOM_KEY=value"));
    let loaded = load(&temp.path()).unwrap().unwrap();
    assert!(loaded == original);
    assert_eq!(loaded.bubble_positions[&r"\\.\DISPLAY1".to_string()], crate::winpos::SavedBubble { x: 640, y: 320 });
    // Corrupt value in .env: load reports an error and save refuses to overwrite.
    fs::write(temp.path(), "ZRUST_NOTIFY_BUBBLE_POSITIONS=\"not-json\"\n").unwrap();
    assert!(load(&temp.path()).is_err());
    assert!(save(&temp.path(), &original).is_err());
    assert_eq!(fs::read_to_string(temp.path()).unwrap(), "ZRUST_NOTIFY_BUBBLE_POSITIONS=\"not-json\"\n");
}

#[test]
fn chat_save_local_toggles_roundtrip_through_env() {
    let temp = Temp::new();
    let mut original = Settings::default();
    original.chat_save_local.set("acc", "conv1", true);
    original.chat_save_local.set("acc", "conv2", true);
    original.chat_save_local.set("acc", "conv1", false);
    save(&temp.path(), &original).unwrap();
    let loaded = load(&temp.path()).unwrap().unwrap();
    assert_eq!(loaded.chat_save_local, original.chat_save_local);
    assert!(!loaded.chat_save_local.is_enabled("acc", "conv1"));
    assert!(loaded.chat_save_local.is_enabled("acc", "conv2"));
    let raw = fs::read_to_string(temp.path()).unwrap();
    assert!(raw.contains("ZRUST_NOTIFY_CHAT_SAVE_LOCAL="));
}
