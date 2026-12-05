//! Golden tests: run the port on each golden case and compare with the output of the original.

use std::fs;
use std::path::Path;
use std::process::Command;

fn norm(s: &str) -> String {
    s.replace("\r\n", "\n")
}

fn read(path: &Path) -> String {
    let text = fs::read_to_string(path).unwrap_or_else(|e| panic!("cannot read {}: {}", path.display(), e));
    norm(&text)
}

/// Run each line of golden/<case>/commands.txt: `<name> <exit code> <arguments...>`.
fn run_case(case: &str) {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("golden").join(case);
    let commands = read(&dir.join("commands.txt"));
    let mut count = 0;
    for line in commands.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() < 3 {
            continue;
        }
        let name = parts[0];
        let code: i32 = parts[1].parse().expect("exit code");
        let args = &parts[2..];
        let out = Command::new(env!("CARGO_BIN_EXE_policyctl"))
            .args(args)
            .current_dir(&dir)
            .output()
            .expect("run policyctl");
        let want = read(&dir.join("expected").join(format!("{}.out", name)));
        let got = norm(&String::from_utf8_lossy(&out.stdout));
        assert_eq!(got, want, "golden case {} command {}", case, name);
        assert_eq!(out.status.code(), Some(code), "exit code, golden case {} command {}", case, name);
        if let Some(pos) = args.iter().position(|a| *a == "--out") {
            let written = dir.join(args[pos + 1]);
            let got_csv = read(&written);
            let want_csv = read(&dir.join("expected").join(format!("{}.csv", name)));
            if let Some(parent) = written.parent() {
                let _ = fs::remove_dir_all(parent);
            }
            assert_eq!(got_csv, want_csv, "written register, golden case {} command {}", case, name);
        }
        count += 1;
    }
    assert!(count > 0, "golden case {} has no commands", case);
}

#[test]
fn golden_clean() {
    run_case("clean");
}

#[test]
fn golden_sample_with_planted_defects() {
    run_case("sample");
}

#[test]
fn golden_edge_cases() {
    run_case("edge");
}
