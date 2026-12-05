//! Rule tests: each rule ID fires on a planted defect and stays quiet on clean input.

use policyctl::coverage::{self, Grant};
use policyctl::dates::Date;
use policyctl::findings::Finding;
use policyctl::parse::parse_text;
use policyctl::register::{self, Register, Row};
use policyctl::rules::{check_file, load_profile, make_profile};
use serde_json::Value;

const FM: [(&str, &str); 9] = [
    ("policy_id", "POL-001"),
    ("title", "Demo Policy"),
    ("topic", "demo topic"),
    ("version", "1.0"),
    ("adopted_date", "2026-01-12"),
    ("board_resolution", "2026-01 minutes item 3"),
    ("review_cycle_months", "12"),
    ("owner", "Board Secretary"),
    ("status", "adopted"),
];
const SECTIONS: [&str; 5] = ["Purpose", "Scope", "Policy", "Responsibilities", "Review"];

fn today() -> Date {
    Date::parse("2026-06-01").unwrap()
}

/// Policy file text with some front matter values and section bodies changed.
fn text(over: &[(&str, &str)], sections: &[&str], bodies: &[(&str, &str)]) -> String {
    let mut lines = vec!["---".to_string()];
    for &(k, v) in FM.iter() {
        let value = over.iter().find(|o| o.0 == k).map(|o| o.1).unwrap_or(v);
        lines.push(format!("{}: {}", k, value));
    }
    lines.push("---".to_string());
    lines.push("# Demo Policy".to_string());
    lines.push(String::new());
    for (i, s) in sections.iter().enumerate() {
        let body = bodies.iter().find(|b| b.0 == *s).map(|b| b.1).unwrap_or("Some words.");
        lines.push(format!("## {}. {}", i + 1, s));
        lines.push(String::new());
        lines.push(body.to_string());
        lines.push(String::new());
    }
    lines.join("\n")
}

fn fm(over: &[(&str, &str)]) -> String {
    text(over, &SECTIONS, &[])
}

fn check_w(src: &str, reg: Option<&Register>, window: i64) -> Vec<Finding> {
    let profile = load_profile(None).unwrap();
    check_file(&parse_text("f.md", src), &profile, today(), window, reg)
}

fn check(src: &str, reg: Option<&Register>) -> Vec<Finding> {
    check_w(src, reg, 60)
}

fn ids(findings: &[Finding]) -> Vec<&'static str> {
    findings.iter().map(|f| f.id).collect()
}

fn row(id: &str, status: &str, path: &str) -> Row {
    Row {
        policy_id: id.to_string(),
        title: "Demo Policy".to_string(),
        topic: "demo topic".to_string(),
        version: "1.0".to_string(),
        adopted_date: "2026-01-12".to_string(),
        review_cycle_months: "12".to_string(),
        owner: "Board Secretary".to_string(),
        status: status.to_string(),
        path: path.to_string(),
        line: 2,
    }
}

#[test]
fn clean_file_has_no_findings() {
    assert!(check(&fm(&[]), None).is_empty());
}

#[test]
fn pc001_no_front_matter() {
    let f = check("# Demo Policy\n\n## Purpose\n", None);
    assert_eq!(ids(&f), vec!["PC001"]);
    assert_eq!(f[0].line, Some(1));
}

#[test]
fn pc002_empty_field() {
    let f = check(&fm(&[("owner", "")]), None);
    assert_eq!(ids(&f), vec!["PC002"]);
    assert_eq!(f[0].line, Some(9));
    // A draft may have no board resolution; a retired policy may not.
    assert!(check(&fm(&[("board_resolution", ""), ("status", "draft")]), None).is_empty());
    assert_eq!(ids(&check(&fm(&[("board_resolution", ""), ("status", "retired")]), None)), vec!["PC002"]);
}

#[test]
fn pc003_version_pattern() {
    assert_eq!(ids(&check(&fm(&[("version", "1.0.1")]), None)), vec!["PC003"]);
    assert!(check(&fm(&[("version", "2")]), None).is_empty());
}

#[test]
fn pc004_bad_date_number_or_status() {
    assert_eq!(ids(&check(&fm(&[("adopted_date", "2026-13-01")]), None)), vec!["PC004"]);
    assert_eq!(ids(&check(&fm(&[("review_cycle_months", "0")]), None)), vec!["PC004"]);
    assert_eq!(ids(&check(&fm(&[("status", "active")]), None)), vec!["PC004"]);
}

#[test]
fn pc005_adopted_after_today() {
    let f = check(&fm(&[("adopted_date", "2026-07-01")]), None);
    assert_eq!(ids(&f), vec!["PC005"]);
    assert_eq!(f[0].message, "The adopted_date 2026-07-01 is after today (2026-06-01).");
}

#[test]
fn pc010_missing_section_but_optional_is_fine() {
    let f = check(&text(&[], &["Purpose", "Policy", "Responsibilities", "Review"], &[]), None);
    assert_eq!(ids(&f), vec!["PC010"]);
    assert_eq!(f[0].line, None);
    // "Procedure?" is optional in the default profile, and SECTIONS has no Procedure.
    assert!(check(&fm(&[]), None).is_empty());
}

#[test]
fn pc011_out_of_order() {
    let f = check(&text(&[], &["Purpose", "Policy", "Scope", "Responsibilities", "Review"], &[]), None);
    assert_eq!(ids(&f), vec!["PC011"]);
}

#[test]
fn pc012_empty_section() {
    let f = check(&text(&[], &SECTIONS, &[("Scope", "")]), None);
    assert_eq!(ids(&f), vec!["PC012"]);
}

#[test]
fn pc020_adopted_without_resolution() {
    assert_eq!(ids(&check(&fm(&[("board_resolution", "")]), None)), vec!["PC020"]);
}

#[test]
fn pc030_pc031_review_dates() {
    let f = check(&fm(&[("adopted_date", "2025-01-15")]), None);
    assert_eq!(ids(&f), vec!["PC030"]);
    assert_eq!(f[0].message, "The review was due on Jan 15, 2026, 137 days ago.");
    let f = check(&fm(&[("adopted_date", "2025-06-21")]), None);
    assert_eq!(ids(&f), vec!["PC031"]);
    assert_eq!(f[0].message, "The review is due on Jun 21, 2026, in 20 days.");
    assert!(check_w(&fm(&[("adopted_date", "2025-06-21")]), None, 10).is_empty());
    // A draft gets no review findings.
    assert!(check(&fm(&[("adopted_date", "2025-01-15"), ("status", "draft")]), None).is_empty());
}

#[test]
fn pc040_pc041_pc042_references() {
    let reg = Register::new(
        "reg.csv",
        vec![row("POL-001", "adopted", "f.md"), row("POL-002", "retired", "x.md"), row("POL-003", "draft", "y.md")],
    );
    let body = "See POL-001, POL-002, POL-003, POL-099, and POL-099 again.";
    let f = check(&text(&[], &SECTIONS, &[("Policy", body)]), Some(&reg));
    assert_eq!(ids(&f), vec!["PC041", "PC042", "PC040"]);
    assert_eq!(f[2].message, "POL-099 is not in the register.");
    // A draft may depend on a draft.
    let f = check(&text(&[("status", "draft")], &SECTIONS, &[("Policy", "See POL-003.")]), Some(&reg));
    assert!(!ids(&f).contains(&"PC042"));
}

#[test]
fn pc052_not_in_register() {
    let reg = Register::new("reg.csv", vec![row("POL-777", "adopted", "other.md")]);
    assert_eq!(ids(&check(&fm(&[]), Some(&reg))), vec!["PC052"]);
}

#[test]
fn pc053_pc021_register_differs() {
    let mut r = row("POL-001", "adopted", "f.md");
    r.version = "1.1".to_string();
    r.adopted_date = "2026-01-13".to_string();
    let reg = Register::new("reg.csv", vec![r]);
    let f = check(&fm(&[]), Some(&reg));
    assert_eq!(ids(&f), vec!["PC053", "PC053", "PC021"]);
    assert_eq!(f[0].message, "The register says version is '1.1'. This file says '1.0'.");
}

#[test]
fn pc050_pc051_register_checks() {
    let reg = Register::new(
        "reg.csv",
        vec![row("POL-001", "adopted", "Cargo.toml"), row("POL-001", "adopted", "no-such-file.md")],
    );
    let f = register::check(&reg);
    assert_eq!(ids(&f), vec!["PC050", "PC051"]);
    assert_eq!(
        f[0].message,
        "The policy_id POL-001 appears twice in the register (lines 2 and 2)."
    );
}

fn grant(topic: &str, months: i64, board: bool) -> Grant {
    Grant {
        line: 2,
        grant_id: "G-1".to_string(),
        funder: "Demo Fund".to_string(),
        topic: topic.to_string(),
        max_months: months,
        board,
    }
}

#[test]
fn gr001_to_gr005_coverage() {
    let mut old = row("POL-004", "adopted", "no-such-file.md");
    old.topic = "Financial  Controls".to_string();
    old.adopted_date = "2024-01-15".to_string();
    let mut extra = row("POL-009", "adopted", "no-such-file.md");
    extra.topic = "petty cash".to_string();
    let reg = Register::new(
        "reg.csv",
        vec![row("POL-001", "adopted", "a.md"), row("POL-002", "adopted", "b.md"), old, extra],
    );
    let grants = vec![
        grant("gift acceptance", 12, false),
        grant("financial controls", 12, true),
        grant("demo topic", 24, false),
    ];
    let (f, rows) = coverage::check(&reg, &grants, "grants.csv", today());
    assert_eq!(ids(&f), vec!["GR001", "GR002", "GR003", "GR004", "GR005"]);
    assert_eq!(rows[0].text, "GAP  none adopted");
    assert_eq!(rows[1].text, "GAP  POL-004 v1.0 adopted Jan 15, 2024: GR002 GR003");
    assert_eq!(rows[2].text, "OK  POL-001 v1.0 adopted Jan 12, 2026, next review Jan 12, 2027");
    assert_eq!(f[4].severity, "INFO");
    assert_eq!(coverage::summary_line(&rows), "Coverage: 3 required topics, 1 covered, 2 not covered");
}

#[test]
fn gr002_gr003_quiet_when_recent_and_no_board_needed() {
    let reg = Register::new("reg.csv", vec![row("POL-001", "adopted", "no-such-file.md")]);
    let (f, rows) = coverage::check(&reg, &[grant("demo topic", 12, false)], "grants.csv", today());
    assert!(f.is_empty());
    assert!(rows[0].ok);
}

#[test]
fn profile_errors() {
    let sections = Value::Array(vec![Value::String("Purpose".to_string())]);
    let good = Value::String("^x$".to_string());
    assert!(make_profile(&sections, &good, &good).is_ok());
    let bad = Value::String("(".to_string());
    let err = make_profile(&sections, &bad, &good).unwrap_err();
    assert!(err.starts_with("The profile has a bad pattern"));
    let not_list = Value::String("Purpose".to_string());
    assert!(make_profile(&not_list, &good, &good).is_err());
    let blank = Value::Array(vec![Value::String(" ? ".to_string())]);
    assert!(make_profile(&blank, &good, &good).is_err());
}

#[test]
fn profile_optional_section_and_custom_reference() {
    let sections = Value::Array(vec![
        Value::String("Purpose".to_string()),
        Value::String("Extra ?".to_string()),
    ]);
    let version = Value::String(r"^\d+$".to_string());
    let reference = Value::String(r"REF-\d+".to_string());
    let p = make_profile(&sections, &version, &reference).unwrap();
    assert!(p.sections[1].optional);
    assert_eq!(p.sections[1].name, "Extra");
    let mut r = row("POL-001", "adopted", "f.md");
    r.version = "1".to_string();
    let reg = Register::new("reg.csv", vec![r]);
    let src = "---\npolicy_id: POL-001\ntitle: T\ntopic: t\nversion: 1\nadopted_date: 2026-01-12\nboard_resolution: x\nreview_cycle_months: 12\nowner: O\nstatus: adopted\n---\n## Purpose\nSee REF-12.\n";
    let f = check_file(&parse_text("f.md", src), &p, today(), 60, Some(&reg));
    assert_eq!(ids(&f), vec!["PC040"]);
    assert_eq!(f[0].message, "REF-12 is not in the register.");
}
