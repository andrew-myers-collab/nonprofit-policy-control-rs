//! Read a Markdown policy file: front matter, headings, and body lines.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::OnceLock;

use regex::Regex;

use crate::text::{collapse, lstrip, read_utf8, split_lines, strip};

#[derive(Clone, Debug)]
pub struct Section {
    /// The heading text in compare form (see `norm_title`).
    pub key: String,
    pub level: usize,
    pub line: usize,
    pub has_text: bool,
}

#[derive(Clone, Debug)]
pub struct Policy {
    pub path: String,
    /// Front matter fields, or None when the file has no front matter.
    pub fm: Option<HashMap<String, String>>,
    /// Field name to line number.
    pub fm_line: HashMap<String, usize>,
    /// (line number, text) for each line after the front matter.
    pub body: Vec<(usize, String)>,
    pub sections: Vec<Section>,
}

impl Policy {
    /// The value of a front matter field, or "" when it is missing.
    pub fn field(&self, key: &str) -> &str {
        match &self.fm {
            Some(map) => map.get(key).map(|v| v.as_str()).unwrap_or(""),
            None => "",
        }
    }

    /// The line of a front matter field, or 1 (the first line) when it is missing.
    pub fn line_of(&self, key: &str) -> usize {
        self.fm_line.get(key).copied().unwrap_or(1)
    }
}

fn head_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^(#{1,6})\s+(.+?)\s*#*\s*$").expect("heading pattern"))
}

fn number_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^\d+(\.\d+)*[.)]?\s+").expect("number pattern"))
}

/// Drop a leading number such as "2." or "3.1", use lower case, collapse spaces.
pub fn norm_title(title: &str) -> String {
    let rest = number_re().replace(strip(title), "");
    collapse(&rest.to_lowercase())
}

/// Remove one pair of matching quotes around a value.
fn unquote(val: &str) -> String {
    let chars: Vec<char> = val.chars().collect();
    let n = chars.len();
    if n >= 2 && chars[0] == chars[n - 1] && (chars[0] == '"' || chars[0] == '\'') {
        let inner: String = chars[1..n - 1].iter().collect();
        return strip(&inner).to_string();
    }
    val.to_string()
}

pub fn parse_text(path: &str, text: &str) -> Policy {
    let lines = split_lines(text);
    let mut fm: Option<HashMap<String, String>> = None;
    let mut fm_line: HashMap<String, usize> = HashMap::new();
    let mut body_from = 0;
    if !lines.is_empty() && strip(&lines[0]) == "---" {
        let end = (1..lines.len()).find(|&i| strip(&lines[i]) == "---");
        if let Some(end) = end {
            let mut map: HashMap<String, String> = HashMap::new();
            for (i, raw) in lines.iter().enumerate().take(end).skip(1) {
                if strip(raw).is_empty() || lstrip(raw).starts_with('#') {
                    continue;
                }
                let (key, val) = match raw.split_once(':') {
                    Some(kv) => kv,
                    None => continue,
                };
                let key = strip(key).to_lowercase();
                map.insert(key.clone(), unquote(strip(val)));
                fm_line.insert(key, i + 1);
            }
            fm = Some(map);
            body_from = end + 1;
        }
    }
    let body: Vec<(usize, String)> = lines
        .iter()
        .enumerate()
        .skip(body_from)
        .map(|(i, s)| (i + 1, s.clone()))
        .collect();
    let sections = find_sections(&body);
    Policy {
        path: path.to_string(),
        fm,
        fm_line,
        body,
        sections,
    }
}

/// Find the headings outside code fences and note whether each section has text.
fn find_sections(body: &[(usize, String)]) -> Vec<Section> {
    // (index in body, level, title, line number)
    let mut heads: Vec<(usize, usize, String, usize)> = Vec::new();
    let mut in_fence = false;
    for (idx, (no, text)) in body.iter().enumerate() {
        let s = strip(text);
        if s.starts_with("```") || s.starts_with("~~~") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }
        if let Some(caps) = head_re().captures(text) {
            let level = caps.get(1).map(|m| m.as_str().len()).unwrap_or(0);
            let title = caps.get(2).map(|m| strip(m.as_str()).to_string()).unwrap_or_default();
            heads.push((idx, level, title, *no));
        }
    }
    let head_idx: HashSet<usize> = heads.iter().map(|h| h.0).collect();
    let mut out = Vec::new();
    for (n, h) in heads.iter().enumerate() {
        let (idx, level) = (h.0, h.1);
        let end = heads[n + 1..]
            .iter()
            .find(|g| g.1 <= level)
            .map(|g| g.0)
            .unwrap_or(body.len());
        let has_text = (idx + 1..end).any(|j| !strip(&body[j].1).is_empty() && !head_idx.contains(&j));
        out.push(Section {
            key: norm_title(&h.2),
            level,
            line: h.3,
            has_text,
        });
    }
    out
}

/// Read and parse a policy file. `shown` is the path used in findings.
pub fn read_policy(real: &Path, shown: &str) -> Result<Policy, String> {
    let text = read_utf8(real).map_err(|e| format!("Cannot read {}: {}", shown, e))?;
    Ok(parse_text(shown, &text))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn front_matter_keys_values_and_lines() {
        let p = parse_text(
            "f.md",
            "---\n# note\nPolicy_ID: \"POL-001\"\ntitle: ' A '\nno colon\n---\n# T\n",
        );
        assert_eq!(p.field("policy_id"), "POL-001");
        assert_eq!(p.field("title"), "A");
        assert_eq!(p.line_of("policy_id"), 3);
        assert_eq!(p.line_of("missing"), 1);
        assert_eq!(p.body[0], (7, "# T".to_string()));
    }

    #[test]
    fn unclosed_front_matter_is_no_front_matter() {
        let p = parse_text("f.md", "---\npolicy_id: X\n# T\n");
        assert!(p.fm.is_none());
        assert_eq!(p.body.len(), 3);
    }

    #[test]
    fn headings_in_fences_are_ignored() {
        let p = parse_text("f.md", "## 1. Purpose\ntext\n```\n## Scope\n```\n## 2) Review ##\n");
        let keys: Vec<&str> = p.sections.iter().map(|s| s.key.as_str()).collect();
        assert_eq!(keys, vec!["purpose", "review"]);
        assert!(p.sections[0].has_text);
        assert!(!p.sections[1].has_text);
    }

    #[test]
    fn titles_drop_numbers() {
        assert_eq!(norm_title("3.1)  Roles  AND Duties"), "roles and duties");
        assert_eq!(norm_title("2026 Plan"), "plan");
        assert_eq!(norm_title("Scope"), "scope");
    }
}
