//! The finding record, its sort order, and severity counts.

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    pub path: String,
    /// Line number, or None when the finding has no line.
    pub line: Option<usize>,
    pub id: &'static str,
    pub severity: &'static str,
    pub message: String,
}

impl Finding {
    pub fn new(
        path: &str,
        line: Option<usize>,
        id: &'static str,
        severity: &'static str,
        message: String,
    ) -> Finding {
        Finding {
            path: path.to_string(),
            line,
            id,
            severity,
            message,
        }
    }

    /// One text line: `<path>:<line or ->: <ID> <SEVERITY> <message>`.
    pub fn text_line(&self) -> String {
        let loc = match self.line {
            Some(n) => n.to_string(),
            None => "-".to_string(),
        };
        format!("{}:{}: {} {} {}", self.path, loc, self.id, self.severity, self.message)
    }
}

/// Sort by path, then line (no line counts as 0), then rule ID. The sort is stable.
pub fn sort_findings(findings: &mut [Finding]) {
    findings.sort_by(|a, b| {
        let ka = (a.path.as_str(), a.line.unwrap_or(0), a.id);
        let kb = (b.path.as_str(), b.line.unwrap_or(0), b.id);
        ka.cmp(&kb)
    });
}

/// Count of ERROR and WARN findings. INFO is not counted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Counts {
    pub error: usize,
    pub warn: usize,
}

pub fn counts(findings: &[Finding]) -> Counts {
    Counts {
        error: findings.iter().filter(|f| f.severity == "ERROR").count(),
        warn: findings.iter().filter(|f| f.severity == "WARN").count(),
    }
}

pub fn days_text(n: i64) -> String {
    if n == 1 {
        "1 day".to_string()
    } else {
        format!("{} days", n)
    }
}
