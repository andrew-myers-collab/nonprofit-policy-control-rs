//! Command line tests: exit codes for input errors, the demo, and sample-data.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_policyctl"))
        .args(args)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("run policyctl")
}

fn code(args: &[&str]) -> i32 {
    run(args).status.code().unwrap_or(-1)
}

/// A new empty folder for one test.
fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("policyctl-test-{}-{}", name, std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("make temp folder");
    dir
}

fn text(p: &PathBuf) -> String {
    p.to_string_lossy().to_string()
}

#[test]
fn demo_exits_0_with_the_summary() {
    let out = run(&["demo"]);
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n");
    let first = stdout.lines().next().unwrap_or("");
    assert_eq!(first, "Linted 8 files: 15 ERROR, 8 WARN");
    assert!(stdout.contains("Coverage: 7 required topics, 5 covered, 2 not covered"));
}

#[test]
fn missing_register_file_gives_2() {
    assert_eq!(code(&["lint", "samples/policies", "--register", "no-such-register.csv"]), 2);
}

#[test]
fn missing_lint_path_gives_2() {
    assert_eq!(code(&["lint", "no-such-folder", "--register", "samples/register.csv"]), 2);
}

#[test]
fn empty_register_file_gives_2() {
    let dir = temp_dir("empty");
    let reg = dir.join("register.csv");
    fs::write(&reg, "").unwrap();
    let reg = text(&reg);
    assert_eq!(code(&["review-due", "--register", reg.as_str()]), 2);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn bad_register_and_grants_values_give_2() {
    let dir = temp_dir("badvalues");
    let reg = dir.join("register.csv");
    fs::write(
        &reg,
        "policy_id,title,topic,version,adopted_date,review_cycle_months,owner,status,path\nPOL-001,T,t,1,2026-01-01,99,O,adopted,a.md\n",
    )
    .unwrap();
    let reg = text(&reg);
    assert_eq!(code(&["review-due", "--register", reg.as_str()]), 2);
    let grants = dir.join("grants.csv");
    fs::write(
        &grants,
        "grant_id,funder,required_topic,max_review_months,board_adoption_required\nG-1,F,t,x,yes\n",
    )
    .unwrap();
    let grants_text = text(&grants);
    assert_eq!(
        code(&["coverage", "--register", "samples/register.csv", "--grants", grants_text.as_str()]),
        2
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn bad_profile_gives_2() {
    let dir = temp_dir("profile");
    let profile = dir.join("profile.json");
    fs::write(&profile, "[1, 2]").unwrap();
    let profile_text = text(&profile);
    let args = [
        "lint",
        "samples/policies",
        "--register",
        "samples/register.csv",
        "--profile",
        profile_text.as_str(),
    ];
    assert_eq!(code(&args), 2);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn usage_errors_give_2() {
    assert_eq!(code(&["--today", "not-a-date", "demo"]), 2);
    assert_eq!(code(&["--format", "xml", "demo"]), 2);
    assert_eq!(code(&["demo", "--bogus"]), 2);
    assert_eq!(code(&["review-due", "--register", "samples/register.csv", "--window", "-3"]), 2);
    assert_eq!(code(&["review-due", "--register", "samples/register.csv", "--window", "x"]), 2);
    assert_eq!(code(&["lint", "samples/policies"]), 2);
    assert_eq!(code(&["--register", "samples/register.csv", "review-due"]), 2);
    assert_eq!(code(&["nothing"]), 2);
    assert_eq!(code(&[]), 2);
}

#[test]
fn help_gives_0() {
    assert_eq!(code(&["--help"]), 0);
}

#[test]
fn exit_codes_follow_findings() {
    let t = ["--today", "2026-06-01"];
    let lint = [t[0], t[1], "lint", "samples/policies", "--register", "samples/register.csv"];
    assert_eq!(code(&lint), 1);
    assert_eq!(code(&[t[0], t[1], "review-due", "--register", "samples/register.csv"]), 1);
    assert_eq!(code(&["--today", "2026-01-01", "review-due", "--register", "samples/register.csv", "--window", "0"]), 1);
    assert_eq!(code(&["--today", "2024-06-01", "review-due", "--register", "samples/register.csv", "--window", "0"]), 0);
}

#[test]
fn sample_data_writes_the_sample_and_changes_no_input() {
    let dir = temp_dir("sample");
    let dir_text = text(&dir);
    let out = run(&["sample-data", "--out", dir_text.as_str()]);
    assert_eq!(out.status.code(), Some(0));
    for name in ["register.csv", "grants.csv", "profile.json", "policies/whistleblower.md"] {
        let written = fs::read_to_string(dir.join(name)).unwrap();
        let sample = fs::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("samples").join(name)).unwrap();
        assert_eq!(written, sample.replace("\r\n", "\n"), "{}", name);
    }
    let before = fs::read(dir.join("register.csv")).unwrap();
    let policies = text(&dir.join("policies"));
    let register = text(&dir.join("register.csv"));
    let lint = run(&["--today", "2026-06-01", "lint", policies.as_str(), "--register", register.as_str()]);
    assert_eq!(lint.status.code(), Some(1));
    assert_eq!(fs::read(dir.join("register.csv")).unwrap(), before);
    let _ = fs::remove_dir_all(&dir);
}
