//! Embedded CHANGELOG.md: parse into version sections and clean text
//! for display. Platform-independent (lib), tested on Linux.

pub const EMBEDDED: &str = include_str!("../CHANGELOG.md");

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    pub version: String, // "Unreleased" or "0.1.29"
    pub date: String,
    pub lines: Vec<String>, // cleaned display lines (no **/backticks)
}

fn clean_inline(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '*' && i + 1 < chars.len() && chars[i + 1] == '*' {
            i += 2;
            continue;
        }
        if c == '`' {
            i += 1;
            continue;
        }
        if c == '[' {
            // link [text](url) -> text
            if let Some(end) = chars[i..].iter().position(|&x| x == ']') {
                let after = i + end + 1;
                if after < chars.len() && chars[after] == '(' {
                    if let Some(close) = chars[after..].iter().position(|&x| x == ')') {
                        out.extend(&chars[i + 1..i + end]);
                        i = after + close + 1;
                        continue;
                    }
                }
            }
        }
        out.push(c);
        i += 1;
    }
    out
}

fn clean_line(line: &str) -> String {
    let t = line.trim_end();
    let (prefix, body) = if let Some(b) = t.strip_prefix("### ") {
        ("", b)
    } else if let Some(b) = t.strip_prefix("## ") {
        ("", b)
    } else if let Some(b) = t.strip_prefix("# ") {
        ("", b)
    } else if let Some(b) = t.strip_prefix("- ") {
        ("• ", b)
    } else {
        ("", t)
    };
    let cleaned = clean_inline(body).trim().to_string();
    if cleaned.is_empty() { String::new() } else { format!("{prefix}{cleaned}") }
}

pub fn parse(input: &str) -> Vec<Section> {
    let mut sections: Vec<Section> = Vec::new();
    for line in input.lines() {
        if let Some(rest) = line.strip_prefix("## [") {
            if let Some(end) = rest.find(']') {
                let version = rest[..end].to_string();
                let tail = rest[end + 1..].trim_start_matches(|c| c == ' ' || c == '—' || c == '-').trim().to_string();
                sections.push(Section { version, date: tail, lines: Vec::new() });
                continue;
            }
        }
        if let Some(cur) = sections.last_mut() {
            cur.lines.push(clean_line(line));
        }
    }
    // Trim leading/trailing blank lines per section.
    for s in &mut sections {
        while s.lines.first().is_some_and(|l| l.is_empty()) { s.lines.remove(0); }
        while s.lines.last().is_some_and(|l| l.is_empty()) { s.lines.pop(); }
    }
    sections
}

pub fn embedded_sections() -> Vec<Section> { parse(EMBEDDED) }

pub fn has_version(sections: &[Section], version: &str) -> bool {
    sections.iter().any(|s| s.version == version)
}
pub fn has_unreleased(sections: &[Section]) -> bool {
    sections.iter().any(|s| s.version == "Unreleased" && s.lines.iter().any(|l| !l.is_empty()))
}
/// True when the panel should auto-show once: seen != current.
pub fn should_auto_show(seen: &str, current: &str) -> bool { seen != current }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parse_finds_current_and_unreleased_clean() {
        let s = embedded_sections();
        assert!(has_version(&s, env!("CARGO_PKG_VERSION")), "current version missing: {:?}", s.iter().map(|x|&x.version).collect::<Vec<_>>());
        assert!(s.iter().any(|x| x.version=="Unreleased"));
        let all = s.iter().flat_map(|x| x.lines.iter()).cloned().collect::<Vec<_>>().join("\n");
        assert!(!all.contains("**"), "markdown bold remains");
        assert!(!all.contains('`'), "backtick remains");
    }
    #[test]
    fn parse_cleans_links_and_bullets() {
        let s = parse("# T\n\n## [Unreleased]\n\n- **x** `y` [Keep](https://example.test)\n\n## [1.2.3] — 2026-01-01\n\n### Fixed\n\n- done\n");
        assert_eq!(s.len(), 2);
        assert_eq!(s[0].version, "Unreleased");
        assert_eq!(s[1].version, "1.2.3");
        assert_eq!(s[1].date, "2026-01-01");
        assert!(s[0].lines.iter().any(|l| l == "• x y Keep"), "{:?}", s[0].lines);
    }
    #[test]
    fn auto_show_logic() {
        assert!(should_auto_show("", "0.1.29"));
        assert!(should_auto_show("0.1.28", "0.1.29"));
        assert!(!should_auto_show("0.1.29", "0.1.29"));
    }
}
