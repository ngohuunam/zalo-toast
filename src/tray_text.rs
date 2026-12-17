//! Pure tray text helpers shared by the Windows tray host and Linux tests.
//!
//! Tooltips name both click paths and the background-run semantics: left-click
//! opens the main app, right-click opens the tray menu where "Danh bạ" toggles
//! background run (ON shows the panel immediately; when hidden later, hover
//! the real left screen edge to show it again).

/// Base tooltip: left-click opens the app, right-click opens the tray menu.
pub fn tooltip(title: &str) -> String {
    format!("{title} — nhấp mở app · chuột phải: Danh bạ (bật/tắt chạy nền · bật = hiện panel · rê mép trái khi ẩn để hiện)")
}

/// Tooltip variant while notifications are on/off: keeps the on/off state +
/// Ctrl+Shift+M and still states the right-click/background-run path.
pub fn tooltip_notifications(title: &str, enabled: bool) -> String {
    format!(
        "{title} — thông báo {} — Ctrl+Shift+M · nhấp mở app · chuột phải: Danh bạ (bật/tắt chạy nền · bật = hiện panel · rê mép trái khi ẩn để hiện)",
        if enabled { "bật" } else { "tạm tắt" }
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tooltips_state_click_paths_and_background_toggle() {
        assert_eq!(
            tooltip("Zalo Toast v9"),
            "Zalo Toast v9 — nhấp mở app · chuột phải: Danh bạ (bật/tắt chạy nền · bật = hiện panel · rê mép trái khi ẩn để hiện)"
        );
        let on = tooltip_notifications("Zalo Toast v9", true);
        assert!(on.contains("thông báo bật"));
        assert!(on.contains("Ctrl+Shift+M"));
        assert!(on.contains("chuột phải: Danh bạ (bật/tắt chạy nền · bật = hiện panel · rê mép trái khi ẩn để hiện)"));
        let off = tooltip_notifications("Zalo Toast v9", false);
        assert!(off.contains("thông báo tạm tắt"));
        for tip in [tooltip("Zalo Toast v9"), on, off] {
            assert!(tip.contains("nhấp mở app"), "{tip}");
            assert!(tip.contains("bật/tắt chạy nền"), "{tip}");
            assert!(tip.contains("rê mép trái khi ẩn để hiện"), "{tip}");
        }
    }
}
