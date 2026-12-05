//! A small CSV reader and writer (comma, double quote, no escape character).

/// One record and the physical line number where it ends.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    pub fields: Vec<String>,
    pub line: usize,
}

/// Split text into physical lines. Keep the line end of each line.
fn physical_lines(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\n' {
            out.push((std::mem::take(&mut cur), "\n".to_string()));
        } else if c == '\r' {
            if chars.peek() == Some(&'\n') {
                chars.next();
                out.push((std::mem::take(&mut cur), "\r\n".to_string()));
            } else {
                out.push((std::mem::take(&mut cur), "\r".to_string()));
            }
        } else {
            cur.push(c);
        }
    }
    if !cur.is_empty() {
        out.push((cur, String::new()));
    }
    out
}

/// Parse CSV text. A blank line gives a record with no fields.
pub fn parse(text: &str) -> Vec<Record> {
    let mut out = Vec::new();
    let mut fields: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut quoted = false; // inside a quoted field
    let mut quote_seen = false; // a quote inside a quoted field: an end or the first of a pair
    let mut at_start = true; // at the start of a field
    let mut has_data = false; // the record has a character or a quote
    for (n, (content, ending)) in physical_lines(text).into_iter().enumerate() {
        for c in content.chars() {
            has_data = true;
            if quoted {
                if quote_seen {
                    quote_seen = false;
                    if c == '"' {
                        field.push('"');
                        continue;
                    }
                    quoted = false;
                } else {
                    if c == '"' {
                        quote_seen = true;
                    } else {
                        field.push(c);
                    }
                    continue;
                }
            }
            // Outside quotes.
            if c == ',' {
                fields.push(std::mem::take(&mut field));
                at_start = true;
            } else if c == '"' && at_start {
                quoted = true;
                at_start = false;
            } else {
                field.push(c);
                at_start = false;
            }
        }
        if quoted && quote_seen {
            quoted = false;
            quote_seen = false;
        }
        if quoted && !ending.is_empty() {
            // The quoted field goes on to the next line.
            field.push_str(&ending);
            continue;
        }
        if has_data {
            fields.push(std::mem::take(&mut field));
        }
        out.push(Record {
            fields: std::mem::take(&mut fields),
            line: n + 1,
        });
        field.clear();
        quoted = false;
        quote_seen = false;
        at_start = true;
        has_data = false;
    }
    out
}

/// Records as a header and data rows. Blank records are skipped.
pub struct Table {
    pub header: Vec<String>,
    pub rows: Vec<Record>,
}

pub fn table(text: &str) -> Table {
    let mut header: Vec<String> = Vec::new();
    let mut rows = Vec::new();
    let mut have_header = false;
    for rec in parse(text) {
        if rec.fields.is_empty() {
            continue;
        }
        if have_header {
            rows.push(rec);
        } else {
            header = rec.fields;
            have_header = true;
        }
    }
    Table { header, rows }
}

impl Table {
    /// The value of a column in a row, or "" when the row is short.
    pub fn get(&self, rec: &Record, column: &str) -> String {
        let mut value = String::new();
        for (i, name) in self.header.iter().enumerate() {
            if name == column && i < rec.fields.len() {
                value = rec.fields[i].clone();
            }
        }
        value
    }

    /// The columns that the header does not have.
    pub fn missing(&self, columns: &[&str]) -> Vec<String> {
        let mut out = Vec::new();
        for &c in columns {
            if !self.header.iter().any(|h| h.as_str() == c) {
                out.push(c.to_string());
            }
        }
        out
    }
}

/// Quote a field when it has a comma, a quote, or a line end.
fn quote(field: &str) -> String {
    if field.contains(|c: char| c == ','|| c == '"' || c == '\n' || c == '\r') {
        format!("\"{}\"", field.replace('"', "\"\""))
    } else {
        field.to_string()
    }
}

/// One CSV line with a "\n" line end.
pub fn line(fields: &[String]) -> String {
    let parts: Vec<String> = fields.iter().map(|f| quote(f)).collect();
    format!("{}\n", parts.join(","))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quotes_blank_lines_and_line_numbers() {
        let recs = parse("a,\"b,c\"\n\nx,\"ab\"c,\"d\"\"e\"\n\"multi\nline\",z\n");
        assert_eq!(recs[0].fields, vec!["a", "b,c"]);
        assert!(recs[1].fields.is_empty());
        assert_eq!(recs[2].fields, vec!["x", "abc", "d\"e"]);
        assert_eq!(recs[3].fields, vec!["multi\nline", "z"]);
        assert_eq!(recs[3].line, 5);
    }

    #[test]
    fn writer_quotes_only_when_needed() {
        let f = vec!["a b".to_string(), "c,d".to_string(), "e\"".to_string(), String::new()];
        assert_eq!(line(&f), "a b,\"c,d\",\"e\"\"\",\n");
    }

    #[test]
    fn short_rows_give_empty_values() {
        let t = table("x,y\n1\n");
        assert_eq!(t.get(&t.rows[0], "x"), "1");
        assert_eq!(t.get(&t.rows[0], "y"), "");
        assert_eq!(t.missing(&["x", "z"]), vec!["z"]);
    }
}
