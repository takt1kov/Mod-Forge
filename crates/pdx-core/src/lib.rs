//! Clausewitz (PDX) script tokenizer, parser and printer, plus helpers for
//! validating script and localisation files.
//!
//! The parser keeps the data model close to the file format: a document is a
//! block of entries, where each entry may be a bare value (`foo bar`) or a
//! `key operator value` triple. Comments are dropped by the parser because
//! editing is text based: files are validated with this crate and written back
//! verbatim, so no trivia is ever lost.

pub mod diagnostic;
pub mod parser;
pub mod printer;
pub mod tokenizer;
pub mod yml;

pub use diagnostic::{Diagnostic, Severity};
pub use parser::{Block, Document, Entry, ParseError, Scalar, Value};
pub use printer::print_document;
pub use tokenizer::{tokenize, Token, TokenKind, TokenizeError};

/// Validates a PDX script, returning at most one diagnostic (the first error).
pub fn validate_script(input: &str) -> Vec<Diagnostic> {
    match Document::parse(input) {
        Ok(_) => Vec::new(),
        Err(err) => vec![Diagnostic::error(err.line, err.column, err.message)],
    }
}

/// Validates a file by extension: `.yml`/`.yaml` use the localisation parser,
/// `.csv` is data (not validated), everything else is treated as PDX script.
pub fn validate_file(relative_path: &str, input: &str) -> Vec<Diagnostic> {
    let lower = relative_path.to_ascii_lowercase();
    if lower.ends_with(".yml") || lower.ends_with(".yaml") {
        yml::validate(input)
    } else if lower.ends_with(".csv") {
        Vec::new()
    } else {
        validate_script(input)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokenizes_comments_and_strings() {
        let tokens = tokenize("# comment\nname = \"Test Mod\" # trailing\nx=1").unwrap();
        let idents: Vec<&str> = tokens
            .iter()
            .filter(|t| t.kind == TokenKind::Ident)
            .map(|t| t.text.as_str())
            .collect();
        assert_eq!(idents, vec!["name", "x", "1"]);
        assert!(tokens
            .iter()
            .any(|t| t.kind == TokenKind::Str && t.text == "Test Mod"));
    }

    #[test]
    fn tracks_positions() {
        let tokens = tokenize("a = b\n  # comment\n\tc = { d }").unwrap();
        let c = tokens.iter().find(|t| t.text == "c").unwrap();
        assert_eq!((c.line, c.column), (3, 2));
        let brace = tokens
            .iter()
            .find(|t| t.kind == TokenKind::OpenBrace)
            .unwrap();
        assert_eq!((brace.line, brace.column), (3, 6));
    }

    #[test]
    fn parses_focus_snippet() {
        let text = r#"
focus_tree = {
    id = test_tree
    country = { factor = 0 modifier = { add = 10 tag = TAG } }
    focus = {
        id = focus_a
        icon = GFX_focus_a
        x = 0
        y = 0
        cost = 10
        prerequisite = { focus = focus_b }
    }
}
"#;
        let doc = Document::parse(text).unwrap();
        let tree = doc.get("focus_tree").unwrap().as_block().unwrap();
        assert_eq!(tree.get("id").unwrap().as_scalar(), Some("test_tree"));

        let country = tree.get("country").unwrap().as_block().unwrap();
        assert_eq!(country.get("factor").unwrap().as_scalar(), Some("0"));

        let focus = tree.get("focus").unwrap().as_block().unwrap();
        assert_eq!(focus.get("id").unwrap().as_scalar(), Some("focus_a"));
        let prerequisite = focus.get("prerequisite").unwrap().as_block().unwrap();
        assert_eq!(
            prerequisite.get("focus").unwrap().as_scalar(),
            Some("focus_b")
        );
    }

    #[test]
    fn parses_bare_value_lists() {
        let doc = Document::parse("rgb = { 1 2 3 }\ntags = { \"A\" \"B\" }").unwrap();
        let rgb = doc.get("rgb").unwrap().as_block().unwrap();
        let values: Vec<&str> = rgb.scalars().map(|s| s.text.as_str()).collect();
        assert_eq!(values, vec!["1", "2", "3"]);

        let tags = doc.get("tags").unwrap().as_block().unwrap();
        let values: Vec<&str> = tags.scalars().map(|s| s.text.as_str()).collect();
        assert_eq!(values, vec!["A", "B"]);
    }

    #[test]
    fn handles_all_operators() {
        let doc = Document::parse("a = { b > 3 c < 4 d >= 5 e <= 6 f != 7 g == 8 }").unwrap();
        let block = doc.get("a").unwrap().as_block().unwrap();
        let op_of = |name: &str| {
            block
                .entries
                .iter()
                .find(|e| e.key.as_ref().map(|k| k.text.as_str()) == Some(name))
                .and_then(|e| e.op.clone())
        };
        assert_eq!(op_of("b").as_deref(), Some(">"));
        assert_eq!(op_of("c").as_deref(), Some("<"));
        assert_eq!(op_of("d").as_deref(), Some(">="));
        assert_eq!(op_of("e").as_deref(), Some("<="));
        assert_eq!(op_of("f").as_deref(), Some("!="));
        assert_eq!(op_of("g").as_deref(), Some("=="));
    }

    #[test]
    fn handles_negated_operators() {
        let doc = Document::parse("a = { b !< 3 c !> 4 }").unwrap();
        let block = doc.get("a").unwrap().as_block().unwrap();
        let op_of = |name: &str| {
            block
                .entries
                .iter()
                .find(|e| e.key.as_ref().map(|k| k.text.as_str()) == Some(name))
                .and_then(|e| e.op.clone())
        };
        assert_eq!(op_of("b").as_deref(), Some("!<"));
        assert_eq!(op_of("c").as_deref(), Some("!>"));
    }

    #[test]
    fn round_trips_through_printer() {
        let text = "rgb = { 1 2 3 }\nfoo = bar\nblock = {\n\ta = 1\n\tb = \"c c\"\n}\n";
        let first = Document::parse(text).unwrap();
        let printed = print_document(&first);
        let second = Document::parse(&printed).unwrap();
        assert_eq!(first, second);
    }

    #[test]
    fn reports_unclosed_block_with_position() {
        let diagnostics = validate_script("outer = {\n  inner = 1\n");
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(diagnostics[0].severity, Severity::Error);
        assert!(diagnostics[0].message.contains('}'));
        assert_eq!(diagnostics[0].line, 2);
    }

    #[test]
    fn accepts_valid_script() {
        assert!(validate_script("focus_tree = { id = x }").is_empty());
    }

    #[test]
    fn parses_localisation() {
        let text = "\u{feff}l_russian:\n KEY_ONE:0 \"Значение\"\n KEY_TWO: \"Без версии\" # note\n";
        let (file, diagnostics) = yml::parse(text);
        assert!(diagnostics.is_empty());
        assert_eq!(file.language.as_deref(), Some("l_russian"));
        assert_eq!(file.entries.len(), 2);
        assert_eq!(file.entries[0].key, "KEY_ONE");
        assert_eq!(file.entries[0].version.as_deref(), Some("0"));
        assert_eq!(file.entries[0].value, "Значение");
        assert_eq!(file.entries[1].version, None);
    }

    #[test]
    fn reports_bad_localisation_entries() {
        let text = "l_english:\n FOO bar\n BAR:0 unquoted\n BAZ:0 \"ok\"\n BAZ:0 \"dup\"\n";
        let (file, diagnostics) = yml::parse(text);
        assert_eq!(file.entries.len(), 2);
        assert!(diagnostics
            .iter()
            .any(|d| d.severity == Severity::Error && d.message.contains("FOO")));
        assert!(diagnostics
            .iter()
            .any(|d| d.severity == Severity::Error && d.message.contains("quoted")));
        assert!(diagnostics
            .iter()
            .any(|d| d.severity == Severity::Warning && d.message.contains("duplicate")));
    }

    #[test]
    fn dispatch_validation_by_extension() {
        assert!(
            validate_file("localisation/english/x.yml", "l_english:\n KEY:0 \"v\"\n").is_empty()
        );
        assert!(!validate_file("events/x.txt", "event = {").is_empty());
        assert!(validate_file("map/definition.csv", "1;2;3;color\n").is_empty());
    }
}
