//! Command line: lint, register, review-due, coverage, sample-data, demo.

use std::fs;
use std::path::Path;

use crate::coverage::{self, CoverageRow};
use crate::dates::Date;
use crate::findings::{counts, sort_findings, Finding};
use crate::json::Json;
use crate::parse::read_policy;
use crate::register::{self, Register, ReviewItem};
use crate::rules;
use crate::sample;
use crate::text::{is_digits, rstrip};

const COMMANDS: [&str; 6] = ["lint", "register", "review-due", "coverage", "sample-data", "demo"];

const USAGE: &str = "usage: policyctl [-h] [--today TODAY] [--format {text,json,md}] [--verbose]\n                 {lint,register,review-due,coverage,sample-data,demo} ...";

const HELP: &str = "Keep a policy register and check policy files.

commands:
  lint PATH... --register FILE [--grants FILE] [--profile FILE] [--window DAYS]
                        check policy files
  register DIR --out FILE
                        make a register from policy files
  review-due --register FILE [--window DAYS]
                        list policies due for review
  coverage --register FILE --grants FILE
                        check the register against the grants
  sample-data --out DIR write synthetic sample data
  demo                  run the sample data and print a summary

options (before or after the command):
  -h, --help            show this help message and exit
  --today TODAY         treat this date (YYYY-MM-DD) as today
  --format {text,json,md}
  --verbose             also show INFO notes

exit codes: 0 no ERROR; 1 one or more ERROR (review-due: one or more OVERDUE);
2 usage error, unreadable file, or bad register, grants file, or profile.";

/// The parsed command line.
#[derive(Clone, Debug, Default)]
pub struct Args {
    pub today: Option<Date>,
    pub format: String,
    pub verbose: bool,
    pub command: String,
    pub positionals: Vec<String>,
    pub register: Option<String>,
    pub grants: Option<String>,
    pub profile: Option<String>,
    pub window: i64,
    pub out: Option<String>,
}

pub enum Parsed {
    Run(Args),
    Help,
}

/// The options that each command accepts in addition to the global options.
fn command_options(command: &str) -> &'static [&'static str] {
    match command {
        "lint" => &["--register", "--grants", "--profile", "--window"],
        "register" => &["--out"],
        "review-due" => &["--register", "--window"],
        "coverage" => &["--register", "--grants"],
        "sample-data" => &["--out"],
        _ => &[],
    }
}

fn looks_like_option(arg: &str) -> bool {
    arg.starts_with('-') && arg.len() > 1
}

/// Parse the arguments. Return an error message for a usage error (exit code 2).
pub fn parse_args(argv: &[String]) -> Result<Parsed, String> {
    let mut a = Args {
        format: "text".to_string(),
        window: 60,
        ..Default::default()
    };
    let mut i = 0;
    let mut only_positional = false;
    while i < argv.len() {
        let arg = argv[i].clone();
        i += 1;
        if !only_positional && arg == "--" {
            only_positional = true;
            continue;
        }
        if !only_positional && (arg == "-h" || arg == "--help") {
            return Ok(Parsed::Help);
        }
        if !only_positional && looks_like_option(&arg) {
            let (name, inline) = match arg.split_once('=') {
                Some((n, v)) => (n.to_string(), Some(v.to_string())),
                None => (arg.clone(), None),
            };
            let global = name == "--today" || name == "--format" || name == "--verbose";
            if !global && !command_options(&a.command).contains(&name.as_str()) {
                return Err(format!("unrecognized arguments: {}", arg));
            }
            if name == "--verbose" {
                if let Some(v) = inline {
                    return Err(format!("argument --verbose: ignored explicit argument '{}'", v));
                }
                a.verbose = true;
                continue;
            }
            let value = match inline {
                Some(v) => v,
                None => {
                    if i < argv.len() && !looks_like_option(&argv[i]) {
                        i += 1;
                        argv[i - 1].clone()
                    } else {
                        return Err(format!("argument {}: expected one argument", name));
                    }
                }
            };
            set_option(&mut a, &name, value)?;
            continue;
        }
        if a.command.is_empty() {
            if !COMMANDS.contains(&arg.as_str()) {
                return Err(format!(
                    "argument command: invalid choice: '{}' (choose from {})",
                    arg,
                    COMMANDS.join(", ")
                ));
            }
            a.command = arg;
        } else {
            a.positionals.push(arg);
        }
    }
    check_args(&a)?;
    Ok(Parsed::Run(a))
}

fn set_option(a: &mut Args, name: &str, value: String) -> Result<(), String> {
    match name {
        "--today" => match Date::parse(&value) {
            Some(d) => a.today = Some(d),
            None => {
                return Err(format!(
                    "argument --today: '{}' is not a date in YYYY-MM-DD form",
                    value
                ))
            }
        },
        "--format" => {
            if value != "text" && value != "json" && value != "md" {
                return Err(format!(
                    "argument --format: invalid choice: '{}' (choose from text, json, md)",
                    value
                ));
            }
            a.format = value;
        }
        "--window" => match value.parse::<i64>() {
            Ok(n) if is_digits(&value) => a.window = n,
            _ => return Err("argument --window: the window must be a whole number of days".to_string()),
        },
        "--register" => a.register = Some(value),
        "--grants" => a.grants = Some(value),
        "--profile" => a.profile = Some(value),
        "--out" => a.out = Some(value),
        _ => return Err(format!("unrecognized arguments: {}", name)),
    }
    Ok(())
}

/// Check the positional arguments and the required options of the command.
fn check_args(a: &Args) -> Result<(), String> {
    let mut missing: Vec<&str> = Vec::new();
    match a.command.as_str() {
        "" => return Err("the following arguments are required: command".to_string()),
        "lint" => {
            if a.positionals.is_empty() {
                missing.push("PATH");
            }
        }
        "register" => {
            if a.positionals.len() > 1 {
                return Err(format!("unrecognized arguments: {}", a.positionals[1..].join(" ")));
            }
            if a.positionals.is_empty() {
                missing.push("DIR");
            }
        }
        _ => {
            if !a.positionals.is_empty() {
                return Err(format!("unrecognized arguments: {}", a.positionals.join(" ")));
            }
        }
    }
    let needs_register = matches!(a.command.as_str(), "lint" | "review-due" | "coverage");
    if needs_register && a.register.is_none() {
        missing.push("--register");
    }
    if a.command == "coverage" && a.grants.is_none() {
        missing.push("--grants");
    }
    if (a.command == "register" || a.command == "sample-data") && a.out.is_none() {
        missing.push("--out");
    }
    if missing.is_empty() {
        Ok(())
    } else {
        Err(format!("the following arguments are required: {}", missing.join(", ")))
    }
}

// ---- output helpers ----

fn visible(findings: &[Finding], verbose: bool, fmt: &str) -> Vec<Finding> {
    findings
        .iter()
        .filter(|f| f.severity != "INFO" || verbose || fmt == "md")
        .cloned()
        .collect()
}

fn finding_json(f: &Finding) -> Json {
    let loc = match f.line {
        Some(n) => Json::Int(n as i64),
        None => Json::Null,
    };
    Json::obj(vec![
        ("path", Json::str(&f.path)),
        ("loc", loc),
        ("id", Json::str(f.id)),
        ("severity", Json::str(f.severity)),
        ("message", Json::str(&f.message)),
    ])
}

fn counts_json(findings: &[Finding]) -> Json {
    let c = counts(findings);
    Json::obj(vec![
        ("ERROR", Json::Int(c.error as i64)),
        ("WARN", Json::Int(c.warn as i64)),
    ])
}

fn summary(findings: &[Finding]) -> String {
    let c = counts(findings);
    format!("{} ERROR, {} WARN", c.error, c.warn)
}

fn md_cell(s: &str) -> String {
    s.replace('|', "\\|")
}

fn md_findings(findings: &[Finding]) -> Vec<String> {
    if findings.is_empty() {
        return vec!["No findings.".to_string(), String::new()];
    }
    let mut rows = vec![
        "| ID | Severity | Where | Message |".to_string(),
        "| --- | --- | --- | --- |".to_string(),
    ];
    for f in findings {
        let loc = match f.line {
            Some(n) => n.to_string(),
            None => "-".to_string(),
        };
        rows.push(format!(
            "| {} | {} | {}:{} | {} |",
            f.id,
            f.severity,
            md_cell(&f.path),
            loc,
            md_cell(&f.message)
        ));
    }
    rows.push(String::new());
    rows
}

fn review_lines(items: &[ReviewItem], window: i64) -> Vec<String> {
    let mut lines = vec![format!("Review due (window {} days)", window)];
    for i in items {
        let unit = if i.days_left.abs() == 1 { "day" } else { "days" };
        lines.push(format!(
            "  {:<8}  {}  v{}  due {}  {} {}  {}",
            i.status, i.policy_id, i.version, i.due, i.days_left, unit, i.owner
        ));
    }
    if items.is_empty() {
        lines.push("  Nothing is due.".to_string());
    }
    lines
}

fn exit_code(findings: &[Finding]) -> i32 {
    if counts(findings).error > 0 {
        1
    } else {
        0
    }
}

// ---- commands ----

/// The result of a lint run.
pub struct LintRun {
    pub files: usize,
    pub findings: Vec<Finding>,
    pub coverage: Vec<CoverageRow>,
    pub register: Register,
}

/// Load the inputs, check the register and each file, and check grant coverage when a grants file is given.
pub fn run_lint(
    paths: &[String],
    register_path: &str,
    grants_path: Option<&str>,
    profile_path: Option<&str>,
    today: Date,
    window: i64,
) -> Result<LintRun, String> {
    let profile = rules::load_profile(profile_path)?;
    let reg = register::load(register_path)?;
    let grants = match grants_path {
        Some(g) => Some(coverage::load_grants(g)?),
        None => None,
    };
    let files = register::collect(paths)?;
    let mut findings = register::check(&reg);
    for (real, shown) in &files {
        let pol = read_policy(real, shown)?;
        findings.extend(rules::check_file(&pol, &profile, today, window, Some(&reg)));
    }
    let mut cov = Vec::new();
    if let (Some(g), Some(gp)) = (&grants, grants_path) {
        let (extra, rows) = coverage::check(&reg, g, gp, today);
        findings.extend(extra);
        cov = rows;
    }
    sort_findings(&mut findings);
    Ok(LintRun {
        files: files.len(),
        findings,
        coverage: cov,
        register: reg,
    })
}

fn cmd_lint(a: &Args, today: Date) -> Result<(String, i32), String> {
    let register_path = a.register.as_deref().unwrap_or("");
    let run = run_lint(
        &a.positionals,
        register_path,
        a.grants.as_deref(),
        a.profile.as_deref(),
        today,
        a.window,
    )?;
    let shown = visible(&run.findings, a.verbose, &a.format);
    let head = format!("Linted {} files: {}", run.files, summary(&run.findings));
    let out = match a.format.as_str() {
        "json" => Json::obj(vec![
            ("files", Json::Int(run.files as i64)),
            ("findings", Json::Arr(shown.iter().map(finding_json).collect())),
            ("summary", counts_json(&run.findings)),
        ])
        .pretty(),
        "md" => {
            let mut lines = vec!["# Policy lint report".to_string(), String::new(), head, String::new()];
            lines.extend(md_findings(&shown));
            rstrip(&lines.join("\n")).to_string()
        }
        _ => {
            let mut lines: Vec<String> = shown.iter().map(|f| f.text_line()).collect();
            lines.push(head);
            lines.join("\n")
        }
    };
    Ok((out, exit_code(&run.findings)))
}

fn cmd_register(a: &Args) -> Result<(String, i32), String> {
    let dir = a.positionals.first().map(|s| s.as_str()).unwrap_or("");
    let out_path = a.out.as_deref().unwrap_or("");
    let (rows, skipped) = register::build(dir, out_path)?;
    register::write(&rows, out_path)?;
    for s in &skipped {
        eprintln!("Skipped {}: it has no front matter.", s);
    }
    let out = if a.format == "json" {
        Json::obj(vec![
            ("rows", Json::Int(rows.len() as i64)),
            ("skipped", Json::Arr(skipped.iter().map(|s| Json::str(s)).collect())),
            ("out", Json::str(out_path)),
        ])
        .pretty()
    } else {
        format!(
            "Wrote {} policies to {}. Skipped {} files.",
            rows.len(),
            out_path,
            skipped.len()
        )
    };
    Ok((out, 0))
}

fn cmd_review_due(a: &Args, today: Date) -> Result<(String, i32), String> {
    let reg = register::load(a.register.as_deref().unwrap_or(""))?;
    let items = register::review_items(&reg, today, a.window);
    let overdue = items.iter().filter(|i| i.status == "OVERDUE").count();
    let out = match a.format.as_str() {
        "json" => {
            let list: Vec<Json> = items
                .iter()
                .map(|i| {
                    Json::obj(vec![
                        ("policy_id", Json::str(&i.policy_id)),
                        ("version", Json::str(&i.version)),
                        ("due", Json::str(&i.due)),
                        ("days_left", Json::Int(i.days_left)),
                        ("owner", Json::str(&i.owner)),
                        ("status", Json::str(i.status)),
                    ])
                })
                .collect();
            Json::obj(vec![
                ("window", Json::Int(a.window)),
                ("items", Json::Arr(list)),
                (
                    "summary",
                    Json::obj(vec![
                        ("OVERDUE", Json::Int(overdue as i64)),
                        ("DUE SOON", Json::Int((items.len() - overdue) as i64)),
                    ]),
                ),
            ])
            .pretty()
        }
        "md" => {
            let mut lines = vec![format!("# Review due (window {} days)", a.window), String::new()];
            if items.is_empty() {
                lines.push("Nothing is due.".to_string());
            } else {
                lines.push("| Status | Policy | Version | Due | Days | Owner |".to_string());
                lines.push("| --- | --- | --- | --- | --- | --- |".to_string());
                for i in &items {
                    lines.push(format!(
                        "| {} | {} | {} | {} | {} | {} |",
                        i.status,
                        i.policy_id,
                        i.version,
                        i.due,
                        i.days_left,
                        md_cell(&i.owner)
                    ));
                }
            }
            lines.join("\n")
        }
        _ => review_lines(&items, a.window).join("\n"),
    };
    Ok((out, if overdue > 0 { 1 } else { 0 }))
}

fn cmd_coverage(a: &Args, today: Date) -> Result<(String, i32), String> {
    let reg = register::load(a.register.as_deref().unwrap_or(""))?;
    let grants_path = a.grants.as_deref().unwrap_or("");
    let grants = coverage::load_grants(grants_path)?;
    let (mut findings, rows) = coverage::check(&reg, &grants, grants_path, today);
    sort_findings(&mut findings);
    let shown = visible(&findings, a.verbose, &a.format);
    let out = match a.format.as_str() {
        "json" => {
            let list: Vec<Json> = rows
                .iter()
                .map(|r| {
                    Json::obj(vec![
                        ("grant_id", Json::str(&r.grant_id)),
                        ("funder", Json::str(&r.funder)),
                        ("topic", Json::str(&r.topic)),
                        ("ok", Json::Bool(r.ok)),
                        ("text", Json::str(&r.text)),
                    ])
                })
                .collect();
            Json::obj(vec![
                ("grants", Json::Arr(list)),
                ("findings", Json::Arr(shown.iter().map(finding_json).collect())),
                ("summary", counts_json(&findings)),
            ])
            .pretty()
        }
        "md" => {
            let mut lines = vec![
                "# Grant coverage".to_string(),
                String::new(),
                coverage::summary_line(&rows),
                String::new(),
                "| Grant | Topic | Result |".to_string(),
                "| --- | --- | --- |".to_string(),
            ];
            for r in &rows {
                lines.push(format!(
                    "| {} | {} | {} |",
                    r.grant_id,
                    md_cell(&r.topic),
                    md_cell(&r.text)
                ));
            }
            lines.push(String::new());
            lines.extend(md_findings(&shown));
            rstrip(&lines.join("\n")).to_string()
        }
        _ => {
            let mut lines = coverage::table_lines(&rows);
            lines.push(coverage::summary_line(&rows));
            lines.extend(shown.iter().map(|f| f.text_line()));
            lines.join("\n")
        }
    };
    Ok((out, exit_code(&findings)))
}

fn cmd_sample(a: &Args) -> Result<(String, i32), String> {
    let out = a.out.as_deref().unwrap_or("");
    sample::write_sample(Path::new(out))?;
    Ok((
        format!(
            "Wrote 8 policies, register.csv, grants.csv, and profile.json to {}.\nUse --today {} to get the planted findings.",
            out,
            sample::SAMPLE_TODAY
        ),
        0,
    ))
}

/// Run lint, coverage, and review-due on the built-in sample at the fixed sample date.
fn cmd_demo() -> Result<(String, i32), String> {
    let today = Date::parse(sample::SAMPLE_TODAY).ok_or("bad sample date")?;
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(0);
    let tmp = std::env::temp_dir().join(format!("policyctl-demo-{}-{}", std::process::id(), nanos));
    let result = demo_in(&tmp, today);
    let _ = fs::remove_dir_all(&tmp);
    result
}

fn demo_in(tmp: &Path, today: Date) -> Result<(String, i32), String> {
    sample::write_sample(tmp)?;
    let join = |name: &str| tmp.join(name).to_string_lossy().to_string();
    let policies = vec![join("policies")];
    let register_path = join("register.csv");
    let grants_path = join("grants.csv");
    let profile_path = join("profile.json");
    let run = run_lint(
        &policies,
        &register_path,
        Some(grants_path.as_str()),
        Some(profile_path.as_str()),
        today,
        60,
    )?;
    let items = register::review_items(&run.register, today, 60);
    let mut lines = vec![format!("Linted {} files: {}", run.files, summary(&run.findings))];
    for f in &run.findings {
        if f.id.starts_with("GR") && f.severity != "INFO" {
            lines.push(format!("{} {} {}", f.id, f.severity, f.message));
        }
    }
    lines.extend(coverage::table_lines(&run.coverage));
    lines.push(coverage::summary_line(&run.coverage));
    lines.extend(review_lines(&items, 60));
    Ok((lines.join("\n"), 0))
}

/// Run one command line and return the exit code.
pub fn main(argv: &[String]) -> i32 {
    let a = match parse_args(argv) {
        Ok(Parsed::Help) => {
            println!("{}\n\n{}", USAGE, HELP);
            return 0;
        }
        Ok(Parsed::Run(a)) => a,
        Err(msg) => {
            eprintln!("{}", USAGE);
            eprintln!("policyctl: error: {}", msg);
            return 2;
        }
    };
    let today = a.today.unwrap_or_else(Date::today);
    let result = match a.command.as_str() {
        "lint" => cmd_lint(&a, today),
        "register" => cmd_register(&a),
        "review-due" => cmd_review_due(&a, today),
        "coverage" => cmd_coverage(&a, today),
        "sample-data" => cmd_sample(&a),
        _ => cmd_demo(),
    };
    match result {
        Ok((out, code)) => {
            println!("{}", out);
            code
        }
        Err(e) => {
            eprintln!("Error: {}", e);
            2
        }
    }
}
