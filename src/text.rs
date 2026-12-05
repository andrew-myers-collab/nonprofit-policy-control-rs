//! Text helpers that follow the whitespace and line rules of the original tool.

/// True for each character that the original treats as whitespace.
pub fn is_space(c: char) -> bool {
    c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c)
}

/// Remove whitespace at both ends.
pub fn strip(s: &str) -> &str {
    s.trim_matches(is_space)
}

/// Remove whitespace at the start.
pub fn lstrip(s: &str) -> &str {
    s.trim_start_matches(is_space)
}

/// Remove whitespace at the end.
pub fn rstrip(s: &str) -> &str {
    s.trim_end_matches(is_space)
}

/// Join the words of a text with one space.
pub fn collapse(s: &str) -> String {
    let words: Vec<&str> = s.split(is_space).filter(|w| !w.is_empty()).collect();
    words.join(" ")
}

/// Lower case with spaces collapsed. Topic names compare in this form.
pub fn norm_topic(s: &str) -> String {
    collapse(&s.to_lowercase())
}

/// Split a text into lines. The line ends are not kept.
pub fn split_lines(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                out.push(std::mem::take(&mut cur));
            }
            '\n' | '\u{0b}' | '\u{0c}' | '\u{1c}' | '\u{1d}' | '\u{1e}' | '\u{85}' | '\u{2028}'
            | '\u{2029}' => out.push(std::mem::take(&mut cur)),
            _ => cur.push(c),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// Read a UTF-8 file and drop a leading byte order mark.
pub fn read_utf8(path: &std::path::Path) -> Result<String, String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let text = String::from_utf8(bytes).map_err(|e| e.to_string())?;
    if text.starts_with('\u{feff}') {
        Ok(text['\u{feff}'.len_utf8()..].to_string())
    } else {
        Ok(text)
    }
}

/// True when the text is one or more ASCII digits.
pub fn is_digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_split_on_each_line_end() {
        assert_eq!(split_lines("a\r\nb\rc\n\nd"), vec!["a", "b", "c", "", "d"]);
        assert_eq!(split_lines("a\n"), vec!["a"]);
        assert!(split_lines("").is_empty());
    }

    #[test]
    fn topics_compare_in_lower_case_with_one_space() {
        assert_eq!(norm_topic("  Data   PRIVACY "), "data privacy");
        assert_eq!(strip("\u{1c} x \t"), "x");
    }
}
