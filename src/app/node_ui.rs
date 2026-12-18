//! unfit-c node warning UI: banner inside the Kết nối card and the
//! per-check "Chi tiết" panel. Pure view code so app.rs owns state and
//! tests can assert labels/actions without a live node.
//!
//! Accessibility: warning is never conveyed by colour alone — the banner
//! carries an icon + Vietnamese text, the tray tooltip/status text carries
//! the warning text, and detail rows show a text status label (LỖI / CẢNH
//! BÁO / ĐẠT / THÔNG TIN) alongside the warning icon. The banner has no
//! close button (owner 2026-12-18): it disappears only when the node check
//! clears. Keyboard focus ring/pressed/disabled/loading come from CPUI
//! buttons; no layout shift on hover/press or warning text changes.

use cpui::{Color, IconName, Style, Tone, Ui};

use zrust_notify_cpui::engine::{FitnessIssue, IssueSeverity, PreflightOutcome};

pub const WARN_BG: Color = Color::hex(0x3a2a0a);
/// Amber border tuned to WCAG 2.1 non-text contrast: 4.51:1 against the
/// dark-theme card surface `CARD_SURFACE` (4.56:1 on the sampled #1e1e22
/// card pixel) and 3.81:1 against `WARN_BG` (the old 0x8a5a12 was only
/// 2.78-2.81:1 on the card).
pub const WARN_BORDER: Color = Color::hex(0xb57a1f);
pub const WARN_TEXT: Color = Color::hex(0xfef3c7);
pub const WARN_ICON: Color = Color::hex(0xfbbf24);
/// cpui `Theme::dark().surface` / card background behind the banner.
pub const CARD_SURFACE: Color = Color::hex(0x1f1f23);
const PANEL_BG: Color = Color::hex(0x1f1f23);
const PANEL_BORDER: Color = Color::hex(0x3f3f46);
const INFO_ICON: Color = Color::hex(0x93c5fd);

#[derive(Default, Debug, PartialEq, Eq)]
pub struct NodeUiAction {
    pub toggle_detail: bool,
    pub close_detail: bool,
    pub recheck: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IssueRow {
    pub name_vi: String,
    pub check: String,
    pub status: String,
    pub detail: String,
    pub satellite: Option<String>,
    pub account: Option<String>,
    pub severity: IssueSeverity,
}

impl IssueRow {
    pub fn from_issue(issue: &FitnessIssue) -> Self {
        Self {
            name_vi: issue.name_vi.clone(),
            check: issue.check.clone(),
            status: issue.status.clone(),
            detail: issue.detail.clone(),
            satellite: issue.satellite.clone(),
            account: issue.account.clone(),
            severity: issue.severity,
        }
    }

    pub fn status_label(&self) -> &'static str {
        if matches!(self.severity, IssueSeverity::Info) {
            return if self.status == "fail" { "LỖI" } else { "THÔNG TIN" };
        }
        match self.status.as_str() {
            "fail" => "LỖI",
            "warn" => "CẢNH BÁO",
            "ok" => "ĐẠT",
            _ => "THÔNG TIN",
        }
    }

    /// Title: Vietnamese name + raw check code (so operators can map back
    /// to the manifest). Satellite/account scope appended when present.
    pub fn title(&self) -> String {
        // Vietnamese name + raw check code; satellite/account scope lives
        // on the detail line so the title fits one line without ellipsis.
        format!("{} ({})", self.name_vi, self.check)
    }

    pub fn detail_line(&self) -> String {
        let mut parts = Vec::new();
        if let Some(d) = Some(self.detail.as_str()).filter(|d| !d.is_empty()) {
            parts.push(d.to_string());
        }
        if let Some(sat) = self.satellite.as_deref().filter(|s| !s.is_empty()) {
            if !self.detail.contains(sat) {
                parts.push(format!("vệ tinh: {sat}"));
            }
        }
        if let Some(acc) = self.account.as_deref().filter(|s| !s.is_empty()) {
            if !self.detail.contains(acc) {
                parts.push(format!("tài khoản: {acc}"));
            }
        }
        parts.join(" — ")
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DetailView {
    pub warnings: Vec<IssueRow>,
    pub infos: Vec<IssueRow>,
    pub checked_label: Option<String>,
    pub rechecking: bool,
    pub recheck_error: Option<String>,
    pub can_recheck: bool,
}

impl DetailView {
    pub fn from_outcome(
        outcome: Option<&PreflightOutcome>,
        checked_label: Option<String>,
        rechecking: bool,
        recheck_error: Option<String>,
        can_recheck: bool,
    ) -> Self {
        let mut warnings = Vec::new();
        let mut infos = Vec::new();
        if let Some(o) = outcome {
            for i in &o.issues {
                let row = IssueRow::from_issue(i);
                match i.severity {
                    IssueSeverity::Warning => warnings.push(row),
                    // Blocking never reaches this panel while live; keep it
                    // visible as a warning-style row if a stale snapshot has
                    // one so no check is silently dropped.
                    IssueSeverity::Blocking => warnings.push(row),
                    IssueSeverity::Info => infos.push(row),
                }
            }
        }
        Self {
            warnings,
            infos,
            checked_label,
            rechecking,
            recheck_error,
            can_recheck,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.warnings.is_empty() && self.infos.is_empty()
    }
}

/// Compact one-line banner caption: the connected lead plus the heaviest
/// warning's Vietnamese name and the real remaining count. The full warning
/// sentence + every check stay in the "Chi tiết" panel and the banner's
/// tooltip, so the one-line ellipsis never hides where to look.
pub fn banner_caption(outcome: &PreflightOutcome) -> Option<String> {
    let warns = outcome.warnings();
    if warns.is_empty() {
        return None;
    }
    let heaviest = warns
        .iter()
        .min_by_key(|i| if i.check == "cursor_valid" { 0u8 } else { 1u8 })
        .copied()?;
    let mut out = format!(
        "Đã kết nối — vẫn nhận tin. Cảnh báo: {}",
        heaviest.name_vi
    );
    if warns.len() > 1 {
        out.push_str(&format!(" (và {} mục nữa)", warns.len() - 1));
    }
    Some(out)
}

/// Yellow warning banner inside the Kết nối card. No close button.
/// Text is a single ellipsized line (`truncate`) at a fixed height so the
/// "Chi tiết" button is never pushed or clipped; the full text is in the
/// tooltip and the detail panel. Returns true when the button was pressed.
pub fn warning_banner(ui: &mut Ui<'_>, text: &str, detail_open: bool) -> bool {
    let label = if detail_open { "Ẩn chi tiết" } else { "Chi tiết" };
    let mut clicked = false;
    ui.container(
        Style::row()
            .w_fill()
            .items_center()
            .gap(10.0)
            .px(12.0)
            .py(10.0)
            .rounded(8.0)
            .bg(WARN_BG)
            .border(1.0, WARN_BORDER),
    )
    .children(|ui| {
        ui.icon(IconName::Warning)
            .size(18.0)
            .text_color(WARN_ICON);
        ui.text(text)
            .w_fill()
            .truncate()
            .tooltip(text)
            .text_color(WARN_TEXT)
            .font_medium();
        if ui.button(label).small().clicked() {
            clicked = true;
        }
    });
    clicked
}

/// Full per-check detail panel shown under the banner when the user asks
/// for it. Keeps the previous good list visible while a re-check is
/// running or fails; shows empty/loading/error states explicitly.
pub fn detail_panel(ui: &mut Ui<'_>, view: &DetailView) -> NodeUiAction {
    let mut action = NodeUiAction::default();
    let border = PANEL_BORDER;
    ui.container(
        Style::column()
            .w_fill()
            .gap(10.0)
            .p(12.0)
            .rounded(8.0)
            .bg(PANEL_BG)
            .border(1.0, border),
    )
    .children(|ui| {
        ui.row().w_fill().items_center().gap(8.0).children(|ui| {
            ui.icon(IconName::Info).size(16.0);
            ui.text("Chi tiết kiểm tra node").font_bold().w_fill();
            if let Some(t) = view.checked_label.as_deref() {
                ui.text(format!("Kiểm lúc {t}")).muted();
            }
            if ui.button("Đóng").small().ghost().clicked() {
                action.close_detail = true;
            }
        });

        if let Some(err) = view.recheck_error.as_deref() {
            ui.alert(format!("Kiểm lại thất bại: {err}")).danger();
        }

        if view.rechecking {
            ui.container(
                Style::row()
                    .w_fill()
                    .items_center()
                    .gap(8.0)
                    .px(10.0)
                    .py(8.0)
                    .rounded(6.0)
                    .bg(Color::hex(0x27272a)),
            )
            .children(|ui| {
                ui.icon(IconName::Info).size(16.0).text_color(INFO_ICON);
                ui.text("Đang kiểm tra lại node…").font_medium();
            });
        }

        let warnings = &view.warnings;
        let infos = &view.infos;
        let has_outcome = !view.is_empty() || view.checked_label.is_some();
        if !view.rechecking {
            if !has_outcome {
                ui.text("Chưa có kết quả kiểm tra node.").muted();
            } else if warnings.is_empty() {
                ui.container(
                    Style::row()
                        .w_fill()
                        .items_center()
                        .gap(8.0)
                        .px(10.0)
                        .py(8.0)
                        .rounded(6.0)
                        .bg(Color::hex(0x14261a))
                        .border(1.0, Color::hex(0x2f6b3f)),
                )
                .children(|ui| {
                    ui.icon(IconName::Check)
                        .size(16.0)
                        .text_color(Color::hex(0x4ade80));
                    ui.text("Mọi mục kiểm tra đều đạt — không có cảnh báo.")
                        .text_color(Color::hex(0xdcfce7));
                });
            }
        }

        if !warnings.is_empty() {
            ui.text(format!("Cảnh báo ({})", warnings.len()))
                .font_medium()
                .muted();
            ui.scroll().w_fill().max_h(280.0).children(|ui| {
                ui.column().w_fill().gap(8.0).children(|ui| {
                    for row in warnings {
                        issue_row(ui, row, true);
                    }
                });
            });
        }

        if !infos.is_empty() {
            ui.text(format!("Thông tin thêm ({})", infos.len()))
                .font_medium()
                .muted();
            ui.column().w_fill().gap(6.0).children(|ui| {
                for row in infos {
                    issue_row(ui, row, false);
                }
            });
        }

        ui.separator();
        ui.row().w_fill().items_center().gap(10.0).children(|ui| {
            let btn = ui
                .button("Kiểm lại ngay")
                .primary()
                .loading(view.rechecking)
                .disabled(!view.can_recheck || view.rechecking);
            if btn.clicked() {
                action.recheck = true;
            }
            ui.text("Tự kiểm lại mỗi 60 giây khi còn cảnh báo. Esc để đóng.")
                .muted()
                .w_fill();
        });
    });
    action
}

fn issue_row(ui: &mut Ui<'_>, row: &IssueRow, warning: bool) {
    let icon = if warning {
        IconName::Warning
    } else {
        IconName::Info
    };
    let icon_color = if warning {
        WARN_ICON
    } else {
        INFO_ICON
    };
    let status_color = if warning {
        Color::hex(0xfcd34d)
    } else {
        INFO_ICON
    };
    ui.container(
        Style::column()
            .w_fill()
            .gap(4.0)
            .px(10.0)
            .py(8.0)
            .rounded(6.0)
            .bg(Color::hex(0x27272a)),
    )
    .children(|ui| {
        ui.row().w_fill().items_center().gap(8.0).children(|ui| {
            ui.icon(icon).size(16.0).text_color(icon_color);
            ui.text(row.title()).w_fill().line_clamp(2).font_medium();
            ui.text(row.status_label())
                .font_bold()
                .text_color(status_color);
        });
        let detail = row.detail_line();
        if !detail.is_empty() {
            ui.text(detail).muted().w_fill();
        }
    });
}

/// Render a muted helper line used above/beside the banner in tests.
pub fn summary_count(view: &DetailView) -> String {
    format!(
        "{} cảnh báo · {} mục thông tin",
        view.warnings.len(),
        view.infos.len()
    )
}

/// Tone used by panel tests to ensure warning/info are distinct, not colour-only.
pub fn warning_icon() -> IconName {
    IconName::Warning
}

pub fn warning_tone() -> Tone {
    Tone::Warning
}
