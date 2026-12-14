//! Session-local conversations observed on the node's incoming message stream.

use crate::cards::ToastFilter;
use crate::engine::{ConversationKey, Message};
use std::collections::{HashSet, VecDeque};

const MAX_RECENT: usize = 256;

#[derive(Clone, Debug)]
pub struct Contact {
    pub account: String,
    pub conversation_id: String,
    pub name: String,
    pub is_group: bool,
    pub can_reply: Option<bool>,
}

impl Contact {
    pub fn popup_key(&self) -> String {
        let kind = if self.is_group { "group" } else { "direct" };
        format!("{kind}:{}", self.conversation_id)
    }

    pub fn label(&self) -> String {
        let kind = if self.is_group { "Nhóm" } else { "Cá nhân" };
        let lock = match self.can_reply {
            Some(false) => "Đã khóa trả lời · ",
            Some(true) => "Có thể trả lời · ",
            None => "",
        };
        // A native LISTBOX takes a single NUL-terminated line. Keep the actual
        // identifiers unchanged for selection, even if their display is cleaned.
        format!("{lock}{kind} · {} · {}", self.name, self.account).replace(
            |c: char| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}'),
            " ",
        )
    }

    /// Select the exact local conversation without creating a pin or reply target.
    pub fn filter(&self) -> ToastFilter {
        ToastFilter::for_contact(&self.account, &self.conversation_id, self.is_group)
    }
}

#[derive(Default)]
pub struct Directory {
    recent: VecDeque<(ConversationKey, Contact)>,
    locked: HashSet<ConversationKey>,
}

impl Directory {
    pub fn observe(&mut self, msg: &Message) {
        if msg.account.trim().is_empty() || msg.conversation_id.trim().is_empty() {
            return;
        }
        let Some(key) = msg.conversation_key() else {
            return;
        };
        let position = self.recent.iter().position(|(k, _)| k == &key);
        let advisory = msg.interaction.as_ref().and_then(|i| i.can_reply);
        match advisory {
            Some(false) => {
                self.locked.insert(key.clone());
            }
            Some(true) => {
                self.locked.remove(&key);
            }
            None => {}
        }
        if let Some(index) = position {
            let contact = &mut self.recent[index].1;
            if let Some(can_reply) = advisory {
                contact.can_reply = Some(can_reply);
            } else if self.locked.contains(&key) {
                contact.can_reply = Some(false);
            }
        }
        // Replays only refresh metadata. Never promote or resurrect a row.
        if msg.advisory_update_only {
            return;
        }
        let mut contact = position
            .and_then(|i| self.recent.remove(i))
            .map(|(_, c)| c)
            .unwrap_or_else(|| Contact {
                account: msg.account.clone(),
                conversation_id: msg.conversation_id.clone(),
                name: msg.conversation_id.clone(),
                is_group: msg.is_group,
                can_reply: advisory.or_else(|| self.locked.contains(&key).then_some(false)),
            });
        let name = msg.conversation_name.trim();
        if !name.is_empty() {
            contact.name = name.to_owned();
        } else if !msg.is_group && !msg.sender.trim().is_empty() {
            contact.name = msg.sender.trim().to_owned();
        }
        self.recent.push_front((key, contact));
        self.recent.truncate(MAX_RECENT);
    }

    pub fn search(&self, query: &str) -> Vec<Contact> {
        let query = query.trim().to_lowercase();
        self.recent
            .iter()
            .map(|(_, contact)| contact)
            .filter(|contact| {
                query.is_empty()
                    || contact.label().to_lowercase().contains(&query)
                    || contact.conversation_id.to_lowercase().contains(&query)
            })
            .cloned()
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{cards::Manager, engine::Interaction};

    fn message(account: &str, id: &str, name: &str, group: bool) -> Message {
        Message::display_only(account, id, name, "Ánh", "private body", "m1", group, 1)
    }

    #[test]
    fn search_uses_observed_metadata_and_never_names_a_group_after_its_sender() {
        let mut dir = Directory::default();
        dir.observe(&message("", "room", "Demo", false));
        dir.observe(&message("work", " ", "Demo", false));
        assert!(dir.search("").is_empty());
        dir.observe(&message("work", "dm7", "", false));
        dir.observe(&message("home", "g8", "", true));
        assert_eq!(dir.search(" ánh ").len(), 1);
        assert_eq!(dir.search("NHÓM")[0].name, "g8");
        assert_eq!(dir.search("WORK")[0].name, "Ánh");
        dir.observe(&message("home", "g8", "Hà Nội\nA\0B\u{2028}C", true));
        assert_eq!(dir.search("hÀ nỘi")[0].conversation_id, "g8");
        assert_eq!(dir.search("G8")[0].label(), "Nhóm · Hà Nội A B C · home");
        assert!(dir.search("private body").is_empty());
    }

    #[test]
    fn advisory_replay_only_locks_the_matching_row_in_place() {
        let mut dir = Directory::default();
        let mut group = message("work", "room", "Team", true);
        dir.observe(&group);
        dir.observe(&message("work", "room", "Direct", false));
        dir.observe(&message("home", "room", "Other", true));
        group.advisory_update_only = true;
        group.conversation_name = "Stale".into();
        group.interaction = Some(Interaction {
            can_reply: Some(false),
            reason: String::new(),
            basis: String::new(),
        });
        dir.observe(&group);
        let rows = dir.search("");
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].can_reply, None);
        assert_eq!(rows[1].can_reply, None);
        assert_eq!(rows[2].name, "Team");
        assert!(rows[2].label().contains("khóa trả lời"));
        group.advisory_update_only = false;
        group.interaction = None;
        group.conversation_name = "Renamed".into();
        dir.observe(&group);
        let rows = dir.search("");
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].name, "Renamed");
        assert_eq!(rows[0].can_reply, Some(false));
    }

    #[test]
    fn explicit_lock_survives_eviction_until_explicit_unlock() {
        let mut dir = Directory::default();
        let mut group = message("work", "locked-room", "Team", true);
        group.interaction = Some(Interaction {
            can_reply: Some(false),
            reason: String::new(),
            basis: String::new(),
        });
        dir.observe(&group);
        for i in 0..MAX_RECENT {
            dir.observe(&message("work", &format!("filler-{i}"), "Room", true));
        }
        assert!(dir
            .search("")
            .iter()
            .all(|row| row.conversation_id != "locked-room"));

        let returned = message("work", "locked-room", "Team", true);
        dir.observe(&returned);
        let row = dir
            .search("")
            .into_iter()
            .find(|row| row.conversation_id == "locked-room")
            .unwrap();
        assert_eq!(row.can_reply, Some(false));
        assert!(row.label().contains("Đã khóa trả lời"));

        let mut unlock = returned.clone();
        unlock.interaction = Some(Interaction {
            can_reply: Some(true),
            reason: String::new(),
            basis: String::new(),
        });
        dir.observe(&unlock);
        assert_eq!(dir.search("")[0].can_reply, Some(true));
        for i in 0..MAX_RECENT {
            dir.observe(&message("work", &format!("later-{i}"), "Room", true));
        }
        dir.observe(&returned);
        let row = dir
            .search("")
            .into_iter()
            .find(|row| row.conversation_id == "locked-room")
            .unwrap();
        assert_eq!(row.can_reply, None);
        assert!(!row.label().contains("Đã khóa trả lời"));
    }

    #[test]
    fn recent_is_bounded_and_replay_cannot_resurrect_evicted_rows() {
        let mut dir = Directory::default();
        for i in 0..=MAX_RECENT {
            dir.observe(&message("work", &i.to_string(), "Room", true));
        }
        let mut replay = message("work", "0", "Evicted", true);
        replay.advisory_update_only = true;
        dir.observe(&replay);
        let rows = dir.search("");
        assert_eq!(rows.len(), MAX_RECENT);
        assert_eq!(rows.last().unwrap().conversation_id, "1");
        assert!(dir.search("Evicted").is_empty());
    }

    #[test]
    fn selection_filters_production_cards_by_account_and_id_without_losing_history() {
        let mut dir = Directory::default();
        let manager = Manager::new(None);
        let selected = message("work", "room", "Team", true);
        dir.observe(&selected);
        let id = manager.add(selected);
        manager.add(message("work2", "room", "Team", true));
        manager.add(message("work", "room2", "Team", true));
        manager.add(message("work", "room", "Direct", false));
        manager.add(message("work", "other", "ROOM", true));
        let mut filter = dir.search("Team")[0].filter();
        assert_eq!(filter.account, "work");
        assert_eq!(filter.conversation, "room");
        assert_eq!(filter.keyword, r#"@pin:[1,"work","room",true]"#);
        manager.set_filter(filter.clone());
        let visible = manager.snapshot();
        assert_eq!(visible.len(), 1);
        assert_eq!(visible[0].id, id);
        assert_eq!(manager.filtered_count(), 4);

        filter.keyword.clear();
        manager.set_filter(filter.clone());
        assert_eq!(manager.snapshot().len(), 5);
        filter.keyword = " PrIvAtE ".into();
        manager.set_filter(filter);
        assert_eq!(manager.snapshot().len(), 5);
        manager.set_filter(ToastFilter::default());
        assert_eq!(manager.snapshot().len(), 5);
    }
}
