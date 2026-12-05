//! File checks: front matter, sections, review dates, board adoption, references, register match.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use regex::Regex; // cargo add regex@=1.11.1
use serde_json::Value; // cargo add serde_json@=1.0.133

use crate::dates::{days_left, Date};
use crate::findings::{days_text, Finding};
use crate::parse::{norm_title, Policy, Section};
use crate::register::{cycle_months, Register, STATUSES};
use crate::text::{read_utf8, strip};

pub const REQUIRED: [&str; 9] = [
    "policy_id",
    "title",
    "topic",
    "version",
    "adopted_date",
    "board_resolution",
    "review_cycle_months",
    "owner",
    "status",
];

pub const DEFAULT_SECTIONS: [&str; 6] = ["Purpose", "Scope", "Policy", "Responsibilities", "Procedure?", "Review"];
pub const DEFAULT_VERSION_PATTERN: &str = r"^\d+(\.\d+)?$";
pub const DEFAULT_REFERENCE_PATTERN: &str = r"\b(POL-\d{3})\b";

/// A section that the profile asks for.
#[derive(Clone, Debug)]
pub struct ProfileSection {
    pub name: String,
    pub optional: bool,
    pub key: String,
}

#[derive(Clone, Debug)]
pub struct Profile {
    pub sections: Vec<ProfileSection>,
    pub version_re: Regex,
    pub version_pattern: String,
    pub ref_re: Regex,
}

const SECTIONS_ERROR: &str = "The profile field required_sections must be a list of section names.";

/// Make a profile from the three profile values.
pub fn make_profile(sections: &Value, version: &Value, reference: &Value) -> Result<Profile, String> {
    let names = match sections {
        Value::Array(items) => items,
        _ => return Err(SECTIONS_ERROR.to_string()),
    };
    let mut out = Vec::new();
    for item in names {
        let raw = match item {
            Value::String(s) if !s.trim_matches(|c: char| c == '?' || c == ' ').is_empty() => s,
            _ => return Err(SECTIONS_ERROR.to_string()),
        };
        let n = strip(raw);
        let optional = n.ends_with('?');
        let name = strip(n.trim_end_matches('?')).to_string();
        let key = norm_title(&name);
        out.push(ProfileSection { name, optional, key });
    }
    let version_pattern = pattern_text(version)?;
    let reference_pattern = pattern_text(reference)?;
    let version_re = Regex::new(&version_pattern).map_err(|e| format!("The profile has a bad pattern: {}", e))?;
    let ref_re = Regex::new(&reference_pattern).map_err(|e| format!("The profile has a bad pattern: {}", e))?;
    Ok(Profile {
        sections: out,
        version_re,
        version_pattern,
        ref_re,
    })
}

fn pattern_text(v: &Value) -> Result<String, String> {
    match v {
        Value::String(s) => Ok(s.clone()),
        _ => Err("The profile has a bad pattern: a pattern must be a string".to_string()),
    }
}

/// Load the built-in profile, changed by the keys of an optional JSON file.
pub fn load_profile(path: Option<&str>) -> Result<Profile, String> {
    let mut sections = Value::Array(
        DEFAULT_SECTIONS
            .iter()
            .map(|s| Value::String(s.to_string()))
            .collect(),
    );
    let mut version = Value::String(DEFAULT_VERSION_PATTERN.to_string());
    let mut reference = Value::String(DEFAULT_REFERENCE_PATTERN.to_string());
    if let Some(p) = path {
        let text = read_utf8(Path::new(p)).map_err(|e| format!("Cannot read the profile {}: {}", p, e))?;
        let user: Value =
            serde_json::from_str(&text).map_err(|e| format!("Cannot read the profile {}: {}", p, e))?;
        let map = match user {
            Value::Object(m) => m,
            _ => return Err(format!("The profile {} must be a JSON object.", p)),
        };
        if let Some(v) = map.get("required_sections") {
            sections = v.clone();
        }
        if let Some(v) = map.get("version_pattern") {
            version = v.clone();
        }
        if let Some(v) = map.get("reference_pattern") {
            reference = v.clone();
        }
    }
    make_profile(&sections, &version, &reference)
}

/// Return the findings for one parsed policy file.
pub fn check_file(p: &Policy, profile: &Profile, today: Date, window: i64, reg: Option<&Register>) -> Vec<Finding> {
    let mut out = Vec::new();
    let path = p.path.as_str();
    if p.fm.is_none() {
        out.push(Finding::new(
            path,
            Some(1),
            "PC001",
            "ERROR",
            "This file has no front matter. Add a block between two --- lines at the top.".to_string(),
        ));
        return out;
    }
    let status = p.field("status");

    // Front matter fields
    for &k in REQUIRED.iter() {
        if p.field(k).is_empty() {
            if k == "board_resolution" && (status == "draft" || status == "adopted") {
                continue; // drafts may have none; adopted is reported as PC020
            }
            out.push(Finding::new(
                path,
                Some(p.line_of(k)),
                "PC002",
                "ERROR",
                format!("The field '{}' is empty or missing.", k),
            ));
        }
    }
    let ver = p.field("version");
    if !ver.is_empty() && !profile.version_re.is_match(ver) {
        out.push(Finding::new(
            path,
            Some(p.line_of("version")),
            "PC003",
            "ERROR",
            format!(
                "The version '{}' does not match the pattern {}.",
                ver, profile.version_pattern
            ),
        ));
    }
    let adopted_text = p.field("adopted_date");
    let adopted = Date::parse(adopted_text);
    if !adopted_text.is_empty() && adopted.is_none() {
        out.push(Finding::new(
            path,
            Some(p.line_of("adopted_date")),
            "PC004",
            "ERROR",
            format!("The adopted_date '{}' is not a date in YYYY-MM-DD form.", adopted_text),
        ));
    }
    let cycle_text = p.field("review_cycle_months");
    let cycle = cycle_months(cycle_text);
    if !cycle_text.is_empty() && cycle.is_none() {
        out.push(Finding::new(
            path,
            Some(p.line_of("review_cycle_months")),
            "PC004",
            "ERROR",
            format!(
                "The review_cycle_months '{}' must be a whole number from 1 to 60.",
                cycle_text
            ),
        ));
    }
    if !status.is_empty() && !STATUSES.contains(&status) {
        out.push(Finding::new(
            path,
            Some(p.line_of("status")),
            "PC004",
            "ERROR",
            format!("The status '{}' must be draft, adopted, or retired.", status),
        ));
    }
    if let Some(a) = adopted {
        if a > today {
            out.push(Finding::new(
                path,
                Some(p.line_of("adopted_date")),
                "PC005",
                "WARN",
                format!("The adopted_date {} is after today ({}).", adopted_text, today.iso()),
            ));
        }
    }

    check_sections(p, profile, &mut out);

    // Board adoption and review date
    if status == "adopted" {
        if p.field("board_resolution").is_empty() {
            out.push(Finding::new(
                path,
                Some(p.line_of("board_resolution")),
                "PC020",
                "ERROR",
                "This policy is adopted but has no board resolution. Name the minutes item.".to_string(),
            ));
        }
        if let (Some(a), Some(c)) = (adopted, cycle) {
            let due = a.add_months(c);
            let left = days_left(due, today);
            if left < 0 {
                out.push(Finding::new(
                    path,
                    Some(p.line_of("adopted_date")),
                    "PC030",
                    "ERROR",
                    format!("The review was due on {}, {} ago.", due.pretty(), days_text(-left)),
                ));
            } else if left <= window {
                out.push(Finding::new(
                    path,
                    Some(p.line_of("adopted_date")),
                    "PC031",
                    "WARN",
                    format!("The review is due on {}, in {}.", due.pretty(), days_text(left)),
                ));
            }
        }
    }

    if let Some(r) = reg {
        out.extend(register_checks(p, status, profile, r));
    }
    out
}

/// PC010, PC011, PC012: the sections that the profile asks for.
fn check_sections(p: &Policy, profile: &Profile, out: &mut Vec<Finding>) {
    let path = p.path.as_str();
    let mut by_key: HashMap<&str, &Section> = HashMap::new();
    for s in &p.sections {
        by_key.entry(s.key.as_str()).or_insert(s);
    }
    // (line, index in the profile, name) of each section found
    let mut found: Vec<(usize, usize, String)> = Vec::new();
    for (idx, want) in profile.sections.iter().enumerate() {
        match by_key.get(want.key.as_str()) {
            None => {
                if !want.optional {
                    out.push(Finding::new(
                        path,
                        None,
                        "PC010",
                        "ERROR",
                        format!("The required section '{}' is missing.", want.name),
                    ));
                }
            }
            Some(s) => {
                found.push((s.line, idx, want.name.clone()));
                if !s.has_text {
                    out.push(Finding::new(
                        path,
                        Some(s.line),
                        "PC012",
                        "WARN",
                        format!("The section '{}' has no text.", want.name),
                    ));
                }
            }
        }
    }
    found.sort();
    let names: Vec<&str> = profile.sections.iter().map(|s| s.name.as_str()).collect();
    let mut top: Option<usize> = None;
    for (line, idx, name) in &found {
        if let Some(t) = top {
            if *idx < t {
                out.push(Finding::new(
                    path,
                    Some(*line),
                    "PC011",
                    "WARN",
                    format!(
                        "The section '{}' is out of order. Expected order: {}.",
                        name,
                        names.join(", ")
                    ),
                ));
                break;
            }
        }
        top = Some(*idx);
    }
}

/// PC021, PC040, PC041, PC042, PC052, PC053: the file against the register.
fn register_checks(p: &Policy, status: &str, profile: &Profile, reg: &Register) -> Vec<Finding> {
    let mut out = Vec::new();
    let path = p.path.as_str();
    let own = p.field("policy_id");
    let row = match reg.by_path(path) {
        Some(r) => Some(r),
        None if !own.is_empty() => reg.by_id(own),
        None => None,
    };
    match row {
        None => out.push(Finding::new(
            path,
            None,
            "PC052",
            "WARN",
            "This file is not in the register.".to_string(),
        )),
        Some(r) => {
            let pairs: [(&str, &str); 3] = [
                ("version", r.version.as_str()),
                ("status", r.status.as_str()),
                ("adopted_date", r.adopted_date.as_str()),
            ];
            for &(field, theirs) in pairs.iter() {
                let mine = p.field(field);
                if mine.is_empty() || mine == theirs {
                    continue;
                }
                let line = Some(p.line_of(field));
                out.push(Finding::new(
                    path,
                    line,
                    "PC053",
                    "ERROR",
                    format!("The register says {} is '{}'. This file says '{}'.", field, theirs, mine),
                ));
                if field == "adopted_date" {
                    out.push(Finding::new(
                        path,
                        line,
                        "PC021",
                        "WARN",
                        "The adoption date differs from the register. Check the board minutes and fix one of them."
                            .to_string(),
                    ));
                }
            }
        }
    }
    let has_group = profile.ref_re.captures_len() > 1;
    let mut seen: HashSet<String> = HashSet::new();
    for (no, text) in &p.body {
        for caps in profile.ref_re.captures_iter(text) {
            let rid: String = if has_group {
                // The original shows "None" when the group took no part in the match.
                caps.get(1).map(|m| m.as_str().to_string()).unwrap_or_else(|| "None".to_string())
            } else {
                caps.get(0).map(|m| m.as_str().to_string()).unwrap_or_default()
            };
            if rid == own || seen.contains(&rid) {
                continue;
            }
            seen.insert(rid.clone());
            match reg.by_id(&rid) {
                None => out.push(Finding::new(
                    path,
                    Some(*no),
                    "PC040",
                    "ERROR",
                    format!("{} is not in the register.", rid),
                )),
                Some(r) if r.status == "retired" => out.push(Finding::new(
                    path,
                    Some(*no),
                    "PC041",
                    "ERROR",
                    format!("{} is retired. Remove the reference.", rid),
                )),
                Some(r) if r.status == "draft" && status == "adopted" => out.push(Finding::new(
                    path,
                    Some(*no),
                    "PC042",
                    "WARN",
                    format!("{} is still a draft. An adopted policy should not depend on it.", rid),
                )),
                Some(_) => {}
            }
        }
    }
    out
}
