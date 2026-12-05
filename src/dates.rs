//! Calendar dates, month math, and date text.

pub const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// A calendar date. The field order gives the time order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Date {
    pub year: i64,
    pub month: u32,
    pub day: u32,
}

fn is_leap(year: i64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

fn days_in_month(year: i64, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap(year) {
                29
            } else {
                28
            }
        }
        _ => 0,
    }
}

impl Date {
    /// Return a date when the parts make a real date from year 1 to 9999.
    pub fn new(year: i64, month: u32, day: u32) -> Option<Date> {
        if !(1..=9999).contains(&year) || !(1..=12).contains(&month) {
            return None;
        }
        if day < 1 || day > days_in_month(year, month) {
            return None;
        }
        Some(Date { year, month, day })
    }

    /// Parse YYYY-MM-DD. Return None for any other text.
    pub fn parse(text: &str) -> Option<Date> {
        let b = text.as_bytes();
        if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
            return None;
        }
        for (i, c) in b.iter().enumerate() {
            if i != 4 && i != 7 && !c.is_ascii_digit() {
                return None;
            }
        }
        let year: i64 = text[0..4].parse().ok()?;
        let month: u32 = text[5..7].parse().ok()?;
        let day: u32 = text[8..10].parse().ok()?;
        Date::new(year, month, day)
    }

    /// Add n months. Clamp the day to the end of the target month.
    pub fn add_months(self, n: i64) -> Date {
        let total = (self.year * 12 + self.month as i64 - 1).saturating_add(n);
        let year = total.div_euclid(12);
        let month = (total.rem_euclid(12) + 1) as u32;
        let day = self.day.min(days_in_month(year, month));
        Date { year, month, day }
    }

    /// Days since 1970-01-01.
    pub fn days(self) -> i64 {
        let y = if self.month <= 2 { self.year - 1 } else { self.year };
        let era = (if y >= 0 { y } else { y - 399 }) / 400;
        let yoe = y - era * 400;
        let m = self.month as i64;
        let mp = if m > 2 { m - 3 } else { m + 9 };
        let doy = (153 * mp + 2) / 5 + self.day as i64 - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        era * 146097 + doe - 719468
    }

    /// The date for a count of days since 1970-01-01.
    pub fn from_days(n: i64) -> Date {
        let z = n + 719468;
        let era = (if z >= 0 { z } else { z - 146096 }) / 146097;
        let doe = z - era * 146097;
        let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
        let month = (if mp < 10 { mp + 3 } else { mp - 9 }) as u32;
        let year = yoe + era * 400 + if month <= 2 { 1 } else { 0 };
        Date { year, month, day }
    }

    /// The date of today in UTC.
    pub fn today() -> Date {
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        Date::from_days((secs / 86400) as i64)
    }

    /// YYYY-MM-DD.
    pub fn iso(self) -> String {
        format!("{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }

    /// Text such as "Jan 05, 2026".
    pub fn pretty(self) -> String {
        let name = MONTHS[(self.month as usize).saturating_sub(1) % 12];
        format!("{} {:02}, {}", name, self.day, self.year)
    }
}

/// Days from today to the due date. Below 0 means the due date is past.
pub fn days_left(due: Date, today: Date) -> i64 {
    due.days() - today.days()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(text: &str) -> Date {
        Date::parse(text).unwrap()
    }

    #[test]
    fn add_months_clamps_to_month_end() {
        assert_eq!(d("2026-01-31").add_months(1), d("2026-02-28"));
        assert_eq!(d("2024-01-31").add_months(1), d("2024-02-29"));
        assert_eq!(d("2023-08-31").add_months(6), d("2024-02-29"));
        assert_eq!(d("2025-11-15").add_months(3), d("2026-02-15"));
    }

    #[test]
    fn parse_rejects_bad_text() {
        assert!(Date::parse("2026-02-30").is_none());
        assert!(Date::parse("2026-2-01").is_none());
        assert!(Date::parse("0000-01-01").is_none());
        assert!(Date::parse("").is_none());
        assert!(Date::parse("2026-06-01").is_some());
    }

    #[test]
    fn day_counts_round_trip() {
        assert_eq!(d("1970-01-01").days(), 0);
        assert_eq!(days_left(d("2026-06-21"), d("2026-06-01")), 20);
        assert_eq!(days_left(d("2025-01-15"), d("2026-06-01")), -502);
        for n in [-1000, 0, 59, 60, 20000, 20605] {
            assert_eq!(Date::from_days(n).days(), n);
        }
    }

    #[test]
    fn date_text() {
        assert_eq!(d("2026-01-05").pretty(), "Jan 05, 2026");
        assert_eq!(d("2026-01-05").iso(), "2026-01-05");
    }
}
