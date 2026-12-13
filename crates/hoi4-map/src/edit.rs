//! Comment-preserving editing of state files (owner, controller, manpower, category).
//!
//! Edits are line based: existing values are replaced in place, new keys are
//! inserted before the closing brace, and unrelated formatting survives. A state
//! that only exists in the base game is copied into the mod on first save.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use hoi4_model::project_file::save_project_file;
use serde::{Deserialize, Serialize};

use crate::states::State;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BuildingEdit {
    pub name: String,
    pub level: u32,
    #[serde(default)]
    pub province: Option<u32>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VictoryPointEdit {
    pub province: u32,
    pub points: u32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResourceEdit {
    pub name: String,
    pub amount: u32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StateEdit {
    pub id: u32,
    #[serde(default)]
    pub owner: Option<String>,
    #[serde(default)]
    pub controller: Option<String>,
    #[serde(default)]
    pub manpower: Option<u64>,
    #[serde(default)]
    pub category: Option<String>,
    /// `Some` replaces the whole buildings block. Level 0 entries are removed.
    #[serde(default)]
    pub buildings: Option<Vec<BuildingEdit>>,
    /// `Some` replaces victory points. Written as vanilla pairs (`province points`).
    #[serde(default)]
    pub victory_points: Option<Vec<VictoryPointEdit>>,
    /// `Some` replaces the state `resources` block.
    #[serde(default)]
    pub resources: Option<Vec<ResourceEdit>>,
    /// `Some` replaces every `add_core_of` in history.
    #[serde(default)]
    pub cores: Option<Vec<String>>,
}

impl StateEdit {
    pub fn new(id: u32) -> Self {
        Self {
            id,
            owner: None,
            controller: None,
            manpower: None,
            category: None,
            buildings: None,
            victory_points: None,
            resources: None,
            cores: None,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveReport {
    pub saved_files: Vec<String>,
    pub backups: Vec<String>,
    pub warnings: Vec<String>,
}

pub fn save_state_edits(
    root: &Path,
    base_game: Option<&Path>,
    edits: &[StateEdit],
) -> Result<SaveReport, String> {
    let fallbacks = base_game.into_iter().collect::<Vec<_>>();
    save_state_edits_with_fallbacks(root, &fallbacks, edits)
}

pub fn save_state_edits_with_fallbacks(
    root: &Path,
    fallbacks: &[&Path],
    edits: &[StateEdit],
) -> Result<SaveReport, String> {
    let states = crate::states::load_states_with_fallbacks(root, fallbacks);
    let by_id: HashMap<u32, &State> = states.iter().map(|state| (state.id, state)).collect();

    let mut groups: BTreeMap<String, Vec<&StateEdit>> = BTreeMap::new();
    for edit in edits {
        let state = by_id
            .get(&edit.id)
            .ok_or_else(|| format!("State {} was not found", edit.id))?;
        let path = state
            .file_path
            .clone()
            .ok_or_else(|| format!("State {} has no source file", edit.id))?;
        groups.entry(path).or_default().push(edit);
    }

    let mut report = SaveReport::default();
    for (relative, file_edits) in groups {
        let file =
            hoi4_model::project_file::read_project_file_with_fallbacks(root, fallbacks, &relative)?;
        let original = file.content.clone();
        let mut content = original.clone();
        for edit in file_edits {
            let (next, _) = apply_state_edit(&content, edit)?;
            content = next;
        }
        if content == original {
            continue;
        }
        let outcome = save_project_file(root, &relative, &content, file.had_bom, &file.eol)?;
        report.saved_files.push(relative);
        if let Some(backup) = outcome.backup {
            report.backups.push(backup);
        }
    }
    Ok(report)
}

pub fn apply_state_edit(text: &str, edit: &StateEdit) -> Result<(String, bool), String> {
    if edit.owner.is_none()
        && edit.controller.is_none()
        && edit.manpower.is_none()
        && edit.category.is_none()
        && edit.buildings.is_none()
        && edit.victory_points.is_none()
        && edit.resources.is_none()
        && edit.cores.is_none()
    {
        return Ok((text.to_string(), false));
    }

    let mut lines: Vec<String> = text.split('\n').map(str::to_string).collect();
    if find_state_span(&lines, edit.id).is_none() {
        return Err(format!("State {} was not found in this file", edit.id));
    }

    if let Some(owner) = edit.owner.as_deref() {
        let owner = owner.trim();
        if !owner.is_empty() {
            validate_token(owner, "owner")?;
        }
        set_history_scalar(&mut lines, edit.id, "owner", owner)?;
    }
    if let Some(controller) = edit.controller.as_deref() {
        let controller = controller.trim();
        if !controller.is_empty() {
            validate_token(controller, "controller")?;
        }
        set_history_scalar(&mut lines, edit.id, "controller", controller)?;
    }
    if let Some(manpower) = edit.manpower {
        set_state_scalar(&mut lines, edit.id, "manpower", &manpower.to_string())?;
    }
    if let Some(category) = edit.category.as_deref() {
        let category = category.trim();
        if !category.is_empty() {
            validate_token(category, "state category")?;
        }
        set_state_scalar(&mut lines, edit.id, "state_category", category)?;
    }
    if let Some(buildings) = &edit.buildings {
        set_buildings(&mut lines, edit.id, buildings)?;
    }
    if let Some(points) = &edit.victory_points {
        set_victory_points(&mut lines, edit.id, points)?;
    }
    if let Some(cores) = &edit.cores {
        set_cores(&mut lines, edit.id, cores)?;
    }
    if let Some(resources) = &edit.resources {
        set_resources(&mut lines, edit.id, resources)?;
    }

    let result = lines.join("\n");
    let changed = result != text;
    Ok((result, changed))
}

fn set_buildings(
    lines: &mut Vec<String>,
    id: u32,
    buildings: &[BuildingEdit],
) -> Result<(), String> {
    let prepared = prepare_buildings(buildings)?;
    place_history_block(lines, id, "buildings", &|indent| {
        building_lines(indent, &prepared)
    })
}

fn set_victory_points(
    lines: &mut Vec<String>,
    id: u32,
    points: &[VictoryPointEdit],
) -> Result<(), String> {
    let mut seen = HashMap::<u32, u32>::new();
    let mut order = Vec::new();
    for point in points {
        if point.points == 0 {
            continue;
        }
        if !seen.contains_key(&point.province) {
            order.push(point.province);
        }
        seen.insert(point.province, point.points);
    }
    place_history_block(lines, id, "victory_points", &|indent| {
        let child = format!("{indent}\t");
        order
            .iter()
            .map(|province| format!("{child}{province} {}", seen[province]))
            .collect()
    })
}

fn set_cores(lines: &mut Vec<String>, id: u32, cores: &[String]) -> Result<(), String> {
    let mut unique = Vec::new();
    for core in cores {
        let core = core.trim();
        if core.is_empty() || unique.iter().any(|existing: &String| existing == core) {
            continue;
        }
        validate_token(core, "core")?;
        unique.push(core.to_string());
    }
    if unique.is_empty() {
        if find_state_span(lines, id)
            .and_then(|span| find_child_block(lines, span.open + 1, span.close, "history"))
            .is_none()
        {
            return Ok(());
        }
    } else {
        ensure_history_block(lines, id)?;
    }
    let history = history_span(lines, id)?;
    let mut depth = 0i32;
    let mut hits = Vec::new();
    for index in (history.open + 1)..history.close {
        let code = code_part(&lines[index]);
        if depth == 0 {
            if let Some((key, _)) = assignment(code) {
                if key == "add_core_of" {
                    hits.push(index);
                }
            }
        }
        depth += brace_delta(code);
    }
    for index in hits.iter().rev() {
        lines.remove(*index);
    }
    if unique.is_empty() {
        return Ok(());
    }
    let history = history_span(lines, id)?;
    let indent = child_indent(lines, &history);
    let close = history.close;
    for (offset, core) in unique.iter().enumerate() {
        lines.insert(close + offset, format!("{indent}add_core_of = {core}"));
    }
    Ok(())
}

fn set_resources(
    lines: &mut Vec<String>,
    id: u32,
    resources: &[ResourceEdit],
) -> Result<(), String> {
    let mut seen = HashMap::<String, u32>::new();
    let mut order = Vec::new();
    for resource in resources {
        let name = resource.name.trim();
        if name.is_empty() || resource.amount == 0 {
            continue;
        }
        validate_token(name, "resource")?;
        if !seen.contains_key(name) {
            order.push(name.to_string());
        }
        seen.insert(name.to_string(), resource.amount);
    }
    let state = find_state_span(lines, id).ok_or_else(|| format!("State {id} was not found"))?;
    place_block(lines, &state, "resources", &|indent| {
        let child = format!("{indent}\t");
        order
            .iter()
            .map(|name| format!("{child}{name} = {}", seen[name]))
            .collect()
    });
    Ok(())
}

fn prepare_buildings(buildings: &[BuildingEdit]) -> Result<Vec<BuildingEdit>, String> {
    let mut seen = HashMap::<(Option<u32>, String), usize>::new();
    let mut prepared: Vec<BuildingEdit> = Vec::new();
    for building in buildings {
        let name = building.name.trim();
        if name.is_empty() || building.level == 0 {
            continue;
        }
        validate_token(name, "building")?;
        let key = (building.province, name.to_string());
        if let Some(&index) = seen.get(&key) {
            prepared[index].level = building.level;
            continue;
        }
        seen.insert(key, prepared.len());
        prepared.push(BuildingEdit {
            name: name.to_string(),
            level: building.level,
            province: building.province,
        });
    }
    Ok(prepared)
}

fn building_lines(indent: &str, buildings: &[BuildingEdit]) -> Vec<String> {
    let child = format!("{indent}\t");
    let nested = format!("{child}\t");
    let mut lines = Vec::new();
    let mut provinces: Vec<u32> = Vec::new();
    for building in buildings {
        if let Some(province) = building.province {
            if !provinces.contains(&province) {
                provinces.push(province);
            }
        } else {
            lines.push(format!("{child}{} = {}", building.name, building.level));
        }
    }
    for province in provinces {
        lines.push(format!("{child}{province} = {{"));
        for building in buildings {
            if building.province == Some(province) {
                lines.push(format!("{nested}{} = {}", building.name, building.level));
            }
        }
        lines.push(format!("{child}}}"));
    }
    lines
}

fn place_history_block(
    lines: &mut Vec<String>,
    id: u32,
    key: &str,
    body_for: &dyn Fn(&str) -> Vec<String>,
) -> Result<(), String> {
    let probe = find_state_span(lines, id)
        .and_then(|span| find_child_block(lines, span.open + 1, span.close, "history"));
    let needs_body = probe
        .as_ref()
        .map(|span| !body_for(&span.indent).is_empty())
        .unwrap_or_else(|| !body_for("").is_empty());
    if probe.is_none() && !needs_body {
        return Ok(());
    }
    if probe.is_none() {
        ensure_history_block(lines, id)?;
    }
    let history = history_span(lines, id)?;
    place_block(lines, &history, key, body_for);
    Ok(())
}

fn history_span(lines: &[String], id: u32) -> Result<Span, String> {
    let state = find_state_span(lines, id).ok_or_else(|| format!("State {id} was not found"))?;
    find_child_block(lines, state.open + 1, state.close, "history")
        .ok_or_else(|| format!("State {id} has no history block"))
}

fn ensure_history_block(lines: &mut Vec<String>, id: u32) -> Result<(), String> {
    let state = find_state_span(lines, id).ok_or_else(|| format!("State {id} was not found"))?;
    if find_child_block(lines, state.open + 1, state.close, "history").is_some() {
        return Ok(());
    }
    let indent = child_indent(lines, &state);
    let close = state.close;
    lines.insert(close, format!("{indent}}}"));
    lines.insert(close, format!("{indent}history = {{"));
    Ok(())
}

fn place_block(
    lines: &mut Vec<String>,
    parent: &Span,
    key: &str,
    body_for: &dyn Fn(&str) -> Vec<String>,
) {
    if let Some(span) = find_child_block(lines, parent.open + 1, parent.close, key) {
        let body = body_for(&span.indent);
        if body.is_empty() {
            remove_block(lines, &span);
        } else {
            rewrite_block(lines, &span, &body);
        }
        return;
    }
    let indent = child_indent(lines, parent);
    let body = body_for(&indent);
    if body.is_empty() {
        return;
    }
    insert_block(lines, parent.close, &indent, key, &body);
}

fn insert_block(lines: &mut Vec<String>, before: usize, indent: &str, key: &str, body: &[String]) {
    let mut chunk = Vec::with_capacity(body.len() + 2);
    chunk.push(format!("{indent}{key} = {{"));
    chunk.extend(body.iter().cloned());
    chunk.push(format!("{indent}}}"));
    for (offset, line) in chunk.into_iter().enumerate() {
        lines.insert(before + offset, line);
    }
}

fn rewrite_block(lines: &mut Vec<String>, span: &Span, body: &[String]) {
    if span.open == span.close {
        let (_, comment) = split_comment(&lines[span.open]);
        let comment = comment.to_string();
        let indent = span.indent.clone();
        let key = assignment(code_part(&lines[span.open]))
            .map(|(key, _)| key.to_string())
            .unwrap_or_default();
        let suffix = if comment.is_empty() {
            String::new()
        } else {
            format!(" {comment}")
        };
        lines[span.open] = format!("{indent}{key} = {{");
        lines.insert(span.open + 1, format!("{indent}}}{suffix}"));
        for (offset, line) in body.iter().enumerate() {
            lines.insert(span.open + 1 + offset, line.clone());
        }
        return;
    }
    let start = span.open + 1;
    lines.drain(start..span.close);
    for (offset, line) in body.iter().enumerate() {
        lines.insert(start + offset, line.clone());
    }
}

fn remove_block(lines: &mut Vec<String>, span: &Span) {
    if span.open == span.close {
        lines.remove(span.open);
    } else {
        lines.drain(span.open..=span.close);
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

#[derive(Debug)]
struct Span {
    open: usize,
    close: usize,
    indent: String,
}

fn set_state_scalar(
    lines: &mut Vec<String>,
    id: u32,
    key: &str,
    value: &str,
) -> Result<(), String> {
    let span = find_state_span(lines, id).ok_or_else(|| format!("State {id} was not found"))?;
    let indent = child_indent(lines, &span);
    set_scalar_in_span(lines, &span, key, value, &indent);
    Ok(())
}

fn set_history_scalar(
    lines: &mut Vec<String>,
    id: u32,
    key: &str,
    value: &str,
) -> Result<(), String> {
    let state_span =
        find_state_span(lines, id).ok_or_else(|| format!("State {id} was not found"))?;
    match find_child_block(lines, state_span.open + 1, state_span.close, "history") {
        Some(history) => {
            let indent = child_indent(lines, &history);
            set_scalar_in_span(lines, &history, key, value, &indent);
        }
        None => {
            if value.is_empty() {
                return Ok(());
            }
            let indent = child_indent(lines, &state_span);
            let inner = format!("{indent}\t");
            let close = state_span.close;
            lines.insert(close, format!("{indent}}}"));
            lines.insert(close, format!("{inner}{key} = {value}"));
            lines.insert(close, format!("{indent}history = {{"));
        }
    }
    Ok(())
}

fn set_scalar_in_span(
    lines: &mut Vec<String>,
    span: &Span,
    key: &str,
    value: &str,
    child_indent: &str,
) {
    let existing = find_child_scalar(lines, span.open + 1, span.close, key);
    if value.is_empty() {
        if let Some(index) = existing {
            lines.remove(index);
        }
        return;
    }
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
            lines.insert(span.close, format!("{child_indent}{key} = {value}"));
        }
    }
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

fn find_state_span(lines: &[String], id: u32) -> Option<Span> {
    let mut depth = 0i32;
    let mut index = 0usize;
    while index < lines.len() {
        let code = code_part(&lines[index]);
        if depth == 0 {
            if let Some((key, rest)) = assignment(code) {
                if key == "state" && rest.contains('{') {
                    if let Some(close) = block_end(lines, index) {
                        if state_has_id(lines, index, close, id) {
                            return Some(Span {
                                open: index,
                                close,
                                indent: leading_ws(&lines[index]).to_string(),
                            });
                        }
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
    None
}

fn state_has_id(lines: &[String], open: usize, close: usize, id: u32) -> bool {
    if close <= open {
        let code = code_part(&lines[open]);
        return inline_id(code) == Some(id);
    }
    let target = id.to_string();
    let mut depth = 0i32;
    for line in lines.iter().take(close).skip(open + 1) {
        let code = code_part(line);
        if depth == 0 {
            if let Some((key, rest)) = assignment(code) {
                if key == "id" && rest.trim() == target {
                    return true;
                }
            }
        }
        depth += brace_delta(code);
    }
    false
}

fn inline_id(code: &str) -> Option<u32> {
    let start = code.find('{')?;
    let end = code.rfind('}')?;
    if end <= start {
        return None;
    }
    let body = &code[start + 1..end];
    let mut tokens = body.split_whitespace().peekable();
    while let Some(token) = tokens.next() {
        if token == "id" && tokens.peek() == Some(&"=") {
            tokens.next();
            let value = tokens.next()?;
            return value.trim().parse::<u32>().ok();
        }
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

fn block_end(lines: &[String], open: usize) -> Option<usize> {
    let mut depth = brace_delta(code_part(&lines[open]));
    if depth == 0 {
        return Some(open);
    }
    if depth < 0 {
        return None;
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
    let mut chars = code.char_indices().peekable();
    while let Some((index, ch)) = chars.next() {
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    const SAMPLE: &str = "state = {\n\tid = 1\n\tname = \"STATE_1\" # Corsica\n\tmanpower = 322900\n\tstate_category = town\n\thistory = {\n\t\towner = FRA\n\t\tcontroller = FRA\n\t\tbuildings = {\n\t\t\tinfrastructure = 4\n\t\t}\n\t}\n\tprovinces = { 1 2 3 }\n}\n";

    fn edit(owner: Option<&str>, manpower: Option<u64>, category: Option<&str>) -> StateEdit {
        StateEdit {
            owner: owner.map(str::to_string),
            manpower,
            category: category.map(str::to_string),
            ..StateEdit::new(1)
        }
    }

    #[test]
    fn replaces_values_and_keeps_comments() {
        let (text, changed) =
            apply_state_edit(SAMPLE, &edit(Some("GER"), Some(400000), Some("city"))).unwrap();
        assert!(changed);
        assert!(text.contains("\towner = GER\n"));
        assert!(!text.contains("owner = FRA"));
        assert!(text.contains("\tmanpower = 400000\n"));
        assert!(text.contains("\tstate_category = city\n"));
        assert!(text.contains("name = \"STATE_1\" # Corsica"));
        assert!(text.contains("infrastructure = 4"));
        assert_eq!(text.matches('{').count(), text.matches('}').count());
    }

    #[test]
    fn creates_history_block_when_missing() {
        let source = "state = {\n\tid = 7\n\tmanpower = 100\n\tprovinces = { 4 }\n}\n";
        let mut change = edit(Some("SOV"), None, None);
        change.id = 7;
        let (text, changed) = apply_state_edit(source, &change).unwrap();
        assert!(changed);
        assert!(text.contains("\thistory = {\n\t\towner = SOV\n\t}\n"));
        pdx_core::Document::parse(&text).unwrap();
    }

    #[test]
    fn removes_owner_line() {
        let mut change = edit(Some(""), None, None);
        change.id = 1;
        let (text, changed) = apply_state_edit(SAMPLE, &change).unwrap();
        assert!(changed);
        assert!(!text.contains("owner = FRA"));
        assert!(text.contains("controller = FRA"));
    }

    #[test]
    fn rejects_unknown_state() {
        let mut change = edit(Some("GER"), None, None);
        change.id = 999;
        let err = apply_state_edit(SAMPLE, &change).unwrap_err();
        assert!(err.contains("999"));
    }

    #[test]
    fn rejects_unsafe_tokens() {
        let change = edit(Some("GER\n}"), None, None);
        assert!(apply_state_edit(SAMPLE, &change).is_err());
    }

    fn temp_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "modforge-edit-{label}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn saves_base_state_into_mod_and_creates_backup_for_mod_file() {
        let dir = temp_dir("cow");
        let base = dir.join("base");
        let root = dir.join("mod");
        fs::create_dir_all(base.join("history/states")).unwrap();
        fs::create_dir_all(root.join("history/states")).unwrap();
        let state_text =
            "state = {\n\tid = 12\n\tmanpower = 10\n\thistory = {\n\t\towner = FRA\n\t}\n}\n";
        fs::write(base.join("history/states/12.txt"), state_text).unwrap();

        let edits = vec![StateEdit {
            id: 12,
            owner: Some("ITA".into()),
            controller: Some("ITA".into()),
            manpower: Some(20),
            category: Some("town".into()),
            ..StateEdit::new(12)
        }];
        let report = save_state_edits(&root, Some(&base), &edits).unwrap();
        assert_eq!(report.saved_files, vec!["history/states/12.txt"]);
        let written = fs::read_to_string(root.join("history/states/12.txt")).unwrap();
        assert!(written.contains("owner = ITA"));
        assert!(written.contains("manpower = 20"));
        assert!(written.contains("state_category = town"));
        assert!(written.contains("controller = ITA"));
        assert_eq!(
            fs::read_to_string(base.join("history/states/12.txt")).unwrap(),
            state_text
        );

        let again = save_state_edits(&root, Some(&base), &edits).unwrap();
        assert_eq!(again.saved_files.len(), 0, "no changes should skip saving");

        let edits2 = vec![StateEdit {
            owner: Some("GER".into()),
            ..StateEdit::new(12)
        }];
        let third = save_state_edits(&root, Some(&base), &edits2).unwrap();
        assert_eq!(third.saved_files.len(), 1);
        assert_eq!(third.backups.len(), 1);
        assert!(fs::read_to_string(third.backups[0].as_str())
            .unwrap()
            .contains("owner = ITA"));

        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn edits_buildings_points_resources_and_cores() {
        let source = "state = {\n\tid = 1\n\tname = \"STATE_1\" # keep\n\tmanpower = 10\n\tresources = {\n\t\tsteel = 2\n\t}\n\thistory = {\n\t\towner = FRA\n\t\tbuildings = {\n\t\t\tinfrastructure = 3\n\t\t\t10 = {\n\t\t\t\tnaval_base = 1\n\t\t\t}\n\t\t}\n\t\tvictory_points = { 10 5 }\n\t\tadd_core_of = FRA\n\t}\n\tprovinces = { 10 11 }\n}\n";
        let mut change = StateEdit::new(1);
        change.buildings = Some(vec![
            BuildingEdit {
                name: "infrastructure".into(),
                level: 5,
                province: None,
            },
            BuildingEdit {
                name: "naval_base".into(),
                level: 2,
                province: Some(10),
            },
            BuildingEdit {
                name: "bunker".into(),
                level: 1,
                province: Some(11),
            },
        ]);
        change.victory_points = Some(vec![VictoryPointEdit {
            province: 11,
            points: 15,
        }]);
        change.resources = Some(vec![ResourceEdit {
            name: "oil".into(),
            amount: 8,
        }]);
        change.cores = Some(vec!["GER".into(), "FRA".into()]);

        let (text, changed) = apply_state_edit(source, &change).unwrap();
        assert!(changed);
        assert!(text.contains("name = \"STATE_1\" # keep"));
        assert!(text.contains("owner = FRA"));
        assert!(text.contains("infrastructure = 5"));
        assert!(text.contains("naval_base = 2"));
        assert!(text.contains("bunker = 1"));
        assert!(text.contains("11 15"));
        assert!(!text.contains("10 5"));
        assert!(!text.contains("steel"));
        assert!(text.contains("oil = 8"));
        assert!(text.contains("add_core_of = GER"));
        assert!(text.contains("add_core_of = FRA"));
        assert!(!text.contains("add_core_of = FRA\n\t\tadd_core_of = FRA"));
        assert_eq!(text.matches('{').count(), text.matches('}').count());
        pdx_core::Document::parse(&text).unwrap();

        let mut cleared = StateEdit::new(1);
        cleared.buildings = Some(vec![]);
        cleared.victory_points = Some(vec![]);
        cleared.resources = Some(vec![]);
        cleared.cores = Some(vec![]);
        let (text, _) = apply_state_edit(&text, &cleared).unwrap();
        assert!(!text.contains("buildings"));
        assert!(!text.contains("victory_points"));
        assert!(!text.contains("resources"));
        assert!(!text.contains("add_core_of"));
        assert!(text.contains("owner = FRA"));
        pdx_core::Document::parse(&text).unwrap();
    }
}
