//! The policy register: load, check, review dates, and build from policy files.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use crate::csvio;
use crate::dates::{days_left, Date};
use crate::findings::Finding;
use crate::parse::read_policy;
use crate::paths;
use crate::text::{is_digits, read_utf8, strip};

pub const COLUMNS: [&str; 9] = [
    "policy_id",
    "title",
    "topic",
    "version",
    "adopted_date",
    "review_cycle_months",
    "owner",
    "status",
    "path",
];
pub const STATUSES: [&str; 3] = ["draft", "adopted", "retired"];

/// One register row and its line in the register file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Row {
    pub policy_id: String,
    pub title: String,
    pub topic: String,
    pub version: String,
    pub adopted_date: String,
    pub review_cycle_months: String,
    pub owner: String,
    pub status: String,
    pub path: String,
    pub line: usize,
}

/// The review cycle as a whole number from 1 to 60, else None.
pub fn cycle_months(text: &str) -> Option<i64> {
    if !is_digits(text) {
        return None;
    }
    match text.parse::<i64>() {
        Ok(n) if (1..=60).contains(&n) => Some(n),
        _ => None,
    }
}

#[derive(Clone, Debug)]
pub struct Register {
    /// The register path as the user gave it. Findings use this text.
    pub path: String,
    pub rows: Vec<Row>,
    base: PathBuf,
}

impl Register {
    pub fn new(path: &str, rows: Vec<Row>) -> Register {
        let abs = paths::absolute(Path::new(path));
        let base = abs.parent().map(|p| p.to_path_buf()).unwrap_or(abs.clone());
        Register {
            path: path.to_string(),
            rows,
            base,
        }
    }

    /// The absolute path of a register path, relative to the register folder.
    pub fn resolve(&self, rel: &str) -> PathBuf {
        paths::absolute(&self.base.join(rel))
    }

    /// The first row with this policy ID.
    pub fn by_id(&self, policy_id: &str) -> Option<&Row> {
        self.rows.iter().find(|r| r.policy_id == policy_id)
    }

    /// The first row whose path names this file.
    pub fn by_path(&self, file: &str) -> Option<&Row> {
        let want = paths::key(Path::new(file));
        self.rows
            .iter()
            .find(|r| !r.path.is_empty() && paths::key(&self.resolve(&r.path)) == want)
    }
}

/// Load and validate a register file. An error here gives exit code 2.
pub fn load(path: &str) -> Result<Register, String> {
    let text = read_utf8(Path::new(path)).map_err(|e| format!("Cannot read the register {}: {}", path, e))?;
    let table = csvio::table(&text);
    let missing = table.missing(&COLUMNS);
    if !missing.is_empty() {
        return Err(format!(
            "The register {} lacks these columns: {}.",
            path,
            missing.join(", ")
        ));
    }
    let mut rows = Vec::new();
    for rec in &table.rows {
        let v = |c: &str| strip(&table.get(rec, c)).to_string();
        let row = Row {
            policy_id: v("policy_id"),
            title: v("title"),
            topic: v("topic"),
            version: v("version"),
            adopted_date: v("adopted_date"),
            review_cycle_months: v("review_cycle_months"),
            owner: v("owner"),
            status: v("status"),
            path: v("path"),
            line: rec.line,
        };
        let place = format!("The register {}, line {}", path, rec.line);
        if row.policy_id.is_empty() {
            return Err(format!("{}: policy_id is empty.", place));
        }
        if !STATUSES.contains(&row.status.as_str()) {
            return Err(format!(
                "{}: status '{}' is not draft, adopted, or retired.",
                place, row.status
            ));
        }
        if !row.adopted_date.is_empty() && Date::parse(&row.adopted_date).is_none() {
            return Err(format!(
                "{}: adopted_date '{}' is not YYYY-MM-DD.",
                place, row.adopted_date
            ));
        }
        if !row.review_cycle_months.is_empty() && cycle_months(&row.review_cycle_months).is_none() {
            return Err(format!(
                "{}: review_cycle_months must be a number from 1 to 60.",
                place
            ));
        }
        if row.status == "adopted" && (row.adopted_date.is_empty() || row.review_cycle_months.is_empty()) {
            return Err(format!(
                "{}: an adopted policy needs adopted_date and review_cycle_months.",
                place
            ));
        }
        rows.push(row);
    }
    Ok(Register::new(path, rows))
}

/// PC050 and PC051: problems inside the register itself.
pub fn check(reg: &Register) -> Vec<Finding> {
    let mut out = Vec::new();
    let mut first: Vec<(String, usize)> = Vec::new();
    for r in &reg.rows {
        match first.iter().find(|(id, _)| *id == r.policy_id) {
            Some((_, line)) => out.push(Finding::new(
                &reg.path,
                Some(r.line),
                "PC050",
                "ERROR",
                format!(
                    "The policy_id {} appears twice in the register (lines {} and {}).",
                    r.policy_id, line, r.line
                ),
            )),
            None => first.push((r.policy_id.clone(), r.line)),
        }
        if r.path.is_empty() || !reg.resolve(&r.path).is_file() {
            out.push(Finding::new(
                &reg.path,
                Some(r.line),
                "PC051",
                "ERROR",
                format!("The file '{}' for {} does not exist.", r.path, r.policy_id),
            ));
        }
    }
    out
}

/// One adopted policy that is overdue or due within the window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReviewItem {
    pub policy_id: String,
    pub version: String,
    pub due: String,
    pub days_left: i64,
    pub owner: String,
    pub status: &'static str,
}

/// Adopted policies that are overdue or due within the window, soonest first.
pub fn review_items(reg: &Register, today: Date, window: i64) -> Vec<ReviewItem> {
    let mut items = Vec::new();
    for r in reg.rows.iter().filter(|r| r.status == "adopted") {
        let (adopted, cycle) = match (Date::parse(&r.adopted_date), cycle_months(&r.review_cycle_months)) {
            (Some(a), Some(c)) => (a, c),
            _ => continue,
        };
        let due = adopted.add_months(cycle);
        let left = days_left(due, today);
        let status = if left < 0 {
            "OVERDUE"
        } else if left <= window {
            "DUE SOON"
        } else {
            continue;
        };
        items.push(ReviewItem {
            policy_id: r.policy_id.clone(),
            version: r.version.clone(),
            due: due.iso(),
            days_left: left,
            owner: r.owner.clone(),
            status,
        });
    }
    items.sort_by(|a, b| (a.due.as_str(), a.policy_id.as_str()).cmp(&(b.due.as_str(), b.policy_id.as_str())));
    items
}

/// Add the .md files under a folder: files first, then subfolders, each in name order.
fn walk(dir: &str, out: &mut Vec<String>) {
    let entries = match fs::read_dir(dir) {
        Ok(e) => e,
        Err(_) => return,
    };
    let mut files: Vec<String> = Vec::new();
    let mut dirs: Vec<String> = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if Path::new(&paths::join_text(dir, &name)).is_dir() {
            dirs.push(name);
        } else {
            files.push(name);
        }
    }
    files.sort();
    dirs.sort();
    for f in &files {
        if f.to_lowercase().ends_with(".md") {
            out.push(paths::join_text(dir, f));
        }
    }
    for d in &dirs {
        walk(&paths::join_text(dir, d), out);
    }
}

/// Return (real path, shown path) for each .md file under the given paths.
/// The shown path uses "/" separators.
pub fn collect(inputs: &[String]) -> Result<Vec<(PathBuf, String)>, String> {
    let mut out = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for p in inputs {
        let path = Path::new(p);
        let found: Vec<String> = if path.is_dir() {
            let mut v = Vec::new();
            walk(p, &mut v);
            v
        } else if path.is_file() {
            vec![p.clone()]
        } else {
            return Err(format!("The path {} does not exist.", p));
        };
        for f in found {
            if seen.insert(paths::key(Path::new(&f))) {
                let shown = f.replace('\\', "/");
                out.push((PathBuf::from(f), shown));
            }
        }
    }
    Ok(out)
}

/// Make register rows from policy files. Return (rows, skipped files).
/// Each row has the values of COLUMNS in order.
pub fn build(directory: &str, out_path: &str) -> Result<(Vec<Vec<String>>, Vec<String>), String> {
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut skipped = Vec::new();
    let out_abs = paths::absolute(Path::new(out_path));
    let out_dir = out_abs.parent().map(|p| p.to_path_buf()).unwrap_or(out_abs.clone());
    for (real, shown) in collect(&[directory.to_string()])? {
        let pol = read_policy(&real, &shown)?;
        if pol.fm.is_none() {
            skipped.push(shown);
            continue;
        }
        let mut row: Vec<String> = COLUMNS[..8].iter().map(|&c| pol.field(c).to_string()).collect();
        row.push(paths::relative(&real, &out_dir));
        rows.push(row);
    }
    // Sort by policy_id (column 0), then path (column 8).
    rows.sort_by(|a, b| (&a[0], &a[8]).cmp(&(&b[0], &b[8])));
    Ok((rows, skipped))
}

/// Write register rows to a CSV file. Make the parent folder when needed.
pub fn write(rows: &[Vec<String>], out_path: &str) -> Result<(), String> {
    let out = Path::new(out_path);
    if let Some(parent) = out.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| format!("Cannot write {}: {}", out_path, e))?;
        }
    }
    let header: Vec<String> = COLUMNS.iter().map(|c| c.to_string()).collect();
    let mut text = csvio::line(&header);
    for row in rows {
        text.push_str(&csvio::line(row));
    }
    fs::write(out, text).map_err(|e| format!("Cannot write {}: {}", out_path, e))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cycle_limits() {
        assert_eq!(cycle_months("12"), Some(12));
        assert_eq!(cycle_months("0"), None);
        assert_eq!(cycle_months("61"), None);
        assert_eq!(cycle_months("1x"), None);
        assert_eq!(cycle_months(""), None);
    }
}
