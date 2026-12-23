//! Read-only node identity for the connection card. Consumes existing manifest data only.

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NodeMetadata {
    session_url: Option<String>,
    epoch: Option<u64>,
    version: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeState { Connected, NotConnected, Reconnecting }

impl NodeMetadata {
    pub fn configure(&mut self, configured_url: &str) {
        if self.session_url.as_deref().is_some_and(|old| old != configured_url) {
            self.session_url = None; self.epoch = None; self.version = None;
        }
    }
    pub fn begin_session(&mut self, url: &str, epoch: u64) {
        self.session_url = Some(url.to_string()); self.epoch = Some(epoch); self.version = None;
    }
    pub fn end_session(&mut self) { self.session_url = None; self.epoch = None; self.version = None; }
    pub fn clear_version(&mut self) { self.version = None; }
    pub fn accept_version(&mut self, epoch: u64, version: Option<String>) {
        if self.epoch == Some(epoch) { self.version = usable_version(version.as_deref()).map(str::to_owned); }
    }
    pub fn line(&self, configured_url: &str, state: NodeState) -> String {
        let Some(host) = display_host(configured_url) else { return "Chưa cấu hình node".into(); };
        let state = if self.session_url.as_deref() != Some(configured_url) { NodeState::NotConnected } else { state };
        let suffix = match state {
            NodeState::Connected => self.version.as_deref().map(|v| format!(" · zrust v{v}")).unwrap_or_else(|| " · host cũ, chưa báo version".into()),
            NodeState::NotConnected => " · chưa kết nối".into(),
            NodeState::Reconnecting => " · đang nối lại".into(),
        };
        format!("● Node {host}{suffix}")
    }
    /// Measure the visible tail with CPUI's active font, preserving all non-host text.
    pub fn measured_line(&self, configured_url: &str, state: NodeState, width: f32, measure: impl Fn(&str) -> f32) -> String {
        let full = self.line(configured_url, state);
        let tail = full.strip_prefix("● ").unwrap_or(&full);
        if measure(tail) <= width { return full; }
        let Some((host, suffix)) = tail.strip_prefix("Node ").and_then(|s| s.split_once(" · ")) else { return full; };
        let mut best = format!("● Node … · {suffix}");
        for (end, _) in host.char_indices().skip(1) {
            let candidate = format!("Node {}… · {suffix}", &host[..end]);
            if measure(&candidate) <= width { best = format!("● {candidate}"); }
        }
        best
    }
    pub fn tooltip_text(&self, configured_url: &str, state: NodeState) -> String { self.line(configured_url, state) }
    pub fn compact_line(&self, configured_url: &str, state: NodeState, host_chars: usize) -> String {
        let full = self.line(configured_url, state);
        let Some(prefix) = full.strip_prefix("● Node ") else { return full; };
        let Some((host, suffix)) = prefix.split_once(" · ") else { return full; };
        format!("● Node {} · {suffix}", ellipsize_host(host, host_chars))
    }
}

pub fn usable_version(value: Option<&str>) -> Option<&str> { value.map(str::trim).filter(|s| !s.is_empty()) }

/// Return host[:port] only, excluding all URL credentials and other components.
pub fn display_host(input: &str) -> Option<String> {
    let raw = input.trim(); if raw.is_empty() { return None; }
    let normalized = if raw.contains("://") { raw.to_string() } else { format!("http://{raw}") };
    let url = url::Url::parse(&normalized).ok()?;
    let host = url.host_str()?;
    let host = if host.contains(':') && !host.starts_with('[') { format!("[{host}]") } else { host.to_string() };
    Some(match url.port() { Some(port) => format!("{host}:{port}"), None => host })
}

pub fn ellipsize_host(host: &str, max_chars: usize) -> String {
    let chars: Vec<char> = host.chars().collect();
    if chars.len() <= max_chars { return host.to_string(); }
    if max_chars <= 1 { return "…".into(); }
    format!("{}…", chars[..max_chars - 1].iter().collect::<String>())
}

#[cfg(test)]
mod tests {
    use super::*;
    const URL: &str = "http://100.73.190.37:8790";
    #[test]
    fn parses_version_and_legacy_values() {
        assert_eq!(usable_version(Some(" 0.28.0 ")), Some("0.28.0"));
        for invalid in [None, Some(""), Some("  \n\t ")] { let mut m=NodeMetadata::default(); m.begin_session(URL,3); m.accept_version(3,invalid.map(str::to_owned)); assert!(m.line(URL,NodeState::Connected).contains("host cũ, chưa báo version")); }
    }
    #[test]
    fn address_change_and_old_epoch_cannot_restore_version() {
        let mut m=NodeMetadata::default(); m.begin_session(URL,8); m.accept_version(8,Some("0.28.0".into())); let next="http://node-new.invalid:8791"; m.configure(next); m.accept_version(8,Some("0.29.0".into()));
        assert_eq!(m.line(next,NodeState::Connected),"● Node node-new.invalid:8791 · chưa kết nối"); m.begin_session(next,9); m.accept_version(8,Some("0.30.0".into())); assert!(m.line(next,NodeState::Connected).contains("host cũ"));
    }
    #[test]
    fn reconnect_hides_version_and_blank_is_explicit() {
        let mut m=NodeMetadata::default(); m.begin_session(URL,1); m.accept_version(1,Some("0.28.0".into())); assert!(m.line(URL,NodeState::Reconnecting).ends_with("đang nối lại")); assert!(!m.line(URL,NodeState::Reconnecting).contains("0.28.0")); assert_eq!(m.line("  ",NodeState::Connected),"Chưa cấu hình node");
    }
    #[test]
    fn strips_credentials_and_keeps_ipv6_port() {
        assert_eq!(display_host("https://user:secret@example.com:8790/a?token=x#frag").as_deref(),Some("example.com:8790")); assert_eq!(display_host("http://[2001:db8::1]:8790/path").as_deref(),Some("[2001:db8::1]:8790"));
    }
    #[test]
    fn measured_host_uses_available_width_and_keeps_suffix() {
        let url="https://zalo-node-production-west-01.customer-support.enterprise.example.internal:8790"; let mut m=NodeMetadata::default(); m.begin_session(url,1); m.accept_version(1,Some("0.28.0".into())); let measure=|s:&str|s.chars().map(|c|if c=='i'{2.0}else{7.0}).sum::<f32>(); let narrow=m.measured_line(url,NodeState::Connected,350.0,measure); let wide=m.measured_line(url,NodeState::Connected,650.0,measure); assert!(wide.chars().count()>narrow.chars().count());
        for (line,width) in [(&narrow,350.0),(&wide,650.0)] { assert!(line.ends_with(" · zrust v0.28.0")); assert!(line.contains('…')); assert!(measure(line.strip_prefix("● ").unwrap())<=width); }
        assert_eq!(m.measured_line(url,NodeState::Connected,2000.0,measure),m.line(url,NodeState::Connected)); assert!(m.tooltip_text(url,NodeState::Connected).contains("example.internal:8790"));
    }
}
