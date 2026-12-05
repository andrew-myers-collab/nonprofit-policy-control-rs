//! Check the register against the policy topics that a grants file lists.

use std::collections::HashSet;
use std::path::Path;

use crate::csvio;
use crate::dates::Date;
use crate::findings::Finding;
use crate::parse::read_policy;
use crate::register::{cycle_months, Register, Row};
use crate::text::{is_digits, norm_topic, read_utf8, strip};

pub const GRANT_COLUMNS: [&str; 5] = [
    "grant_id",
    "funder",
    "required_topic",
    "max_review_months",
    "board_adoption_required",
];

/// One grants file row: one topic that a grant needs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Grant {
    pub line: usize,
    pub grant_id: String,
    pub funder: String,
    pub topic: String,
    pub max_months: i64,
    pub board: bool,
}

/// One coverage result per grants file row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoverageRow {
    pub grant_id: String,
    pub funder: String,
    pub topic: String,
    pub ok: bool,
    pub text: String,
}

/// Load and validate a grants file. An error here gives exit code 2.
pub fn load_grants(path: &str) -> Result<Vec<Grant>, String> {
    let text = read_utf8(Path::new(path)).map_err(|e| format!("Cannot read the grants file {}: {}", path, e))?;
    let table = csvio::table(&text);
    let missing = table.missing(&GRANT_COLUMNS);
    if !missing.is_empty() {
        return Err(format!(
            "The grants file {} lacks these columns: {}.",
            path,
            missing.join(", ")
        ));
    }
    let mut grants = Vec::new();
    for rec in &table.rows {
        let v = |c: &str| strip(&table.get(rec, c)).to_string();
        let place = format!("The grants file {}, line {}", path, rec.line);
        let grant_id = v("grant_id");
        let topic = v("required_topic");
        if grant_id.is_empty() || topic.is_empty() {
            return Err(format!("{}: grant_id and required_topic must not be empty.", place));
        }
        let months_text = v("max_review_months");
        let max_months = match months_text.parse::<i64>() {
            Ok(n) if is_digits(&months_text) && n >= 1 => n,
            _ => {
                return Err(format!(
                    "{}: max_review_months must be a whole number of 1 or more.",
                    place
                ))
            }
        };
        let board = v("board_adoption_required").to_lowercase();
        if board != "yes" && board != "no" {
            return Err(format!("{}: board_adoption_required must be yes or no.", place));
        }
        grants.push(Grant {
            line: rec.line,
            grant_id,
            funder: v("funder"),
            topic,
            max_months,
            board: board == "yes",
        });
    }
    Ok(grants)
}

/// Read board_resolution from the policy file at the register path. Empty if the file is missing.
pub fn file_resolution(reg: &Register, row: &Row) -> String {
    match read_policy(&reg.resolve(&row.path), &row.path) {
        Ok(p) => p.field("board_resolution").to_string(),
        Err(_) => String::new(),
    }
}

/// Return (findings, one coverage row per grants file row).
pub fn check(reg: &Register, grants: &[Grant], grants_path: &str, today: Date) -> (Vec<Finding>, Vec<CoverageRow>) {
    let mut out = Vec::new();
    let mut rows = Vec::new();
    for g in grants {
        let key = norm_topic(&g.topic);
        let cands: Vec<&Row> = reg
            .rows
            .iter()
            .filter(|r| r.status == "adopted" && norm_topic(&r.topic) == key)
            .collect();
        let mut row = CoverageRow {
            grant_id: g.grant_id.clone(),
            funder: g.funder.clone(),
            topic: g.topic.clone(),
            ok: false,
            text: String::new(),
        };
        if cands.is_empty() {
            out.push(Finding::new(
                grants_path,
                Some(g.line),
                "GR001",
                "ERROR",
                format!("Grant {} needs a {} policy. None is adopted.", g.grant_id, g.topic),
            ));
            row.text = "GAP  none adopted".to_string();
            rows.push(row);
            continue;
        }
        // The newest adoption wins. The first row wins a tie.
        let mut newest = cands[0];
        for &r in cands.iter().skip(1) {
            if Date::parse(&r.adopted_date) > Date::parse(&newest.adopted_date) {
                newest = r;
            }
        }
        let adopted = match Date::parse(&newest.adopted_date) {
            Some(d) => d,
            None => continue, // the register loader does not let this happen
        };
        let mut errs: Vec<&str> = Vec::new();
        if adopted.add_months(g.max_months) < today {
            out.push(Finding::new(
                grants_path,
                Some(g.line),
                "GR002",
                "ERROR",
                format!(
                    "Grant {} needs {} reviewed within {} months. {} was last adopted on {}.",
                    g.grant_id,
                    g.topic,
                    g.max_months,
                    newest.policy_id,
                    adopted.pretty()
                ),
            ));
            errs.push("GR002");
        }
        if g.board && file_resolution(reg, newest).is_empty() {
            out.push(Finding::new(
                grants_path,
                Some(g.line),
                "GR003",
                "ERROR",
                format!(
                    "Grant {} needs board adoption. {} has no board resolution.",
                    g.grant_id, newest.policy_id
                ),
            ));
            errs.push("GR003");
        }
        if cands.len() > 1 {
            let ids: Vec<&str> = cands.iter().map(|r| r.policy_id.as_str()).collect();
            out.push(Finding::new(
                grants_path,
                Some(g.line),
                "GR004",
                "WARN",
                format!(
                    "{} adopted policies cover {}: {}. Keep one.",
                    cands.len(),
                    g.topic,
                    ids.join(", ")
                ),
            ));
        }
        let base = format!("{} v{} adopted {}", newest.policy_id, newest.version, adopted.pretty());
        if errs.is_empty() {
            let cycle = cycle_months(&newest.review_cycle_months).unwrap_or(0);
            row.ok = true;
            row.text = format!("OK  {}, next review {}", base, adopted.add_months(cycle).pretty());
        } else {
            row.text = format!("GAP  {}: {}", base, errs.join(" "));
        }
        rows.push(row);
    }
    // GR005: register topics that no grant needs, one note per topic.
    let required: HashSet<String> = grants.iter().map(|g| norm_topic(&g.topic)).collect();
    let mut seen: HashSet<String> = HashSet::new();
    for r in &reg.rows {
        let k = norm_topic(&r.topic);
        if !required.contains(&k) && !seen.contains(&k) {
            out.push(Finding::new(
                &reg.path,
                Some(r.line),
                "GR005",
                "INFO",
                format!("No grant requires the topic '{}' ({}).", r.topic, r.policy_id),
            ));
            seen.insert(k);
        }
    }
    (out, rows)
}

pub fn table_lines(rows: &[CoverageRow]) -> Vec<String> {
    rows.iter()
        .map(|r| format!("{}  {}  {}", r.grant_id, r.topic, r.text))
        .collect()
}

pub fn summary_line(rows: &[CoverageRow]) -> String {
    let ok = rows.iter().filter(|r| r.ok).count();
    format!(
        "Coverage: {} required topics, {} covered, {} not covered",
        rows.len(),
        ok,
        rows.len() - ok
    )
}
