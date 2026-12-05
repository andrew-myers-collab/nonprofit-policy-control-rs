//! Synthetic sample data for the fictional "Demo Neighborhood Aid".
//! The files in `samples/` are built into the program. They plant the findings that the demo shows.

use std::fs;
use std::path::Path;

/// Use this date as today to get the planted findings.
pub const SAMPLE_TODAY: &str = "2026-06-01";

/// (path inside the sample folder, file text)
pub const FILES: [(&str, &str); 11] = [
    (
        "policies/conflict-of-interest.md",
        include_str!("../samples/policies/conflict-of-interest.md"),
    ),
    (
        "policies/whistleblower.md",
        include_str!("../samples/policies/whistleblower.md"),
    ),
    (
        "policies/records-retention.md",
        include_str!("../samples/policies/records-retention.md"),
    ),
    (
        "policies/financial-controls.md",
        include_str!("../samples/policies/financial-controls.md"),
    ),
    (
        "policies/volunteer-screening.md",
        include_str!("../samples/policies/volunteer-screening.md"),
    ),
    (
        "policies/data-privacy.md",
        include_str!("../samples/policies/data-privacy.md"),
    ),
    (
        "policies/gift-acceptance.md",
        include_str!("../samples/policies/gift-acceptance.md"),
    ),
    (
        "policies/expense-reimbursement.md",
        include_str!("../samples/policies/expense-reimbursement.md"),
    ),
    ("register.csv", include_str!("../samples/register.csv")),
    ("grants.csv", include_str!("../samples/grants.csv")),
    ("profile.json", include_str!("../samples/profile.json")),
];

/// Write the sample files to a folder. Line ends are always "\n".
pub fn write_sample(out_dir: &Path) -> Result<(), String> {
    for &(rel, text) in FILES.iter() {
        let target = out_dir.join(rel);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("Cannot write {}: {}", target.display(), e))?;
        }
        let text = text.replace("\r\n", "\n");
        fs::write(&target, text).map_err(|e| format!("Cannot write {}: {}", target.display(), e))?;
    }
    Ok(())
}
