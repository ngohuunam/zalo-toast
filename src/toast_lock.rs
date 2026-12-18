//! Header lock/block indicator (atom lock-c).
//!
//! Visibility is driven only by the explicit advisory `interaction.can_reply
//! == Some(false)`: missing (`None`) or allowed (`Some(true)`) stays fail-open.
//! Group chats show an amber padlock; 1-1 chats show a light-red circle-slash.
//! The tooltip text comes from `interaction.reason` with a fallback by
//! `is_group` when the reason is empty or unknown.

use crate::engine::Message;

/// Icon box and the gap to the conversation name (logical px): together they
/// consume 20 logical px from the title's existing truncating budget.
pub const ICON_SIZE: f32 = 16.0;
pub const ICON_GAP: f32 = 4.0;
/// Vector stroke width (logical px) for both icons.
pub const ICON_STROKE: f32 = 1.6;
pub const COLOR_GROUP_LOCKED: u32 = 0xfbbf24;
pub const COLOR_COUNTERPART_BLOCKED: u32 = 0xfca5a5;
pub const HOVER_CELL_BG: u32 = 0x2e2e33;
pub const HOVER_CELL_RADIUS: f32 = 8.0;
/// CPUI built-in tooltip delay chosen for the header icon (mockup 250 ms).
pub const TOOLTIP_DELAY_MS: u64 = 250;

pub const TIP_GROUP_LOCKED: &str = "Nhóm đã tắt chat — không thể trả lời";
pub const TIP_BLOCKED: &str = "Đã chặn — không thể trả lời";
pub const TIP_NOT_MEMBER: &str = "Nhóm không cho trả lời";

/// Which vector glyph marks a card whose interaction is explicitly locked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LockIcon {
    GroupLocked,
    CounterpartBlocked,
}

impl LockIcon {
    pub const fn color(self) -> u32 {
        match self {
            LockIcon::GroupLocked => COLOR_GROUP_LOCKED,
            LockIcon::CounterpartBlocked => COLOR_COUNTERPART_BLOCKED,
        }
    }
}

/// Icon for a card: only `can_reply == Some(false)`; `None`/`Some(true)` none.
pub fn lock_icon(message: &Message) -> Option<LockIcon> {
    let locked = message.interaction.as_ref().and_then(|i| i.can_reply) == Some(false);
    if !locked {
        return None;
    }
    Some(if message.is_group {
        LockIcon::GroupLocked
    } else {
        LockIcon::CounterpartBlocked
    })
}

/// Map `interaction.reason` to the tooltip sentence; empty/unknown fall back
/// by `is_group` (group: group-locked sentence, 1-1: blocked sentence).
pub fn lock_reason_tooltip(reason: &str, is_group: bool) -> &'static str {
    match reason {
        "group_locked" => TIP_GROUP_LOCKED,
        "counterpart_blocked" => TIP_BLOCKED,
        "not_member" => TIP_NOT_MEMBER,
        _ if is_group => TIP_GROUP_LOCKED,
        _ => TIP_BLOCKED,
    }
}

/// Tooltip for a locked card (None when no icon is drawn).
pub fn lock_tooltip(message: &Message) -> Option<&'static str> {
    lock_icon(message)?;
    let reason = message
        .interaction
        .as_ref()
        .map_or("", |i| i.reason.as_str());
    Some(lock_reason_tooltip(reason, message.is_group))
}

/// Caller recovery condition: an unknown advisory (`can_reply == None`) needs
/// the interaction-state probe for BOTH group and 1-1 messages. Once any
/// advisory arrived (`Some(true)` or `Some(false)`) no probe is issued.
pub fn interaction_probe_due(message: &Message) -> bool {
    message
        .interaction
        .as_ref()
        .and_then(|i| i.can_reply)
        .is_none()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::Interaction;

    fn msg(is_group: bool, interaction: Option<Interaction>) -> Message {
        let mut m = Message::display_only("a", "c", "Name", "Sender", "body", "", is_group, 1);
        m.interaction = interaction;
        m
    }

    fn adv(can_reply: Option<bool>, reason: &str) -> Option<Interaction> {
        Some(Interaction {
            can_reply,
            reason: reason.to_string(),
            basis: String::new(),
        })
    }

    #[test]
    fn icon_is_group_padlock_or_direct_circle_slash_only_for_explicit_false() {
        assert_eq!(
            lock_icon(&msg(true, adv(Some(false), "group_locked"))),
            Some(LockIcon::GroupLocked)
        );
        assert_eq!(
            lock_icon(&msg(false, adv(Some(false), "counterpart_blocked"))),
            Some(LockIcon::CounterpartBlocked)
        );
        // fail-open: no advisory, unknown can_reply, or explicit true -> no icon
        for is_group in [true, false] {
            assert_eq!(lock_icon(&msg(is_group, None)), None);
            assert_eq!(lock_icon(&msg(is_group, adv(None, ""))), None);
            assert_eq!(lock_icon(&msg(is_group, adv(Some(true), ""))), None);
        }
        assert_eq!(LockIcon::GroupLocked.color(), COLOR_GROUP_LOCKED);
        assert_eq!(LockIcon::CounterpartBlocked.color(), COLOR_COUNTERPART_BLOCKED);
    }

    #[test]
    fn reason_maps_to_all_four_tooltip_branches_and_fallback() {
        assert_eq!(lock_reason_tooltip("group_locked", true), "Nhóm đã tắt chat — không thể trả lời");
        assert_eq!(lock_reason_tooltip("counterpart_blocked", false), "Đã chặn — không thể trả lời");
        assert_eq!(lock_reason_tooltip("not_member", true), "Nhóm không cho trả lời");
        // unknown to a known reason still trusts the reason over is_group
        assert_eq!(lock_reason_tooltip("not_member", false), "Nhóm không cho trả lời");
        // empty/unknown reason falls back by is_group
        assert_eq!(lock_reason_tooltip("", true), "Nhóm đã tắt chat — không thể trả lời");
        assert_eq!(lock_reason_tooltip("", false), "Đã chặn — không thể trả lời");
        assert_eq!(lock_reason_tooltip("weird", true), "Nhóm đã tắt chat — không thể trả lời");
        assert_eq!(lock_reason_tooltip("weird", false), "Đã chặn — không thể trả lời");
        // tooltip is only attached to a locked card (icon draws)
        assert_eq!(
            lock_tooltip(&msg(true, adv(Some(false), "group_locked"))),
            Some("Nhóm đã tắt chat — không thể trả lời")
        );
        assert_eq!(
            lock_tooltip(&msg(false, adv(Some(false), "counterpart_blocked"))),
            Some("Đã chặn — không thể trả lời")
        );
        assert_eq!(lock_tooltip(&msg(false, adv(Some(true), "counterpart_blocked"))), None);
        assert_eq!(lock_tooltip(&msg(true, None)), None);
    }

    #[test]
    fn probe_runs_for_direct_and_group_when_unknown_but_not_after_any_advisory() {
        // 1-1 with no advisory at all: the caller must probe {"to": id}
        assert!(interaction_probe_due(&msg(false, None)));
        // advisory object without can_reply is still unknown
        assert!(interaction_probe_due(&msg(false, adv(None, ""))));
        // group unknown still probes {"group": id}
        assert!(interaction_probe_due(&msg(true, None)));
        assert!(interaction_probe_due(&msg(true, adv(None, ""))));
        // once any advisory arrived, neither group nor 1-1 probes again
        for is_group in [true, false] {
            assert!(!interaction_probe_due(&msg(is_group, adv(Some(true), "group_locked"))));
            assert!(!interaction_probe_due(&msg(is_group, adv(Some(false), "group_locked"))));
            assert!(!interaction_probe_due(&msg(is_group, adv(Some(false), "counterpart_blocked"))));
        }
    }
}
