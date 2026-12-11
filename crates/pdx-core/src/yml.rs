//! Parser for HOI4 localisation files (`localisation/**/*.yml`).
//!
//! The format is line based:
//!
//! ```text
//! l_english:
//!  KEY:0 "Value"
//! ```
//!
//! Parsing is tolerant: malformed entries are reported as diagnostics and the
//! rest of the file is still parsed.

use std::collections::HashMap;

use crate::diagnostic::Diagnostic;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocEntry {
    pub key: String,
    pub version: Option<String>,
    pub value: String,
    pub line: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LocFile {
    pub language: Option<String>,
    pub entries: Vec<LocEntry>,
}

pub fn parse(input: &str) -> (LocFile, Vec<Diagnostic>) {
    let input = input.strip_prefix('\u{feff}').unwrap_or(input);
    let mut file = LocFile::default();
    let mut diagnostics = Vec::new();
    let mut seen: HashMap<String, u32> = HashMap::new();

    for (index, raw) in input.lines().enumerate() {
        let line = index as u32 + 1;
        let text = raw.trim();
        if text.is_empty() || text.starts_with('#') {
            continue;
        }

        // Language headers look like `l_english:`. Requiring the `l_`
        // prefix keeps a malformed bare `KEY:` line from being swallowed
        // as a header instead of reported as an error.
        let is_header = text.starts_with("l_")
            && text.ends_with(':')
            && !text[..text.len() - 1].contains(':')
            && !text[..text.len() - 1].contains(char::is_whitespace);
        if is_header {
            file.language = Some(text[..text.len() - 1].to_string());
            continue;
        }

        let Some((key_part, rest)) = text.split_once(':') else {
            diagnostics.push(Diagnostic::error(
                line,
                1,
                format!("expected 'KEY:version \"value\"', got '{text}'"),
            ));
            continue;
        };
        let key = key_part.trim();
        if key.is_empty() {
            diagnostics.push(Diagnostic::error(line, 1, "empty localisation key"));
            continue;
        }

        let mut rest = rest.trim_start();
        let mut version = None;
        let digits_len = rest.chars().take_while(|c| c.is_ascii_digit()).count();
        if digits_len > 0 {
            version = Some(rest[..digits_len].to_string());
            rest = rest[digits_len..].trim_start();
        }

        if !rest.starts_with('"') {
            diagnostics.push(Diagnostic::error(
                line,
                1,
                format!("value for '{key}' must be quoted"),
            ));
            continue;
        }

        let mut value = String::new();
        let mut closed = false;
        let mut escaped = false;
        for ch in rest[1..].chars() {
            if escaped {
                value.push('\\');
                value.push(ch);
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                closed = true;
                break;
            } else {
                value.push(ch);
            }
        }
        if !closed {
            diagnostics.push(Diagnostic::error(
                line,
                1,
                format!("unterminated string for '{key}'"),
            ));
            continue;
        }

        if let Some(first_line) = seen.get(key) {
            diagnostics.push(Diagnostic::warning(
                line,
                1,
                format!("duplicate key '{key}' (first defined on line {first_line})"),
            ));
        } else {
            seen.insert(key.to_string(), line);
        }

        file.entries.push(LocEntry {
            key: key.to_string(),
            version,
            value,
            line,
        });
    }

    (file, diagnostics)
}

pub fn validate(input: &str) -> Vec<Diagnostic> {
    parse(input).1
}
