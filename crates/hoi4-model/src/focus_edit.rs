//! Surgical, comment-preserving edits of national focus tree files.
//!
//! Like the state editor, edits are line based: scalar fields (`x`, `y`,
//! `cost`, `icon`) are replaced in place, `prerequisite` /
//! `mutually_exclusive` blocks are rewritten, and unrelated content —
//! comments, `completion_reward`, `available`, `ai_will_do` — survives
//! untouched. Deleting a focus also strips `focus = <id>` references from
//! the remaining focuses.

use std::path::Path;

use serde::Deserialize;

use crate::project_file::{read_project_file_with_fallbacks, sanitize_relative};

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum FocusAction {
    Update,
    Delete,
    Add,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FocusEdit {
    /// Existing focus id for update/delete; the new id for add.
    pub id: String,
    pub action: FocusAction,
    #[serde(default)]
    pub x: Option<i32>,
    #[serde(default)]
    pub y: Option<i32>,
    #[serde(default)]
    pub cost: Option<i32>,
    /// Empty string removes the `icon` line.
    #[serde(default)]
    pub icon: Option<String>,
    /// `Some` replaces the whole prerequisite block (`focus = <id>` lines).
    #[serde(default)]
    pub prerequisite: Option<Vec<String>>,
    /// `Some` replaces the whole mutually_exclusive block.
    #[serde(default)]
    pub mutually_exclusive: Option<Vec<String>>,
    /// `Some` replaces the whole completion_reward block. Each entry is
    /// written as `key <op> value` on its own line; `value` may itself be
    /// an inline `{ ... }` block.
    #[serde(default)]
    pub completion_reward: Option<Vec<RewardLine>>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RewardLine {
    pub key: String,
    #[serde(default)]
    pub op: Option<String>,
    pub value: String,
}

/// Applies the edit and saves through the backup-aware project writer.
/// Returns the backup path when a previous file version was copied aside.
pub fn apply_focus_edit(
    root: &Path,
    relative: &str,
    edit: &FocusEdit,
) -> Result<Option<String>, String> {
    apply_focus_edit_with_fallbacks(root, &[], relative, edit)
}

pub fn apply_focus_edit_with_fallbacks(
    root: &Path,
    fallbacks: &[&Path],
    relative: &str,
    edit: &FocusEdit,
) -> Result<Option<String>, String> {
    let clean = sanitize_relative(relative)?;
    if !root.join(&clean).is_file() && !fallbacks.iter().any(|base| base.join(&clean).is_file()) {
        return Err(format!(
            "Focus file not found in the mod folder: {}",
            clean.display()
        ));
    }
    let file = read_project_file_with_fallbacks(root, fallbacks, relative)?;
    let mut lines: Vec<String> = file.content.split('\n').map(str::to_string).collect();

    match edit.action {
        FocusAction::Update => update_focus(&mut lines, edit)?,
        FocusAction::Delete => delete_focus(&mut lines, edit.id.trim())?,
        FocusAction::Add => add_focus(&mut lines, edit)?,
    }

    let content = lines.join("\n");
    pdx_core::Document::parse(&content)
        .map_err(|err| format!("Edit produced invalid script: {err}"))?;
    if content == file.content {
        return Ok(None);
    }
    let outcome =
        crate::project_file::save_project_file(root, relative, &content, file.had_bom, &file.eol)?;
    Ok(outcome.backup)
}

fn update_focus(lines: &mut Vec<String>, edit: &FocusEdit) -> Result<(), String> {
    let id = edit.id.trim();
    if id.is_empty() {
        return Err("Focus id cannot be empty".into());
    }
    for (key, value) in [("x", edit.x), ("y", edit.y), ("cost", edit.cost)] {
        if let Some(number) = value {
            set_focus_scalar(lines, id, key, &number.to_string())?;
        }
    }
    if let Some(icon) = &edit.icon {
        let icon = icon.trim();
        if icon.is_empty() {
            remove_focus_scalar(lines, id, "icon")?;
        } else {
            validate_token(icon, "icon")?;
            set_focus_scalar(lines, id, "icon", icon)?;
        }
    }
    if let Some(prerequisite) = &edit.prerequisite {
        let ids = validate_id_list(prerequisite, "prerequisite")?;
        place_ref_block(lines, id, "prerequisite", &ids)?;
    }
    if let Some(exclusive) = &edit.mutually_exclusive {
        let ids = validate_id_list(exclusive, "mutually exclusive")?;
        place_ref_block(lines, id, "mutually_exclusive", &ids)?;
    }
    if let Some(reward) = &edit.completion_reward {
        place_reward_block(lines, id, reward)?;
    }
    Ok(())
}

fn delete_focus(lines: &mut Vec<String>, id: &str) -> Result<(), String> {
    let span = find_focus_span(lines, id)
        .ok_or_else(|| format!("Focus '{id}' was not found in this file"))?;
    remove_span(lines, &span);
    strip_focus_refs(lines, id);
    Ok(())
}

fn add_focus(lines: &mut Vec<String>, edit: &FocusEdit) -> Result<(), String> {
    let id = edit.id.trim();
    validate_focus_id(id)?;
    if find_focus_span(lines, id).is_some() {
        return Err(format!("Focus '{id}' already exists in this file"));
    }
    let x = edit.x.unwrap_or(0);
    let y = edit.y.unwrap_or(0);
    let cost = edit.cost.unwrap_or(10);
    if let Some(icon) = &edit.icon {
        let icon = icon.trim();
        if !icon.is_empty() {
            validate_token(icon, "icon")?;
        }
    }
    let prerequisite = match &edit.prerequisite {
        Some(ids) => validate_id_list(ids, "prerequisite")?,
        None => Vec::new(),
    };
    let exclusive = match &edit.mutually_exclusive {
        Some(ids) => validate_id_list(ids, "mutually exclusive")?,
        None => Vec::new(),
    };

    let tree = find_tree_spans(lines)
        .into_iter()
        .next()
        .ok_or_else(|| "No focus_tree block found in this file".to_string())?;
    let focus_indent = child_indent(lines, &tree);
    let field_indent = format!("{focus_indent}\t");

    let mut block = vec![
        format!("{focus_indent}focus = {{"),
        format!("{field_indent}id = {id}"),
    ];
    if let Some(icon) = edit.icon.as_deref().map(str::trim) {
        if !icon.is_empty() {
            block.push(format!("{field_indent}icon = {icon}"));
        }
    }
    block.push(format!("{field_indent}x = {x}"));
    block.push(format!("{field_indent}y = {y}"));
    block.push(format!("{field_indent}cost = {cost}"));
    push_ref_block(&mut block, &field_indent, "prerequisite", &prerequisite);
    push_ref_block(&mut block, &field_indent, "mutually_exclusive", &exclusive);
    if let Some(reward) = &edit.completion_reward {
        let entries = validate_reward(reward)?;
        if !entries.is_empty() {
            block.push(format!("{field_indent}completion_reward = {{"));
            for (key, op, value) in &entries {
                block.push(format!("{field_indent}\t{key} {op} {value}"));
            }
            block.push(format!("{field_indent}}}"));
        }
    }
    block.push(format!("{focus_indent}}}"));

    for (offset, line) in block.into_iter().enumerate() {
        lines.insert(tree.close + offset, line);
    }
    Ok(())
}

fn push_ref_block(block: &mut Vec<String>, field_indent: &str, key: &str, ids: &[String]) {
    if ids.is_empty() {
        return;
    }
    block.push(format!("{field_indent}{key} = {{"));
    for id in ids {
        block.push(format!("{field_indent}\tfocus = {id}"));
    }
    block.push(format!("{field_indent}}}"));
}

fn set_focus_scalar(
    lines: &mut Vec<String>,
    id: &str,
    key: &str,
    value: &str,
) -> Result<(), String> {
    let span = find_focus_span(lines, id)
        .ok_or_else(|| format!("Focus '{id}' was not found in this file"))?;
    if span.open == span.close {
        return Err(format!(
            "Focus '{id}' is written on a single line and cannot be edited"
        ));
    }
    set_scalar_in_span(lines, &span, key, value);
    Ok(())
}

fn remove_focus_scalar(lines: &mut Vec<String>, id: &str, key: &str) -> Result<(), String> {
    let span = find_focus_span(lines, id)
        .ok_or_else(|| format!("Focus '{id}' was not found in this file"))?;
    if let Some(index) = find_child_scalar(lines, span.open + 1, span.close, key) {
        lines.remove(index);
    }
    Ok(())
}

fn set_scalar_in_span(lines: &mut Vec<String>, span: &Span, key: &str, value: &str) {
    let existing = find_child_scalar(lines, span.open + 1, span.close, key);
    match existing {
        Some(index) => {
            let indent = leading_ws(&lines[index]).to_string();
            let (_, comment) = split_comment(&lines[index]);
            let suffix = if comment.is_empty() {
                String::new()
            } else {
                format!(" {comment}")
            };
            lines[index] = format!("{indent}{key} = {value}{suffix}");
        }
        None => {
            let indent = child_indent(lines, span);
            lines.insert(span.close, format!("{indent}{key} = {value}"));
        }
    }
}

fn place_ref_block(
    lines: &mut Vec<String>,
    id: &str,
    key: &str,
    ids: &[String],
) -> Result<(), String> {
    let span = find_focus_span(lines, id)
        .ok_or_else(|| format!("Focus '{id}' was not found in this file"))?;
    if span.open == span.close {
        return Err(format!(
            "Focus '{id}' is written on a single line and cannot be edited"
        ));
    }
    if let Some(block) = find_child_block(lines, span.open + 1, span.close, key) {
        if ids.is_empty() {
            remove_span(lines, &block);
        } else if block.open == block.close {
            let indent = block.indent.clone();
            let inner = format!("{indent}\t");
            let mut replacement = vec![format!("{indent}{key} = {{")];
            for entry in ids {
                replacement.push(format!("{inner}focus = {entry}"));
            }
            replacement.push(format!("{indent}}}"));
            lines.splice(block.open..=block.close, replacement);
        } else {
            let inner_indent = child_indent(lines, &block);
            let body: Vec<String> = ids
                .iter()
                .map(|entry| format!("{inner_indent}focus = {entry}"))
                .collect();
            lines.splice(block.open + 1..block.close, body);
        }
        return Ok(());
    }
    if ids.is_empty() {
        return Ok(());
    }
    let focus_indent = child_indent(lines, &span);
    let mut chunk = vec![format!("{focus_indent}{key} = {{")];
    for entry in ids {
        chunk.push(format!("{focus_indent}\tfocus = {entry}"));
    }
    chunk.push(format!("{focus_indent}}}"));
    for (offset, line) in chunk.into_iter().enumerate() {
        lines.insert(span.close + offset, line);
    }
    Ok(())
}

/// Replaces the `completion_reward = { ... }` block contents. An empty
/// list removes the block entirely; a missing block is created when the
/// list is non-empty.
fn place_reward_block(
    lines: &mut Vec<String>,
    id: &str,
    reward: &[RewardLine],
) -> Result<(), String> {
    let span = find_focus_span(lines, id)
        .ok_or_else(|| format!("Focus '{id}' was not found in this file"))?;
    if span.open == span.close {
        return Err(format!(
            "Focus '{id}' is written on a single line and cannot be edited"
        ));
    }
    let entries = validate_reward(reward)?;
    if let Some(block) = find_child_block(lines, span.open + 1, span.close, "completion_reward") {
        if entries.is_empty() {
            remove_span(lines, &block);
        } else if block.open == block.close {
            let indent = block.indent.clone();
            let inner = format!("{indent}\t");
            let mut replacement = vec![format!("{indent}completion_reward = {{")];
            for (key, op, value) in &entries {
                replacement.push(format!("{inner}{key} {op} {value}"));
            }
            replacement.push(format!("{indent}}}"));
            lines.splice(block.open..=block.close, replacement);
        } else {
            let inner_indent = child_indent(lines, &block);
            let body: Vec<String> = entries
                .iter()
                .map(|(key, op, value)| format!("{inner_indent}{key} {op} {value}"))
                .collect();
            lines.splice(block.open + 1..block.close, body);
        }
        return Ok(());
    }
    if entries.is_empty() {
        return Ok(());
    }
    let focus_indent = child_indent(lines, &span);
    let mut chunk = vec![format!("{focus_indent}completion_reward = {{")];
    for (key, op, value) in &entries {
        chunk.push(format!("{focus_indent}\t{key} {op} {value}"));
    }
    chunk.push(format!("{focus_indent}}}"));
    for (offset, line) in chunk.into_iter().enumerate() {
        lines.insert(span.close + offset, line);
    }
    Ok(())
}

/// Validates reward rows and returns `(key, op, value)` triples.
/// Empty keys are skipped (blank UI rows); everything else is strict.
fn validate_reward(reward: &[RewardLine]) -> Result<Vec<(String, String, String)>, String> {
    let mut out = Vec::new();
    for line in reward {
        let key = line.key.trim();
        if key.is_empty() {
            continue;
        }
        validate_token(key, "reward key")?;
        let value = line.value.trim();
        if value.is_empty() {
            return Err(format!("Empty value for reward '{key}'"));
        }
        if value.contains('\n') || value.contains('\r') {
            return Err(format!("Reward '{key}' value must be a single line"));
        }
        if brace_delta(value) != 0 {
            return Err(format!("Unbalanced braces in reward '{key}'"));
        }
        let op = line
            .op
            .as_deref()
            .map(str::trim)
            .filter(|op| !op.is_empty())
            .unwrap_or("=");
        if !["=", "==", "!=", "<", ">", "<=", ">="].contains(&op) {
            return Err(format!("Invalid operator '{op}' for reward '{key}'"));
        }
        out.push((key.to_string(), op.to_string(), value.to_string()));
    }
    Ok(out)
}

/// Removes `focus = <id>` lines from every prerequisite /
/// mutually_exclusive block. Blocks left empty are removed entirely.
fn strip_focus_refs(lines: &mut Vec<String>, id: &str) {
    // Collect rewrite operations first, then apply them bottom-up so
    // earlier indices stay valid.
    let mut ops: Vec<(usize, usize, Vec<String>)> = Vec::new();
    for tree in find_tree_spans(lines) {
        for focus in find_focus_spans(lines, &tree) {
            if focus.id.as_deref() == Some(id) {
                continue;
            }
            for key in ["prerequisite", "mutually_exclusive"] {
                let Some(block) = find_child_block(lines, focus.open + 1, focus.close, key) else {
                    continue;
                };
                if block.open == block.close {
                    // Single-line block: drop it only when the deleted id is
                    // its sole focus reference.
                    if inline_pairs(code_part(&lines[block.open]))
                        .iter()
                        .filter(|(key, _)| key == "focus")
                        .all(|(_, value)| unquote(value) == id)
                        && inline_pairs(code_part(&lines[block.open]))
                            .iter()
                            .any(|(key, _)| key == "focus")
                    {
                        ops.push((block.open, block.close + 1, Vec::new()));
                    }
                    continue;
                }
                let inner = &lines[block.open + 1..block.close];
                let kept: Vec<String> = inner
                    .iter()
                    .filter(|line| !is_focus_ref(line, id))
                    .cloned()
                    .collect();
                if kept.len() == inner.len() {
                    continue;
                }
                if kept.is_empty() {
                    ops.push((block.open, block.close + 1, Vec::new()));
                } else {
                    ops.push((block.open + 1, block.close, kept));
                }
            }
        }
    }
    ops.sort_by_key(|(start, _, _)| *start);
    for (start, end, replacement) in ops.into_iter().rev() {
        lines.splice(start..end, replacement);
    }
}

fn is_focus_ref(line: &str, id: &str) -> bool {
    let code = code_part(line);
    let trimmed = code.trim();
    if trimmed.is_empty() {
        return false;
    }
    if let Some((key, rest)) = assignment(code) {
        return key == "focus" && unquote(rest) == id;
    }
    trimmed == id
}

fn validate_id_list(ids: &[String], what: &str) -> Result<Vec<String>, String> {
    let mut unique = Vec::new();
    for raw in ids {
        let id = raw.trim();
        validate_focus_id(id)?;
        if !unique.iter().any(|existing: &String| existing == id) {
            unique.push(id.to_string());
        }
    }
    if unique.is_empty() && !ids.is_empty() {
        return Err(format!("{what} list is empty after cleanup"));
    }
    Ok(unique)
}

fn validate_focus_id(id: &str) -> Result<(), String> {
    let valid = !id.is_empty()
        && id.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
        && !id.chars().next().unwrap().is_ascii_digit();
    if valid {
        Ok(())
    } else {
        Err(format!(
            "Invalid focus id '{id}': use letters, digits and '_' (not starting with a digit)"
        ))
    }
}

fn validate_token(value: &str, what: &str) -> Result<(), String> {
    let valid = value
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' || ch == '.');
    if valid {
        Ok(())
    } else {
        Err(format!("Invalid {what}: '{value}'"))
    }
}

#[derive(Debug, Clone)]
struct Span {
    open: usize,
    close: usize,
    indent: String,
}

struct FocusSpan {
    open: usize,
    close: usize,
    id: Option<String>,
}

fn find_tree_spans(lines: &[String]) -> Vec<Span> {
    let mut spans = Vec::new();
    let mut depth = 0i32;
    let mut index = 0usize;
    while index < lines.len() {
        let code = code_part(&lines[index]);
        if depth == 0 {
            if let Some((key, rest)) = assignment(code) {
                if key == "focus_tree" && rest.contains('{') {
                    if let Some(close) = block_end(lines, index) {
                        spans.push(Span {
                            open: index,
                            close,
                            indent: leading_ws(&lines[index]).to_string(),
                        });
                        index = close + 1;
                        continue;
                    }
                }
            }
        }
        depth += brace_delta(code);
        if depth < 0 {
            depth = 0;
        }
        index += 1;
    }
    spans
}

fn find_focus_spans(lines: &[String], tree: &Span) -> Vec<FocusSpan> {
    let mut spans = Vec::new();
    let mut depth = 0i32;
    let mut index = tree.open + 1;
    while index < tree.close {
        let code = code_part(&lines[index]);
        if depth == 0 {
            if let Some((key, rest)) = assignment(code) {
                if key == "focus" && rest.contains('{') {
                    if let Some(close) = block_end(lines, index) {
                        let span = Span {
                            open: index,
                            close,
                            indent: leading_ws(&lines[index]).to_string(),
                        };
                        let id = focus_id(lines, &span);
                        spans.push(FocusSpan {
                            open: span.open,
                            close: span.close,
                            id,
                        });
                        index = close + 1;
                        depth = 0;
                        continue;
                    }
                }
            }
        }
        depth += brace_delta(code);
        index += 1;
    }
    spans
}

fn find_focus_span(lines: &[String], id: &str) -> Option<Span> {
    for tree in find_tree_spans(lines) {
        for focus in find_focus_spans(lines, &tree) {
            if focus.id.as_deref() == Some(id) {
                return Some(Span {
                    open: focus.open,
                    close: focus.close,
                    indent: leading_ws(&lines[focus.open]).to_string(),
                });
            }
        }
    }
    None
}

fn focus_id(lines: &[String], span: &Span) -> Option<String> {
    if span.open == span.close {
        return inline_pairs(code_part(&lines[span.open]))
            .into_iter()
            .find(|(key, _)| key == "id")
            .map(|(_, value)| unquote(&value).to_string());
    }
    let mut depth = 0i32;
    for line in lines.iter().take(span.close).skip(span.open + 1) {
        let code = code_part(line);
        if depth == 0 {
            if let Some((key, rest)) = assignment(code) {
                if key == "id" {
                    return Some(unquote(rest).to_string());
                }
            }
        }
        depth += brace_delta(code);
    }
    None
}

fn find_child_block(lines: &[String], from: usize, to: usize, key: &str) -> Option<Span> {
    let mut depth = 0i32;
    let mut index = from;
    while index < to {
        let code = code_part(&lines[index]);
        if depth == 0 {
            if let Some((name, rest)) = assignment(code) {
                if name == key && rest.contains('{') {
                    if let Some(close) = block_end(lines, index) {
                        return Some(Span {
                            open: index,
                            close,
                            indent: leading_ws(&lines[index]).to_string(),
                        });
                    }
                }
            }
        }
        depth += brace_delta(code);
        index += 1;
    }
    None
}

fn find_child_scalar(lines: &[String], from: usize, to: usize, key: &str) -> Option<usize> {
    let mut depth = 0i32;
    for index in from..to.min(lines.len()) {
        let code = code_part(&lines[index]);
        if depth == 0 {
            if let Some((name, _)) = assignment(code) {
                if name == key {
                    return Some(index);
                }
            }
        }
        depth += brace_delta(code);
    }
    None
}

fn child_indent(lines: &[String], span: &Span) -> String {
    for line in lines.iter().take(span.close).skip(span.open + 1) {
        if line.trim().is_empty() {
            continue;
        }
        let ws = leading_ws(line);
        if ws.len() > span.indent.len() {
            return ws.to_string();
        }
    }
    format!("{}\t", span.indent)
}

fn remove_span(lines: &mut Vec<String>, span: &Span) {
    if span.open == span.close {
        lines.remove(span.open);
    } else {
        lines.drain(span.open..=span.close);
    }
}

fn block_end(lines: &[String], open: usize) -> Option<usize> {
    let mut depth = brace_delta(code_part(&lines[open]));
    if depth <= 0 {
        return Some(open);
    }
    for (offset, line) in lines.iter().enumerate().skip(open + 1) {
        depth += brace_delta(code_part(line));
        if depth == 0 {
            return Some(offset);
        }
        if depth < 0 {
            return None;
        }
    }
    None
}

fn assignment(code: &str) -> Option<(&str, &str)> {
    let mut in_quote = false;
    let mut escaped = false;
    for (index, ch) in code.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if in_quote && ch == '\\' {
            escaped = true;
            continue;
        }
        if ch == '"' {
            in_quote = !in_quote;
            continue;
        }
        if ch == '=' && !in_quote {
            let before = code[..index].chars().last();
            let after = code[index + 1..].chars().next();
            if after == Some('=') || matches!(before, Some('<' | '>' | '!' | '=')) {
                continue;
            }
            let key = code[..index].trim();
            if key.is_empty() || key.contains('{') || key.contains('}') {
                continue;
            }
            return Some((key, code[index + 1..].trim()));
        }
    }
    None
}

fn brace_delta(code: &str) -> i32 {
    let mut in_quote = false;
    let mut escaped = false;
    let mut delta = 0i32;
    for ch in code.chars() {
        if escaped {
            escaped = false;
            continue;
        }
        if in_quote && ch == '\\' {
            escaped = true;
            continue;
        }
        match ch {
            '"' => in_quote = !in_quote,
            '{' if !in_quote => delta += 1,
            '}' if !in_quote => delta -= 1,
            _ => {}
        }
    }
    delta
}

fn code_part(line: &str) -> &str {
    split_comment(line).0
}

fn split_comment(line: &str) -> (&str, &str) {
    let mut in_quote = false;
    let mut escaped = false;
    for (index, ch) in line.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if in_quote && ch == '\\' {
            escaped = true;
            continue;
        }
        if ch == '"' {
            in_quote = !in_quote;
            continue;
        }
        if ch == '#' && !in_quote {
            return (&line[..index], &line[index..]);
        }
    }
    (line, "")
}

fn leading_ws(line: &str) -> &str {
    let end = line
        .char_indices()
        .find(|(_, ch)| !ch.is_whitespace())
        .map(|(index, _)| index)
        .unwrap_or(line.len());
    &line[..end]
}

fn unquote(value: &str) -> &str {
    value.trim().trim_matches('"')
}

/// Extracts `key = value` pairs from a single-line block body.
fn inline_pairs(code: &str) -> Vec<(String, String)> {
    let Some(start) = code.find('{') else {
        return Vec::new();
    };
    let Some(end) = code.rfind('}') else {
        return Vec::new();
    };
    if end <= start {
        return Vec::new();
    }
    let body = &code[start + 1..end];
    let chars: Vec<char> = body.chars().collect();
    let mut pairs = Vec::new();
    let mut i = 0usize;
    while i < chars.len() {
        while i < chars.len() && chars[i].is_whitespace() {
            i += 1;
        }
        let key_start = i;
        while i < chars.len() && !chars[i].is_whitespace() && chars[i] != '=' {
            i += 1;
        }
        let key: String = chars[key_start..i].iter().collect();
        while i < chars.len() && chars[i].is_whitespace() {
            i += 1;
        }
        if i >= chars.len() || chars[i] != '=' || key.is_empty() {
            break;
        }
        i += 1;
        while i < chars.len() && chars[i].is_whitespace() {
            i += 1;
        }
        let mut value = String::new();
        if i < chars.len() && chars[i] == '"' {
            value.push('"');
            i += 1;
            while i < chars.len() && chars[i] != '"' {
                value.push(chars[i]);
                i += 1;
            }
            if i < chars.len() {
                value.push('"');
                i += 1;
            }
        } else {
            while i < chars.len() && !chars[i].is_whitespace() {
                value.push(chars[i]);
                i += 1;
            }
        }
        if !value.is_empty() {
            pairs.push((key, value));
        }
    }
    pairs
}

/// Returns the raw source text of a single `focus = { ... }` block,
/// comments and formatting preserved, ready for a code editor.
pub fn focus_block_text(root: &Path, relative: &str, focus_id: &str) -> Result<String, String> {
    focus_block_text_with_fallbacks(root, &[], relative, focus_id)
}

pub fn focus_block_text_with_fallbacks(
    root: &Path,
    fallbacks: &[&Path],
    relative: &str,
    focus_id: &str,
) -> Result<String, String> {
    let id = focus_id.trim();
    if id.is_empty() {
        return Err("Focus id cannot be empty".into());
    }
    let file = read_project_file_with_fallbacks(root, fallbacks, relative)?;
    let lines: Vec<String> = file.content.split('\n').map(str::to_string).collect();
    let span = find_focus_span(&lines, id)
        .ok_or_else(|| format!("Focus '{id}' was not found in this file"))?;
    Ok(lines[span.open..=span.close].join("\n"))
}

/// Replaces the whole `focus = { ... }` block with user-edited source.
/// The replacement must contain exactly one focus whose `id` matches —
/// references from other focuses are left untouched, so renaming is not
/// allowed here (use the structured editor flow for that).
pub fn apply_focus_block_edit(
    root: &Path,
    relative: &str,
    focus_id: &str,
    content: &str,
) -> Result<Option<String>, String> {
    apply_focus_block_edit_with_fallbacks(root, &[], relative, focus_id, content)
}

pub fn apply_focus_block_edit_with_fallbacks(
    root: &Path,
    fallbacks: &[&Path],
    relative: &str,
    focus_id: &str,
    content: &str,
) -> Result<Option<String>, String> {
    let clean = sanitize_relative(relative)?;
    if !root.join(&clean).is_file() && !fallbacks.iter().any(|base| base.join(&clean).is_file()) {
        return Err(format!(
            "Focus file not found in the mod folder: {}",
            clean.display()
        ));
    }
    let id = focus_id.trim();
    if id.is_empty() {
        return Err("Focus id cannot be empty".into());
    }
    let new_lines: Vec<String> = content.lines().map(str::to_string).collect();
    let block_id = validate_block_lines(&new_lines)?;
    if block_id != id {
        return Err(format!(
            "Focus id cannot be changed here (block has '{block_id}', expected '{id}'); \
             use the structured editor or delete and re-add the focus"
        ));
    }

    let file = read_project_file_with_fallbacks(root, fallbacks, relative)?;
    let mut lines: Vec<String> = file.content.split('\n').map(str::to_string).collect();
    let span = find_focus_span(&lines, id)
        .ok_or_else(|| format!("Focus '{id}' was not found in this file"))?;
    lines.splice(span.open..=span.close, new_lines);

    let new_content = lines.join("\n");
    pdx_core::Document::parse(&new_content)
        .map_err(|err| format!("Edited focus block does not parse: {err}"))?;
    if new_content == file.content {
        return Ok(None);
    }
    let outcome = crate::project_file::save_project_file(
        root,
        relative,
        &new_content,
        file.had_bom,
        &file.eol,
    )?;
    Ok(outcome.backup)
}

/// Inserts a user-written `focus = { ... }` block at the end of the first
/// `focus_tree`, before its closing brace. The id is taken from the block
/// itself and must not already exist in the file.
pub fn insert_focus_block(
    root: &Path,
    relative: &str,
    content: &str,
) -> Result<Option<String>, String> {
    insert_focus_block_with_fallbacks(root, &[], relative, content)
}

pub fn insert_focus_block_with_fallbacks(
    root: &Path,
    fallbacks: &[&Path],
    relative: &str,
    content: &str,
) -> Result<Option<String>, String> {
    let clean = sanitize_relative(relative)?;
    if !root.join(&clean).is_file() && !fallbacks.iter().any(|base| base.join(&clean).is_file()) {
        return Err(format!(
            "Focus file not found in the mod folder: {}",
            clean.display()
        ));
    }
    let mut new_lines: Vec<String> = content.lines().map(str::to_string).collect();
    let new_id = validate_block_lines(&new_lines)?;

    let file = read_project_file_with_fallbacks(root, fallbacks, relative)?;
    let mut lines: Vec<String> = file.content.split('\n').map(str::to_string).collect();
    if find_focus_span(&lines, &new_id).is_some() {
        return Err(format!("Focus '{new_id}' already exists in this file"));
    }
    let tree = find_tree_spans(&lines)
        .into_iter()
        .next()
        .ok_or_else(|| "No focus_tree block found in this file".to_string())?;
    let focus_indent = find_focus_spans(&lines, &tree)
        .first()
        .map(|focus| leading_ws(&lines[focus.open]).to_string())
        .unwrap_or_else(|| child_indent(&lines, &tree));
    if let Some(first) = new_lines.first_mut() {
        let trimmed = first.trim_start().to_string();
        *first = format!("{focus_indent}{trimmed}");
    }
    for (offset, line) in new_lines.into_iter().enumerate() {
        lines.insert(tree.close + offset, line);
    }

    let new_content = lines.join("\n");
    pdx_core::Document::parse(&new_content)
        .map_err(|err| format!("Edited focus block does not parse: {err}"))?;
    if new_content == file.content {
        return Ok(None);
    }
    let outcome = crate::project_file::save_project_file(
        root,
        relative,
        &new_content,
        file.had_bom,
        &file.eol,
    )?;
    Ok(outcome.backup)
}

/// The pasted block must be a single `focus = { ... }` with balanced
/// braces. Returns the focus id declared inside the block.
fn validate_block_lines(lines: &[String]) -> Result<String, String> {
    if lines.is_empty() || lines.iter().all(|line| line.trim().is_empty()) {
        return Err("Focus block is empty".into());
    }
    let mut depth = 0i32;
    let mut saw_focus = false;
    for line in lines {
        let code = code_part(line);
        if depth == 0 {
            if let Some((key, rest)) = assignment(code) {
                if key == "focus" {
                    if !rest.contains('{') {
                        return Err("Focus block must start with `focus = {`".into());
                    }
                    saw_focus = true;
                } else if !code.trim().is_empty() {
                    return Err(format!(
                        "Unexpected line outside the focus block: '{}'",
                        code.trim()
                    ));
                }
            }
        }
        depth += brace_delta(code);
        if depth < 0 {
            return Err("Unbalanced braces in focus block".into());
        }
    }
    if !saw_focus {
        return Err("Focus block must start with `focus = {`".into());
    }
    if depth != 0 {
        return Err("Unbalanced braces in focus block".into());
    }

    // Wrap in a synthetic tree so the regular span scanner can locate the
    // single focus and read its id (works for single-line blocks too).
    let mut wrapped = vec!["focus_tree = {".to_string()];
    wrapped.extend(lines.iter().cloned());
    wrapped.push("}".to_string());
    let spans = find_tree_spans(&wrapped)
        .into_iter()
        .flat_map(|tree| find_focus_spans(&wrapped, &tree))
        .collect::<Vec<_>>();
    if spans.len() != 1 {
        return Err(format!(
            "Expected exactly one focus block, found {}",
            spans.len()
        ));
    }
    match spans[0].id.as_deref() {
        Some(id) => Ok(id.to_string()),
        None => Err("Focus block has no `id = ...` field".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    const SAMPLE: &str = "focus_tree = {\n\tid = test_tree\n\tfocus = {\n\t\tid = FOO_a\n\t\ticon = GFX_a\n\t\tx = 0\n\t\ty = 0\n\t\tcost = 10\n\t\tprerequisite = { focus = FOO_b }\n\t\tcompletion_reward = { add_political_power = 25 } # keep me\n\t}\n\tfocus = {\n\t\tid = FOO_b\n\t\tx = 1\n\t\ty = 0\n\t\tcost = 5\n\t\tmutually_exclusive = { focus = FOO_c }\n\t}\n\tfocus = {\n\t\tid = FOO_c\n\t\tx = 2\n\t\ty = 0\n\t\tcost = 5\n\t}\n}\n";

    fn apply(text: &str, edit: &FocusEdit) -> Result<String, String> {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "modforge-focus-edit-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(root.join("common/national_focus")).unwrap();
        let file = root.join("common/national_focus/tree.txt");
        fs::write(&file, text).unwrap();
        apply_focus_edit(&root, "common/national_focus/tree.txt", edit)?;
        let result = fs::read_to_string(&file).unwrap();
        fs::remove_dir_all(&root).ok();
        Ok(result)
    }

    fn update(id: &str) -> FocusEdit {
        FocusEdit {
            id: id.into(),
            action: FocusAction::Update,
            x: None,
            y: None,
            cost: None,
            icon: None,
            prerequisite: None,
            mutually_exclusive: None,
            completion_reward: None,
        }
    }

    #[test]
    fn updates_scalar_fields_and_keeps_reward() {
        let mut edit = update("FOO_a");
        edit.x = Some(3);
        edit.y = Some(4);
        edit.cost = Some(15);
        edit.icon = Some("GFX_new_icon".into());
        let text = apply(SAMPLE, &edit).unwrap();
        assert!(text.contains("\t\tx = 3\n"));
        assert!(text.contains("\t\ty = 4\n"));
        assert!(text.contains("\t\tcost = 15\n"));
        assert!(text.contains("icon = GFX_new_icon"));
        assert!(text.contains("add_political_power = 25 } # keep me"));
        assert!(text.contains("prerequisite = { focus = FOO_b }"));
        pdx_core::Document::parse(&text).unwrap();
    }

    #[test]
    fn rewrites_prerequisite_block() {
        let mut edit = update("FOO_a");
        edit.prerequisite = Some(vec!["FOO_b".into(), "FOO_c".into()]);
        let text = apply(SAMPLE, &edit).unwrap();
        assert!(text.contains("focus = FOO_b"));
        assert!(text.contains("focus = FOO_c"));
        pdx_core::Document::parse(&text).unwrap();
    }

    #[test]
    fn clears_mutually_exclusive_block() {
        let mut edit = update("FOO_b");
        edit.mutually_exclusive = Some(vec![]);
        let text = apply(SAMPLE, &edit).unwrap();
        assert!(!text.contains("mutually_exclusive"));
        pdx_core::Document::parse(&text).unwrap();
    }

    #[test]
    fn adds_focus_before_tree_close() {
        let edit = FocusEdit {
            id: "FOO_d".into(),
            action: FocusAction::Add,
            x: Some(3),
            y: Some(1),
            cost: Some(8),
            icon: Some("GFX_d".into()),
            prerequisite: Some(vec!["FOO_a".into()]),
            mutually_exclusive: None,
            completion_reward: None,
        };
        let text = apply(SAMPLE, &edit).unwrap();
        assert!(text.contains("id = FOO_d"));
        assert!(text.contains("x = 3"));
        assert!(text.contains("prerequisite = {"));
        assert!(text.contains("focus = FOO_a"));
        assert!(text.trim_end().ends_with('}'));
        pdx_core::Document::parse(&text).unwrap();
    }

    #[test]
    fn deletes_focus_and_strips_references() {
        let edit = FocusEdit {
            id: "FOO_b".into(),
            action: FocusAction::Delete,
            x: None,
            y: None,
            cost: None,
            icon: None,
            prerequisite: None,
            mutually_exclusive: None,
            completion_reward: None,
        };
        let text = apply(SAMPLE, &edit).unwrap();
        assert!(!text.contains("id = FOO_b"));
        // FOO_a still references FOO_b -> must be stripped; empty block removed.
        assert!(!text.contains("prerequisite = { focus = FOO_b }"));
        // FOO_c's mutually_exclusive pointed at FOO_b? No: FOO_b had mutex -> FOO_c.
        // Deleting FOO_b removes its own block; FOO_a's prereq on FOO_b is cleaned.
        assert!(text.contains("id = FOO_a"));
        assert!(text.contains("id = FOO_c"));
        pdx_core::Document::parse(&text).unwrap();
    }

    #[test]
    fn rejects_duplicate_and_bad_ids() {
        let mut edit = update("NOPE");
        edit.action = FocusAction::Add;
        assert!(apply(SAMPLE, &edit).is_ok());
        edit.id = "FOO_a".into();
        assert!(apply(SAMPLE, &edit).is_err());
        edit.id = "1bad".into();
        assert!(apply(SAMPLE, &edit).is_err());
    }

    fn with_file(text: &str, f: impl FnOnce(&Path)) {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "modforge-focus-block-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(root.join("common/national_focus")).unwrap();
        fs::write(root.join("common/national_focus/tree.txt"), text).unwrap();
        f(&root);
        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn reads_focus_block_source() {
        with_file(SAMPLE, |root| {
            let block = focus_block_text(root, "common/national_focus/tree.txt", "FOO_a").unwrap();
            assert!(block.starts_with("\tfocus = {"));
            assert!(block.contains("id = FOO_a"));
            assert!(block.contains("# keep me"));
            assert!(block.trim_end().ends_with('}'));
        });
    }

    #[test]
    fn replaces_focus_block_and_keeps_rest() {
        with_file(SAMPLE, |root| {
            let edited = "\tfocus = {\n\t\tid = FOO_b\n\t\tx = 1\n\t\ty = 0\n\t\tcost = 42\n\t\tmutually_exclusive = { focus = FOO_c }\n\t\t# edited\n\t}";
            apply_focus_block_edit(root, "common/national_focus/tree.txt", "FOO_b", edited)
                .unwrap();
            let file = root.join("common/national_focus/tree.txt");
            let text = fs::read_to_string(&file).unwrap();
            assert!(text.contains("cost = 42"));
            assert!(text.contains("# edited"));
            assert!(text.contains("id = FOO_a"));
            assert!(text.contains("id = FOO_c"));
            pdx_core::Document::parse(&text).unwrap();
        });
    }

    #[test]
    fn rejects_block_with_wrong_id_and_bad_braces() {
        with_file(SAMPLE, |root| {
            let rel = "common/national_focus/tree.txt";
            let good = "\tfocus = {\n\t\tid = FOO_a\n\t\tx = 0\n\t\ty = 0\n\t\tcost = 10\n\t}";
            assert!(apply_focus_block_edit(root, rel, "FOO_a", good).is_ok());
            let renamed = good.replace("FOO_a", "FOO_zzz");
            assert!(apply_focus_block_edit(root, rel, "FOO_a", &renamed).is_err());
            let unbalanced = "\tfocus = {\n\t\tid = FOO_a\n\t";
            assert!(apply_focus_block_edit(root, rel, "FOO_a", unbalanced).is_err());
            let junk = "id = FOO_a\n";
            assert!(apply_focus_block_edit(root, rel, "FOO_a", junk).is_err());
        });
    }

    #[test]
    fn rewrites_completion_reward() {
        let mut edit = update("FOO_a");
        edit.completion_reward = Some(vec![
            RewardLine {
                key: "add_political_power".into(),
                op: Some("=".into()),
                value: "50".into(),
            },
            RewardLine {
                key: "999".into(),
                op: None,
                value: "{ add_building_construction = { type = industrial_complex level = 1 } }"
                    .into(),
            },
        ]);
        let text = apply(SAMPLE, &edit).unwrap();
        assert!(text.contains("add_political_power = 50"));
        assert!(text.contains("999 = { add_building_construction"));
        assert!(!text.contains("add_political_power = 25"));
        pdx_core::Document::parse(&text).unwrap();
    }

    #[test]
    fn clears_completion_reward_and_rejects_bad_values() {
        let mut edit = update("FOO_a");
        edit.completion_reward = Some(vec![]);
        let text = apply(SAMPLE, &edit).unwrap();
        assert!(!text.contains("completion_reward"));
        pdx_core::Document::parse(&text).unwrap();

        let mut bad = update("FOO_a");
        bad.completion_reward = Some(vec![RewardLine {
            key: "add_political_power".into(),
            op: None,
            value: "{ unbalanced".into(),
        }]);
        assert!(apply(SAMPLE, &bad).is_err());
    }

    #[test]
    fn inserts_focus_block_before_tree_close() {
        with_file(SAMPLE, |root| {
            let block = "focus = {\n\tid = FOO_d\n\tx = 3\n\ty = 1\n\tcost = 8\n}";
            insert_focus_block(root, "common/national_focus/tree.txt", block).unwrap();
            let text = fs::read_to_string(root.join("common/national_focus/tree.txt")).unwrap();
            assert!(text.contains("id = FOO_d"));
            assert!(text.contains("x = 3"));
            assert!(text.trim_end().ends_with('}'));
            pdx_core::Document::parse(&text).unwrap();

            // Duplicate id is rejected.
            assert!(insert_focus_block(root, "common/national_focus/tree.txt", block).is_err());
            // Multi-focus content is rejected.
            let two = "focus = {\n\tid = FOO_e\n}\nfocus = {\n\tid = FOO_f\n}";
            assert!(insert_focus_block(root, "common/national_focus/tree.txt", two).is_err());
        });
    }

    #[test]
    fn rejects_missing_file() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "modforge-focus-missing-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&root).unwrap();
        let err =
            apply_focus_edit(&root, "common/national_focus/nope.txt", &update("X")).unwrap_err();
        assert!(err.contains("not found"));
        let _ = fs::remove_dir_all(root);
        let _ = PathBuf::new();
    }
}
