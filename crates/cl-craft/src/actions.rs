//! The assistant's actions. The model names an action and its targets; this
//! module checks them, rehearses the result and turns them into editor commands.
use crate::package::{cell_at, column_name};
use crate::{Result, Surface};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

const MAX_ITEMS: usize = 20_000;

#[derive(Clone, Debug, PartialEq)]
enum Place {
    /// Block path inside a Word body, and the paragraph's length in the editor.
    Word(Vec<u32>, usize),
    /// Repeated page furniture. Text replacement reaches it; other actions do not.
    Fixed,
    Cell {
        sheet: String,
        row: u32,
        col: u32,
    },
    Shape {
        slide: usize,
        id: u64,
        cell: Option<(usize, usize)>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub id: String,
    pub kind: String,
    pub text: String,
    style: String,
    /// What a formula cell shows. Its text is the formula itself.
    result: Shown,
    place: Place,
}

/// A calculated value. It follows from the cells, and TODAY() changes it
/// overnight, so it never makes two parts different.
#[derive(Clone, Debug, Default)]
struct Shown(String);
impl PartialEq for Shown {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Item {
    /// The text as a reader needs it: a formula comes with its result.
    pub fn reading(&self) -> String {
        if self.result.0.is_empty() {
            self.text.clone()
        } else {
            format!("{} ({})", self.result.0, self.text)
        }
    }
    /// What a formula cell shows, or else the text.
    pub fn shows(&self) -> &str {
        if self.result.0.is_empty() {
            &self.text
        } else {
            &self.result.0
        }
    }
    /// False when the paragraph also holds a field, picture or tracked deletion
    /// that replacing its text would destroy.
    pub fn plain(&self) -> bool {
        !matches!(&self.place, Place::Word(_, len) if *len != self.text.len())
    }
    pub fn fixed(&self) -> bool {
        self.place == Place::Fixed
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Action {
    pub action: String,
    /// The target's opening words, as the model read them. Checked, then unused.
    pub quote: Option<String>,
    pub targets: Vec<String>,
    pub find: Option<String>,
    pub replace: Option<String>,
    pub title: Option<String>,
    pub text: Option<String>,
    pub values: Option<Vec<Vec<Value>>>,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub underline: Option<bool>,
    pub size: Option<f64>,
    /// "larger" or "smaller", from whatever size the text has now.
    pub resize: Option<String>,
    pub font: Option<String>,
    pub color: Option<String>,
    pub align: Option<String>,
    pub style: Option<String>,
    pub rtl: Option<bool>,
    /// Bytes of the one target this action may touch. Set from the person's
    /// selection, never by the model.
    #[serde(skip)]
    pub span: Option<(usize, usize)>,
}

pub fn action_names(ext: &str) -> &'static [&'static str] {
    match ext {
        "docx" => &[
            "replace_text",
            "rewrite",
            "insert_after",
            "delete_part",
            "format_text",
            "format_paragraph",
            "set_direction",
        ],
        "xlsx" => &[
            "replace_text",
            "set_cells",
            "delete_part",
            "format_text",
            "format_paragraph",
            "set_direction",
        ],
        _ => &[
            "replace_text",
            "rewrite",
            "insert_after",
            "delete_part",
            "format_text",
            "format_paragraph",
            "set_direction",
        ],
    }
}

fn cell_text(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        Value::Number(n) => match n.as_f64() {
            Some(f) if f.fract() == 0.0 && f.abs() < 1e15 => format!("{f:.0}"),
            _ => n.to_string(),
        },
        other => other.to_string(),
    }
}

fn quoted(sheet: &str) -> String {
    format!("'{}'", sheet.replace('\'', "''"))
}

// ---------------------------------------------------------------- reading

pub fn outline(surface: &mut dyn Surface, ext: &str) -> Result<Vec<Item>> {
    let items = match ext {
        "docx" => word_outline(surface)?,
        "xlsx" => sheet_outline(surface)?,
        "pptx" => slide_outline(surface)?,
        _ => return Err("Unsupported document".into()),
    };
    if items.len() > MAX_ITEMS {
        return Err("This file is too large for the assistant. Edit it by hand.".into());
    }
    Ok(items)
}

/// Follow a style to the built-in heading it is based on. Localised and custom
/// styles keep that link even when their own names say nothing.
fn heading_styles(styles: &Value) -> BTreeMap<String, &'static str> {
    let rows: BTreeMap<&str, (&str, Option<&str>)> = styles
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| {
            Some((
                s["id"].as_str()?,
                (
                    s["name"].as_str().unwrap_or_default(),
                    s["basedOn"].as_str(),
                ),
            ))
        })
        .collect();
    let mut kinds = BTreeMap::new();
    for id in rows.keys() {
        let mut at = Some(*id);
        for _ in 0..12 {
            let Some((key, (name, parent))) = at.and_then(|k| rows.get_key_value(k)) else {
                break;
            };
            let kind = [*key, *name].iter().find_map(|n| {
                let n = n.to_lowercase().replace(' ', "");
                let level = n.strip_prefix("heading");
                if level.is_some_and(|l| l.chars().all(|c| c.is_ascii_digit())) {
                    Some("heading")
                } else {
                    (n == "title").then_some("title")
                }
            });
            if let Some(kind) = kind {
                kinds.insert((*id).to_string(), kind);
                break;
            }
            at = *parent;
        }
    }
    kinds
}

/// Many office files fake their headings with bold text or numbering. The
/// user sees every match before anything changes.
fn looks_like_heading(block: &Value, text: &str) -> bool {
    let trimmed = text.trim();
    let count = trimmed.chars().count();
    if !(2..=90).contains(&count) || trimmed.ends_with(['.', ';', ',', '،', '؛']) {
        return false;
    }
    let bold: usize = block["runs"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|r| r["props"]["bold"] == true)
        .filter_map(|r| Some(r["end"].as_u64()?.saturating_sub(r["start"].as_u64()?)))
        .sum::<u64>() as usize;
    let letters: Vec<char> = trimmed.chars().filter(|c| c.is_alphabetic()).collect();
    let capitals = letters.len() > 3 && letters.iter().all(|c| c.is_uppercase());
    let first = trimmed.split_whitespace().next().unwrap_or_default();
    let numbered = count <= 60
        && !trimmed.contains(':')
        && first.ends_with('.')
        && first
            .trim_end_matches('.')
            .split('.')
            .all(|p| !p.is_empty() && p.len() <= 2 && p.chars().all(|c| c.is_numeric()));
    let labelled = count <= 60
        && ["article", "clause", "section", "المادة", "البند"]
            .contains(&first.to_lowercase().as_str());
    bold * 10 >= text.len() * 9 || capitals || numbered || labelled
}

fn word_outline(surface: &mut dyn Surface) -> Result<Vec<Item>> {
    let styles = surface.exec("styles.list", json!({}))?;
    let kinds = heading_styles(&styles);
    let doc = surface.request("document.inspect", json!({}))?;
    let mut items = Vec::new();
    let mut number = 0;
    let mut add = |kind: &str, text: String, style: &str, place: Place| {
        number += 1;
        items.push(Item {
            id: format!("p{number}"),
            kind: kind.into(),
            text,
            style: style.into(),
            result: Shown::default(),
            place,
        });
    };
    for block in doc["blocks"]
        .as_array()
        .ok_or("Cannot read this document")?
    {
        let index = u32::try_from(block["index"].as_u64().ok_or("Cannot read this document")?)?;
        if let Some(rows) = block["cells"].as_array() {
            for (r, row) in (0_u32..).zip(rows) {
                for (c, cell) in (0_u32..).zip(row.as_array().into_iter().flatten()) {
                    for (k, line) in (0_u32..).zip(cell.as_str().unwrap_or_default().split('\n')) {
                        let place = Place::Word(vec![index, r, c, k], line.len());
                        add("cell", line.into(), "", place);
                    }
                }
            }
            continue;
        }
        let Some(text) = block["text"].as_str() else {
            continue;
        };
        let len = usize::try_from(block["len"].as_u64().unwrap_or_default())?;
        let mut visible = text.to_string();
        if len == text.len() {
            // Text struck out by a tracked change is still stored. Hide it.
            for run in block["runs"].as_array().into_iter().flatten().rev() {
                if !run["props"]["del"].is_null()
                    && let (Some(a), Some(b)) = (run["start"].as_u64(), run["end"].as_u64())
                    && let (Ok(a), Ok(b)) = (usize::try_from(a), usize::try_from(b))
                    && visible.is_char_boundary(a)
                    && visible.is_char_boundary(b)
                {
                    visible.replace_range(a..b, "");
                }
            }
        }
        let style = block["style"].as_str().unwrap_or_default();
        let level = block["props"]["outlineLevel"].as_u64();
        let kind = if text.trim().is_empty() {
            "blank"
        } else if level.is_some_and(|l| l < 9) {
            "heading"
        } else if let Some(kind) = kinds.get(style) {
            kind
        } else if looks_like_heading(block, text) {
            "heading"
        } else {
            "paragraph"
        };
        add(kind, visible, style, Place::Word(vec![index], len));
    }
    let mut fixed = 0;
    for part in doc["parts"].as_array().into_iter().flatten() {
        for line in part["text"].as_str().unwrap_or_default().split('\n') {
            if !line.trim().is_empty() {
                fixed += 1;
                let kind = part["kind"].as_str().unwrap_or("header");
                items.push(Item {
                    id: format!("{kind}{fixed}"),
                    kind: kind.into(),
                    text: line.into(),
                    style: String::new(),
                    result: Shown::default(),
                    place: Place::Fixed,
                });
            }
        }
    }
    Ok(items)
}

fn sheet_outline(surface: &mut dyn Surface) -> Result<Vec<Item>> {
    let book = surface.request("document.inspect", json!({}))?;
    let mut items = Vec::new();
    for sheet in book["sheets"]
        .as_array()
        .ok_or("Cannot read this workbook")?
    {
        let name = sheet["name"].as_str().ok_or("Cannot read this workbook")?;
        if sheet["cells"].as_u64().unwrap_or_default() > MAX_ITEMS as u64 {
            return Err("This workbook is too large for the assistant. Edit it by hand.".into());
        }
        let data = surface.exec("sheet.read", json!({"sheet":name,"formulas":true}))?;
        let Some(range) = data["range"].as_str() else {
            continue;
        };
        let results = surface.exec("sheet.read", json!({"sheet":name,"range":range}))?;
        let (top, left) =
            cell_at(range.split(':').next().unwrap_or_default()).ok_or("Unexpected cell range")?;
        for (r, row) in (top..).zip(data["values"].as_array().into_iter().flatten()) {
            for (c, value) in (left..).zip(row.as_array().into_iter().flatten()) {
                let text = cell_text(value);
                if text.is_empty() {
                    continue;
                }
                let mut item = cell_item(name, r, c, text);
                if item.kind == "formula" {
                    let at = (r - top) as usize;
                    item.result = Shown(cell_text(&results["values"][at][(c - left) as usize]));
                }
                items.push(item);
            }
        }
    }
    Ok(items)
}

fn cell_item(sheet: &str, row: u32, col: u32, text: String) -> Item {
    Item {
        id: format!("{sheet}!{}{}", column_name(col), row + 1),
        kind: if text.starts_with('=') {
            "formula"
        } else if text.parse::<f64>().is_ok() {
            "number"
        } else {
            "text"
        }
        .into(),
        text,
        style: String::new(),
        result: Shown::default(),
        place: Place::Cell {
            sheet: sheet.into(),
            row,
            col,
        },
    }
}

fn slide_outline(surface: &mut dyn Surface) -> Result<Vec<Item>> {
    let deck = surface.request("document.inspect", json!({}))?;
    let count = deck["slides"].as_array().map_or(0, Vec::len);
    let mut items = Vec::new();
    for slide in 0..count {
        let page = surface.exec("slide.inspect", json!({"index":slide}))?;
        for shape in page["shapes"].as_array().into_iter().flatten() {
            let Some(id) = shape["id"].as_u64() else {
                continue;
            };
            let mut add = |suffix: String, kind: &str, text: &str, cell| {
                items.push(Item {
                    id: format!("s{}.{id}{suffix}", slide + 1),
                    kind: kind.into(),
                    text: text.into(),
                    style: String::new(),
                    result: Shown::default(),
                    place: Place::Shape { slide, id, cell },
                });
            };
            if let Some(rows) = shape["table"]["cells"].as_array() {
                for (r, row) in rows.iter().enumerate() {
                    for (c, cell) in row.as_array().into_iter().flatten().enumerate() {
                        let text = cell.as_str().unwrap_or_default();
                        add(format!(".{r}.{c}"), "cell", text, Some((r, c)));
                    }
                }
            } else if let Some(text) = shape["text"].as_str() {
                let title = matches!(
                    shape["placeholder"].as_str(),
                    Some("title" | "ctrTitle" | "centerTitle")
                );
                let kind = if text.trim().is_empty() {
                    "blank"
                } else if title {
                    "title"
                } else {
                    "text"
                };
                add(String::new(), kind, text, None);
            }
        }
    }
    Ok(items)
}

// ---------------------------------------------------------------- rehearsal

/// A spreadsheet range: sheet name, then either cells or whole rows.
#[derive(Clone, Debug, PartialEq)]
struct Range {
    sheet: String,
    from: (u32, u32),
    to: (u32, u32),
    rows: bool,
}

impl Range {
    fn holds(&self, item: &Item) -> bool {
        matches!(&item.place, Place::Cell { sheet, row, col }
            if *sheet == self.sheet
                && (self.from.0..=self.to.0).contains(row)
                && (self.rows || (self.from.1..=self.to.1).contains(col)))
    }
    fn covers(&self, other: &Self) -> bool {
        self.sheet == other.sheet
            && self.from.0 <= other.from.0
            && self.to.0 >= other.to.0
            && (self.rows
                || (!other.rows && self.from.1 <= other.from.1 && self.to.1 >= other.to.1))
    }
    fn local(&self) -> String {
        if self.rows {
            return format!("{}:{}", self.from.0 + 1, self.to.0 + 1);
        }
        format!(
            "{}{}:{}{}",
            column_name(self.from.1),
            self.from.0 + 1,
            column_name(self.to.1),
            self.to.0 + 1
        )
    }
    fn full(&self) -> String {
        format!("{}!{}", quoted(&self.sheet), self.local())
    }
}

fn sheet_ranges(items: &[Item], sheets: &[String], targets: &[String]) -> Result<Vec<Range>> {
    let used = |name: &str| -> Option<Range> {
        let cells: Vec<(u32, u32)> = items
            .iter()
            .filter_map(|i| match &i.place {
                Place::Cell { sheet, row, col } if sheet == name => Some((*row, *col)),
                _ => None,
            })
            .collect();
        Some(Range {
            sheet: name.into(),
            from: (
                cells.iter().map(|c| c.0).min()?,
                cells.iter().map(|c| c.1).min()?,
            ),
            to: (
                cells.iter().map(|c| c.0).max()?,
                cells.iter().map(|c| c.1).max()?,
            ),
            rows: false,
        })
    };
    let mut ranges = Vec::new();
    for target in targets {
        if target == "all" || target == "headings" {
            for name in sheets {
                if let Some(mut range) = used(name) {
                    if target == "headings" {
                        range.to.0 = range.from.0;
                    }
                    ranges.push(range);
                }
            }
            continue;
        }
        let (sheet, cells) = match target.rsplit_once('!') {
            Some((s, c)) => (s.trim_matches('\'').replace("''", "'"), c),
            None => (
                sheets.first().ok_or("This workbook has no sheets")?.clone(),
                target.as_str(),
            ),
        };
        if !sheets.contains(&sheet) {
            return Err(format!(
                "There is no sheet named {sheet}. The sheets are {}",
                sheets.join(", ")
            )
            .into());
        }
        let clean = cells.replace('$', "");
        let (a, b) = clean.split_once(':').unwrap_or((&clean, &clean));
        let bad = || format!("{target} is not a cell range");
        let range = if let (Ok(a), Ok(b)) = (a.parse::<u32>(), b.parse::<u32>()) {
            let (a, b) = (a.min(b), a.max(b));
            Range {
                sheet,
                from: (a.checked_sub(1).ok_or_else(bad)?, 0),
                to: (b - 1, 0),
                rows: true,
            }
        } else if a.chars().chain(b.chars()).all(|c| c.is_ascii_alphabetic()) && !a.is_empty() {
            // Whole columns: limit them to the rows in use.
            let used = used(&sheet).ok_or("That sheet is empty")?;
            let a = cell_at(&format!("{a}1")).ok_or_else(bad)?.1;
            let b = cell_at(&format!("{b}1")).ok_or_else(bad)?.1;
            Range {
                sheet,
                from: (used.from.0, a.min(b)),
                to: (used.to.0, a.max(b)),
                rows: false,
            }
        } else {
            let a = cell_at(a).ok_or_else(bad)?;
            let b = cell_at(b).ok_or_else(bad)?;
            Range {
                sheet,
                from: (a.0.min(b.0), a.1.min(b.1)),
                to: (a.0.max(b.0), a.1.max(b.1)),
                rows: false,
            }
        };
        ranges.push(range);
    }
    if ranges.is_empty() {
        return Err("Name the cells to change".into());
    }
    Ok(ranges)
}

fn slide_number(target: &str) -> Option<usize> {
    target
        .strip_prefix('s')?
        .parse::<usize>()
        .ok()?
        .checked_sub(1)
}

/// Item positions named by the targets of a Word or slide action.
fn select(items: &[Item], targets: &[String]) -> Result<Vec<usize>> {
    let mut picked = BTreeSet::new();
    for target in targets {
        let before = picked.len();
        let mut add = |test: &dyn Fn(&Item) -> bool| {
            picked.extend((0..items.len()).filter(|i| !items[*i].fixed() && test(&items[*i])));
        };
        match target.as_str() {
            "all" => add(&|i| i.kind != "blank"),
            "headings" => {
                // A document whose only heading is its title still has one.
                let any = items.iter().any(|i| i.kind == "heading");
                add(&|i| i.kind == if any { "heading" } else { "title" });
            }
            id => {
                let slide = slide_number(id);
                add(&|i| {
                    i.id == id
                        || matches!(i.place, Place::Shape { slide: s, .. } if Some(s) == slide)
                });
            }
        }
        if picked.len() == before && !items.iter().any(|i| i.id == *target) {
            return Err(match target.as_str() {
                "headings" => "No headings were found in this document".to_string(),
                _ => format!("There is no part called {target}"),
            }
            .into());
        }
    }
    if picked.is_empty() {
        return Err(if targets.is_empty() {
            "Name the parts to change"
        } else {
            "Headers and footers only support replace_text"
        }
        .into());
    }
    Ok(picked.into_iter().collect())
}

fn required<'a>(value: &'a Option<String>, name: &str) -> Result<&'a str> {
    value
        .as_deref()
        .filter(|s| !s.is_empty() && s.len() <= 20_000 && !s.contains(['\0', '\r']))
        .ok_or_else(|| format!("Missing {name}").into())
}

fn short(text: &str) -> String {
    let line = text.replace('\n', " / ");
    if line.chars().count() <= 160 {
        return line;
    }
    format!("{}…", line.chars().take(160).collect::<String>())
}

fn quote_list(items: &[Item], picked: &[usize]) -> String {
    let mut out = String::new();
    for i in picked.iter().take(12) {
        out.push_str(&format!("\n• {}", short(&items[*i].text)));
    }
    if picked.len() > 12 {
        out.push_str(&format!("\n• and {} more", picked.len() - 12));
    }
    out
}

fn format_words(action: &Action) -> Result<String> {
    let mut words = Vec::new();
    for (value, on, off) in [
        (action.bold, "bold", "not bold"),
        (action.italic, "italic", "not italic"),
        (action.underline, "underlined", "not underlined"),
    ] {
        if let Some(value) = value {
            words.push(if value { on } else { off }.to_string());
        }
    }
    if let Some(size) = action.size {
        if !(6.0..=96.0).contains(&size) {
            return Err("Choose a text size from 6 to 96 points".into());
        }
        words.push(format!("{size} point"));
    }
    if let Some(resize) = &action.resize {
        if !["larger", "smaller"].contains(&resize.as_str()) {
            return Err("Choose larger or smaller".into());
        }
        words.push(resize.clone());
    }
    if let Some(font) = &action.font {
        if font.is_empty() || font.len() > 80 || font.contains(['\n', '\0']) {
            return Err("Choose a font by name".into());
        }
        words.push(format!("font {font}"));
    }
    if let Some(color) = &action.color {
        let hex = color.trim_start_matches('#');
        if hex.len() != 6 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err("Give the colour as a hex value such as C00000".into());
        }
        words.push(format!("colour #{}", hex.to_uppercase()));
    }
    if words.is_empty() {
        return Err("Say what formatting to apply".into());
    }
    Ok(words.join(", "))
}

const ALIGNMENTS: [&str; 4] = ["left", "center", "right", "justify"];
const STYLES: [&str; 4] = ["normal", "heading1", "heading2", "heading3"];

pub struct Rehearsal {
    /// What the document should contain afterwards.
    pub items: Vec<Item>,
    /// Plain-language changes for the person to approve.
    pub description: String,
    pub deletes: bool,
}

/// Work out the result without touching the file.
pub fn rehearse(
    ext: &str,
    items: &[Item],
    sheets: &[String],
    actions: &[Action],
) -> Result<Rehearsal> {
    if actions.is_empty() || actions.len() > 100 {
        return Err("Return between 1 and 100 actions".into());
    }
    let mut state = items.to_vec();
    let mut lines = Vec::new();
    let mut todo = ordered(ext, items, actions)?;
    for at in 0..todo.len() {
        lines.push(advance(ext, &mut state, sheets, &mut todo, at)?);
    }
    Ok(Rehearsal {
        items: state,
        description: lines.join("\n\n"),
        deletes: actions.iter().any(|a| a.action == "delete_part"),
    })
}

/// Run one step on the rehearsed state. When it changes the length of selected
/// text, later actions on the same selection follow.
fn advance(
    ext: &str,
    items: &mut Vec<Item>,
    sheets: &[String],
    todo: &mut [Action],
    at: usize,
) -> Result<String> {
    let len = |items: &[Item], id: &str| items.iter().find(|i| i.id == id).map(|i| i.text.len());
    let target = todo[at].targets.first().cloned().unwrap_or_default();
    let before = len(items, &target);
    let line = step(ext, items, sheets, &todo[at])?;
    if todo[at].span.is_some()
        && let (Some(before), Some(after)) = (before, len(items, &target))
    {
        for later in todo[at + 1..]
            .iter_mut()
            .filter(|a| a.targets.first() == Some(&target))
        {
            if let Some((_, end)) = &mut later.span {
                *end = (*end + after).saturating_sub(before);
            }
        }
    }
    Ok(line)
}

/// The text an action may touch: all of its target, or the selected part.
fn reach<'a>(item: &'a Item, action: &Action) -> Result<(&'a str, usize)> {
    let Some((a, b)) = action.span else {
        return Ok((&item.text, 0));
    };
    let text = item
        .text
        .get(a..b)
        .ok_or("The selection moved. Select the text again")?;
    Ok((text, a))
}

/// Swap the reachable text for `with` and return the whole new text.
fn spliced(item: &Item, action: &Action, with: &str) -> Result<String> {
    let (part, at) = reach(item, action)?;
    let mut text = item.text.clone();
    text.replace_range(at..at + part.len(), with);
    Ok(text)
}

fn structural(action: &Action) -> bool {
    matches!(action.action.as_str(), "insert_after" | "delete_part")
}

/// The editor reaches headers and footers only by replacing everywhere. Allow
/// that when it changes nothing in the body that was not asked for.
fn reach_furniture(items: &[Item], action: &mut Action) -> Result<()> {
    let named = |i: &Item| action.targets.contains(&i.id);
    if !items.iter().any(|i| i.fixed() && named(i)) {
        return Ok(());
    }
    let find = required(&action.find, "find")?;
    if !items.iter().any(|i| i.fixed() && i.text.contains(find)) {
        return Err(format!("“{}” does not appear there exactly", short(find)).into());
    }
    if items
        .iter()
        .any(|i| !i.fixed() && !named(i) && i.text.contains(find))
    {
        return Err("That text is also in the body, and a header or footer can only be changed together with it. Replace a longer phrase, or edit it by hand".into());
    }
    action.targets.clear();
    Ok(())
}

/// Actions that move later parts run last and from the bottom up, so every
/// target still means what it meant when the model read the file.
fn ordered(ext: &str, items: &[Item], actions: &[Action]) -> Result<Vec<Action>> {
    let mut first = Vec::new();
    let mut last = Vec::new();
    for action in actions {
        if !action_names(ext).contains(&action.action.as_str()) {
            return Err(format!("{} is not available for this file", action.action).into());
        }
        if !structural(action) {
            let mut action = action.clone();
            if ext == "docx" && action.action == "replace_text" {
                reach_furniture(items, &mut action)?;
            }
            first.push(action);
            continue;
        }
        if ext == "xlsx" {
            last.push((0, action.clone()));
            continue;
        }
        let mut seen = BTreeSet::new();
        for target in &action.targets {
            let picked = select(items, std::slice::from_ref(target))?;
            if slide_number(target).is_some() {
                let position = *picked.last().ok_or("Name the parts to change")?;
                last.push((
                    position,
                    Action {
                        targets: vec![target.clone()],
                        ..action.clone()
                    },
                ));
                continue;
            }
            for i in picked {
                if seen.insert(i) {
                    let targets = vec![items[i].id.clone()];
                    last.push((
                        i,
                        Action {
                            targets,
                            ..action.clone()
                        },
                    ));
                }
            }
        }
        if action.targets.is_empty() {
            return Err("Name the parts to change".into());
        }
    }
    // Equal positions keep the model's order once reversed twice.
    last.reverse();
    last.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
    first.extend(last.into_iter().map(|(_, a)| a));
    Ok(first)
}

fn step(ext: &str, items: &mut Vec<Item>, sheets: &[String], action: &Action) -> Result<String> {
    let sheet_file = ext == "xlsx";
    match action.action.as_str() {
        "replace_text" => {
            let find = required(&action.find, "find")?;
            let replace = action.replace.as_deref().ok_or("Missing replace")?;
            if find == replace
                || find.contains('\n')
                || replace.contains(['\n', '\r', '\0'])
                || replace.len() > 2000
            {
                return Err("Give two different single-line values".into());
            }
            let everywhere = action.targets.is_empty() || action.targets == ["all"];
            let picked: Vec<usize> = if everywhere {
                (0..items.len()).collect()
            } else if sheet_file {
                let ranges = sheet_ranges(items, sheets, &action.targets)?;
                (0..items.len())
                    .filter(|i| ranges.iter().any(|r| r.holds(&items[*i])))
                    .collect()
            } else {
                select(items, &action.targets)?
            };
            let mut hits = Vec::new();
            for i in picked {
                if reach(&items[i], action)?.0.contains(find) {
                    hits.push(i);
                }
            }
            if hits.is_empty() {
                return Err(format!("“{}” does not appear there exactly", short(find)).into());
            }
            if !everywhere && hits.iter().any(|i| !items[*i].plain()) {
                return Err("That paragraph holds a field or picture. Edit it by hand.".into());
            }
            let mut total = 0;
            for i in &hits {
                let part = reach(&items[*i], action)?.0;
                total += part.matches(find).count();
                let text = spliced(&items[*i], action, &part.replace(find, replace))?;
                set_text(&mut items[*i], text);
            }
            Ok(format!(
                "Replace “{find}” with “{replace}” in {total} place{}.{}",
                if total == 1 { "" } else { "s" },
                quote_list(items, &hits)
            ))
        }
        "rewrite" => {
            let text = required(&action.text, "text")?;
            let picked = select(items, &action.targets)?;
            let [i] = picked[..] else {
                return Err("Rewrite one part per action".into());
            };
            if ext == "docx" && text.contains('\n') {
                return Err("A paragraph is one line. Use insert_after for new paragraphs".into());
            }
            if !items[i].plain() {
                return Err(
                    "That paragraph holds a field, picture or tracked change. Edit it by hand."
                        .into(),
                );
            }
            let line = format!(
                "Rewrite {}:\n− {}\n+ {}",
                if action.span.is_some() {
                    "the selection"
                } else {
                    &items[i].id
                },
                short(reach(&items[i], action)?.0),
                short(text)
            );
            let text = spliced(&items[i], action, text)?;
            set_text(&mut items[i], text);
            Ok(line)
        }
        "insert_after" => {
            let target = action
                .targets
                .first()
                .ok_or("Name the part to insert after")?;
            let picked = select(items, std::slice::from_ref(target))?;
            let i = *picked.last().ok_or("Name the part to insert after")?;
            if let Place::Shape { slide, .. } = items[i].place {
                let title = required(&action.title, "title")?.to_string();
                let body = action.text.clone().unwrap_or_default();
                let at = items
                    .iter()
                    .rposition(|x| matches!(x.place, Place::Shape { slide: s, .. } if s == slide))
                    .ok_or("Slide not found")?;
                for item in &mut items[at + 1..] {
                    if let Place::Shape { slide, .. } = &mut item.place {
                        *slide += 1;
                    }
                }
                for (k, text) in [title.clone(), body.clone()].into_iter().enumerate() {
                    items.insert(
                        at + 1 + k,
                        Item {
                            id: format!("new{k}"),
                            kind: "text".into(),
                            text,
                            style: String::new(),
                            result: Shown::default(),
                            place: Place::Shape {
                                slide: slide + 1,
                                id: 0,
                                cell: None,
                            },
                        },
                    );
                }
                return Ok(format!(
                    "Add a slide after slide {}:\n+ {}\n+ {}",
                    slide + 1,
                    short(&title),
                    short(&body)
                ));
            }
            let text = required(&action.text, "text")?;
            let Place::Word(path, _) = items[i].place.clone() else {
                return Err("Nothing can be inserted there".into());
            };
            let [block] = path[..] else {
                return Err("Choose a paragraph outside the table".into());
            };
            let new: Vec<&str> = text.split('\n').filter(|l| !l.trim().is_empty()).collect();
            let shift = u32::try_from(new.len())?;
            for item in items.iter_mut() {
                if let Place::Word(path, _) = &mut item.place
                    && path[0] > block
                {
                    path[0] += shift;
                }
            }
            for (k, line) in (1_u32..).zip(&new) {
                items.insert(
                    i + k as usize,
                    Item {
                        id: format!("{target}+{k}"),
                        kind: "paragraph".into(),
                        text: (*line).into(),
                        style: String::new(),
                        result: Shown::default(),
                        place: Place::Word(vec![block + k], line.len()),
                    },
                );
            }
            Ok(format!(
                "Add after “{}”:{}",
                short(&items[i].text),
                new.iter()
                    .map(|l| format!("\n+ {}", short(l)))
                    .collect::<String>()
            ))
        }
        "delete_part" if sheet_file => {
            let ranges = sheet_ranges(items, sheets, &action.targets)?;
            let mut lines = Vec::new();
            for range in &ranges {
                let hits: Vec<usize> = (0..items.len())
                    .filter(|i| range.holds(&items[*i]))
                    .collect();
                lines.push(format!(
                    "{} {} on {} ({} filled cells){}",
                    if range.rows { "Delete rows" } else { "Clear" },
                    range.local(),
                    range.sheet,
                    hits.len(),
                    quote_list(items, &hits)
                ));
            }
            items.retain(|i| !ranges.iter().any(|r| r.holds(i)));
            Ok(lines.join("\n"))
        }
        "delete_part" => {
            let picked = select(items, &action.targets)?;
            let i = picked[0];
            let slide = action.targets.first().and_then(|t| slide_number(t));
            if let Place::Shape { cell: Some(_), .. } = items[i].place
                && slide.is_none()
            {
                return Err("Delete the whole table by hand, or rewrite its cells".into());
            }
            let line = match slide {
                Some(n) => format!("Delete slide {}:{}", n + 1, quote_list(items, &picked)),
                None => format!("Delete “{}”", short(&items[i].text)),
            };
            match items[i].place.clone() {
                Place::Word(path, _) => {
                    let [block] = path[..] else {
                        return Err("Table cells can be rewritten but not deleted".into());
                    };
                    if alone(items, i) {
                        set_text(&mut items[i], String::new());
                        items[i].kind = "blank".into();
                        return Ok(line);
                    }
                    items.remove(i);
                    for item in items.iter_mut() {
                        if let Place::Word(path, _) = &mut item.place
                            && path[0] > block
                        {
                            path[0] -= 1;
                        }
                    }
                }
                Place::Shape { slide: at, id, .. } => {
                    items.retain(|x| {
                        !matches!(x.place, Place::Shape { slide: s, id: n, .. }
                            if s == at && (slide.is_some() || n == id))
                    });
                    if slide.is_some() {
                        for item in items.iter_mut() {
                            if let Place::Shape { slide, .. } = &mut item.place
                                && *slide > at
                            {
                                *slide -= 1;
                            }
                        }
                    }
                }
                _ => return Err("That part cannot be deleted".into()),
            }
            Ok(line)
        }
        "set_cells" => {
            let values = action.values.as_ref().ok_or("Missing values")?;
            let ranges = sheet_ranges(items, sheets, &action.targets)?;
            let [range] = &ranges[..] else {
                return Err("Fill one range per action".into());
            };
            let cells: usize = values.iter().map(Vec::len).sum();
            if range.rows
                || cells == 0
                || cells > 5000
                || values
                    .iter()
                    .flatten()
                    .any(|v| v.is_object() || v.is_array())
            {
                return Err("Give up to 5,000 plain cell values".into());
            }
            let mut lines = Vec::new();
            for (r, row) in (range.from.0..).zip(values) {
                for (c, value) in (range.from.1..).zip(row) {
                    let new = cell_item(&range.sheet, r, c, cell_text(value));
                    let old = items.iter().position(|i| i.id == new.id);
                    let was = old.map_or("empty", |i| items[i].text.as_str());
                    if was != new.text {
                        lines.push(format!(
                            "\n• {}: {} → {}",
                            new.id,
                            short(was),
                            short(&new.text)
                        ));
                    }
                    match old {
                        Some(i) if new.text.is_empty() => {
                            items.remove(i);
                        }
                        Some(i) => items[i] = new,
                        None if new.text.is_empty() => {}
                        None => items.push(new),
                    }
                }
            }
            if lines.is_empty() {
                return Err("Those cells already hold these values".into());
            }
            let cells = lines.len();
            let more = lines.len().saturating_sub(12);
            lines.truncate(12);
            if more > 0 {
                lines.push(format!("\n• and {more} more"));
            }
            Ok(format!(
                "Fill {cells} cell{}:{}",
                if cells == 1 { "" } else { "s" },
                lines.concat()
            ))
        }
        "format_text" | "format_paragraph" | "set_direction" => {
            let words = match action.action.as_str() {
                "format_text" => format_words(action)?,
                "set_direction" => if action.rtl.ok_or("Missing rtl")? {
                    "right to left"
                } else {
                    "left to right"
                }
                .to_string(),
                _ => {
                    let mut words = Vec::new();
                    if let Some(align) = &action.align {
                        if !ALIGNMENTS.contains(&align.as_str())
                            || (sheet_file && align == "justify")
                        {
                            return Err("Choose left, center, right or justify".into());
                        }
                        words.push(format!("aligned {align}"));
                    }
                    if let Some(style) = &action.style {
                        if ext != "docx" || !STYLES.contains(&style.as_str()) {
                            return Err("Choose normal, heading1, heading2 or heading3".into());
                        }
                        words.push(format!("style {style}"));
                    }
                    if words.is_empty() {
                        return Err("Say what paragraph formatting to apply".into());
                    }
                    words.join(", ")
                }
            };
            if sheet_file {
                let ranges = sheet_ranges(items, sheets, &action.targets)?;
                let list: Vec<_> = ranges.iter().map(Range::full).collect();
                return Ok(format!("Make {} {words}.", list.join(", ")));
            }
            let picked = select(items, &action.targets)?;
            if action.span.is_some() {
                let part = reach(&items[picked[0]], action)?.0;
                return Ok(format!("Make the selection {words}:\n• {}", short(part)));
            }
            Ok(format!(
                "Make {} part{} {words}:{}",
                picked.len(),
                if picked.len() == 1 { "" } else { "s" },
                quote_list(items, &picked)
            ))
        }
        _ => Err("Unknown action".into()),
    }
}

/// Word needs a paragraph after a table, so one with no neighbour to join is
/// emptied instead of removed.
fn alone(items: &[Item], i: usize) -> bool {
    let paragraph = |k: Option<usize>| {
        k.and_then(|k| items.get(k))
            .is_some_and(|x| matches!(&x.place, Place::Word(path, _) if path.len() == 1))
    };
    !paragraph(i.checked_sub(1)) && !paragraph(Some(i + 1))
}

fn set_text(item: &mut Item, text: String) {
    if let Place::Word(_, len) = &mut item.place {
        *len = (*len + text.len()).saturating_sub(item.text.len());
    }
    item.text = text;
}

// ---------------------------------------------------------------- selection

/// What the person marked in the editor before asking. Nothing outside it may
/// change.
pub struct Selected {
    /// Parts by id, with the marked bytes when only some of the text is.
    parts: Vec<(String, Option<(usize, usize)>)>,
    /// Marked cells of a workbook.
    ranges: Vec<Range>,
}

/// Read the selection the editor reported. It is checked against the file, so
/// a stale one is refused instead of landing somewhere else.
pub fn selected(ext: &str, items: &[Item], sheets: &[String], raw: &Value) -> Result<Selected> {
    let mut found = Selected {
        parts: Vec::new(),
        ranges: Vec::new(),
    };
    match ext {
        "docx" => {
            let end = |name: &str| -> Result<(Vec<u32>, usize)> {
                let pos = &raw[name];
                if pos["story"] != "body" {
                    return Err("Select text in the body of the document. Headers and footers can be changed without a selection.".into());
                }
                let path = serde_json::from_value(pos["path"].clone())?;
                Ok((
                    path,
                    usize::try_from(pos["off"].as_u64().ok_or("Select the text again")?)?,
                ))
            };
            let (mut a, mut b) = (end("anchor")?, end("focus")?);
            if b < a {
                std::mem::swap(&mut a, &mut b);
            }
            for item in items {
                let Place::Word(path, len) = &item.place else {
                    continue;
                };
                if *path < a.0 || *path > b.0 || item.kind == "blank" {
                    continue;
                }
                let from = if *path == a.0 { a.1 } else { 0 };
                let to = if *path == b.0 { b.1 } else { *len };
                if from >= to {
                    continue;
                }
                let whole = from == 0 && to >= *len;
                if !whole && (!item.plain() || item.text.get(from..to).is_none()) {
                    return Err("That paragraph holds a field, picture or tracked change. Select all of it.".into());
                }
                found
                    .parts
                    .push((item.id.clone(), (!whole).then_some((from, to))));
            }
        }
        "xlsx" => {
            let sheet = raw["sheet"].as_str().ok_or("Select the cells again")?;
            let list: Vec<String> = raw["range"]
                .as_str()
                .ok_or("Select the cells again")?
                .split([',', ' '])
                .filter(|r| !r.is_empty())
                .map(|r| format!("{sheet}!{r}"))
                .collect();
            found.ranges = sheet_ranges(items, sheets, &list)?;
            for item in items {
                if found.ranges.iter().any(|r| r.holds(item)) {
                    found.parts.push((item.id.clone(), None));
                }
            }
        }
        _ => {
            let on = usize::try_from(raw["slide"].as_u64().ok_or("Select the text again")?)?;
            let text = &raw["text"];
            for item in items {
                let Place::Shape { slide, id, cell } = item.place else {
                    continue;
                };
                if slide != on {
                    continue;
                }
                if text.is_object() {
                    let here = cell.map(|(r, c)| json!([r, c])).unwrap_or(Value::Null);
                    if text["shape"] != id || text["cell"] != here || text["notes"] == true {
                        continue;
                    }
                    let ends = (
                        slide_byte(&item.text, &text["anchor"]),
                        slide_byte(&item.text, &text["caret"]),
                    );
                    let (Some(a), Some(b)) = ends else {
                        return Err("Select the text again".into());
                    };
                    let (a, b) = (a.min(b), a.max(b));
                    let whole = a == 0 && b == item.text.len();
                    found
                        .parts
                        .push((item.id.clone(), (!whole).then_some((a, b))));
                } else if raw["shapes"]
                    .as_array()
                    .is_some_and(|l| l.iter().any(|s| *s == id))
                {
                    found.parts.push((item.id.clone(), None));
                }
            }
        }
    }
    if found.parts.is_empty() && found.ranges.is_empty() {
        return Err("Nothing with text is selected. Select it again, or remove the selection from the chat.".into());
    }
    Ok(found)
}

impl Selected {
    /// True when nothing is left outside, as after Select All.
    pub fn everything(&self, items: &[Item]) -> bool {
        items
            .iter()
            .filter(|i| i.kind != "blank" && !i.fixed())
            .all(|i| self.parts.contains(&(i.id.clone(), None)))
    }

    /// The marked parts, cut to the marked text, for the model to read.
    pub fn items(&self, items: &[Item]) -> Vec<Item> {
        self.parts
            .iter()
            .filter_map(|(id, span)| {
                let mut item = items.iter().find(|i| i.id == *id)?.clone();
                if let Some((a, b)) = span {
                    let text = item.text.get(*a..*b)?.to_string();
                    set_text(&mut item, text);
                }
                Some(item)
            })
            .collect()
    }

    /// Hold actions to the selection, and refuse any that reach outside it.
    pub fn limit(
        &self,
        items: &[Item],
        sheets: &[String],
        actions: Vec<Action>,
    ) -> Result<Vec<Action>> {
        const OUTSIDE: &str = "That change reaches outside the selected text. Remove the selection to change the whole file";
        let mut out = Vec::new();
        for mut action in actions {
            let everything = action.targets.is_empty()
                || action
                    .targets
                    .iter()
                    .any(|t| matches!(t.as_str(), "all" | "selection"));
            if !self.ranges.is_empty() {
                if everything {
                    action.targets = self.ranges.iter().map(Range::full).collect();
                }
                for mut range in sheet_ranges(items, sheets, &action.targets)? {
                    if let Some(values) = action
                        .values
                        .as_ref()
                        .filter(|_| action.action == "set_cells")
                    {
                        let wide = values.iter().map(Vec::len).max().unwrap_or(1).max(1);
                        range.to.0 = range.from.0 + u32::try_from(values.len().max(1))? - 1;
                        range.to.1 = range.from.1 + u32::try_from(wide)? - 1;
                    }
                    if !self.ranges.iter().any(|r| r.covers(&range)) {
                        return Err(OUTSIDE.into());
                    }
                }
                out.push(action);
                continue;
            }
            let wanted: BTreeSet<&str> = if everything {
                self.parts.iter().map(|(id, _)| id.as_str()).collect()
            } else {
                select(items, &action.targets)?
                    .into_iter()
                    .map(|i| items[i].id.as_str())
                    .collect()
            };
            if wanted
                .iter()
                .any(|id| !self.parts.iter().any(|(p, _)| p == id))
            {
                return Err(OUTSIDE.into());
            }
            let whole = matches!(
                action.action.as_str(),
                "format_paragraph" | "set_direction" | "insert_after"
            );
            let picked = |cut: bool| -> Vec<&(String, Option<(usize, usize)>)> {
                self.parts
                    .iter()
                    .filter(|(id, span)| {
                        wanted.contains(id.as_str()) && (span.is_some() && !whole) == cut
                    })
                    .collect()
            };
            let targets: Vec<String> = picked(false).iter().map(|(id, _)| id.clone()).collect();
            if !targets.is_empty() {
                out.push(Action {
                    targets,
                    ..action.clone()
                });
            }
            for (id, span) in picked(true) {
                let mut part = Action {
                    targets: vec![id.clone()],
                    span: *span,
                    ..action.clone()
                };
                if part.action == "delete_part" {
                    // Part of a paragraph goes; the paragraph stays.
                    let item = items
                        .iter()
                        .find(|i| i.id == *id)
                        .ok_or("Select the text again")?;
                    part.find = Some(reach(item, &part)?.0.to_string());
                    part.replace = Some(String::new());
                    part.action = "replace_text".into();
                }
                out.push(part);
            }
        }
        Ok(out)
    }
}

// ---------------------------------------------------------------- editing

fn word_range(surface: &mut dyn Surface, from: (&[u32], usize), to: (&[u32], usize)) -> Result<()> {
    let at = |(path, off): (&[u32], usize)| json!({"story":"body","path":path,"off":off});
    surface.exec("select.range", json!({"anchor":at(from),"focus":at(to)}))?;
    Ok(())
}

/// Carry out rehearsed actions. `stop` is checked before every action.
pub fn apply(
    surface: &mut dyn Surface,
    ext: &str,
    items: &[Item],
    sheets: &[String],
    actions: &[Action],
    tracked: bool,
    stop: &dyn Fn() -> bool,
) -> Result<()> {
    let mut state = items.to_vec();
    let showing = if ext == "pptx" {
        Some(slides_now(surface)?)
    } else {
        None
    };
    let correct = if ext == "docx" {
        // Typed text must arrive exactly as approved.
        let was = surface.exec("tools.autocorrect", json!({}))?["enabled"] == true;
        surface.exec("tools.autocorrect", json!({"enabled":false}))?;
        was
    } else {
        false
    };
    let result = (|| -> Result<()> {
        let mut todo = ordered(ext, items, actions)?;
        for at in 0..todo.len() {
            if stop() {
                return Err("Stopped. The previous version is unchanged.".into());
            }
            match ext {
                "docx" => word_step(surface, &state, &todo[at], tracked)?,
                "xlsx" => sheet_step(surface, &state, sheets, &todo[at])?,
                _ => slide_step(surface, &state, &todo[at])?,
            }
            advance(ext, &mut state, sheets, &mut todo, at)?;
        }
        Ok(())
    })();
    if correct {
        surface.exec("tools.autocorrect", json!({"enabled":true}))?;
    }
    if let Some((slides, at)) = showing {
        // Only the view moves, so a failure here must not undo a good edit.
        let _ = show_again(surface, &slides, at);
    }
    result
}

/// The id of every slide in order, and which one is showing.
fn slides_now(surface: &mut dyn Surface) -> Result<(Vec<u64>, usize)> {
    let deck = surface.request("document.inspect", json!({}))?;
    let slides = deck["slides"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| s["id"].as_u64())
        .collect();
    let at = deck["selection"]["slide"].as_u64().unwrap_or_default();
    Ok((slides, usize::try_from(at)?))
}

/// Formatting opens every slide it touches. Go back to the one the person was
/// on, or to the first new slide when there is one.
fn show_again(surface: &mut dyn Surface, before: &[u64], at: usize) -> Result<()> {
    let (slides, showing) = slides_now(surface)?;
    if slides.is_empty() {
        return Ok(());
    }
    let index = slides
        .iter()
        .position(|id| !before.contains(id))
        .or_else(|| slides.iter().position(|id| before.get(at) == Some(id)))
        .unwrap_or(at.min(slides.len() - 1));
    if index != showing {
        surface.exec("slide.go", json!({"index":index}))?;
    }
    Ok(())
}

fn word_step(
    surface: &mut dyn Surface,
    items: &[Item],
    action: &Action,
    tracked: bool,
) -> Result<()> {
    let place = |i: usize| -> Result<(Vec<u32>, usize)> {
        match &items[i].place {
            Place::Word(path, len) => Ok((path.clone(), *len)),
            _ => Err("Headers and footers only support text replacement".into()),
        }
    };
    match action.action.as_str() {
        "replace_text" => {
            let find = required(&action.find, "find")?;
            let with = action.replace.as_deref().unwrap_or_default();
            if action.targets.is_empty() || action.targets == ["all"] {
                let done = surface.exec(
                    "edit.replaceAll",
                    json!({"text":find,"with":with,"special":false,"matchCase":true}),
                )?;
                if done["replaced"].as_u64() == Some(0) {
                    return Err("The editor found nothing to replace".into());
                }
                return Ok(());
            }
            for i in select(items, &action.targets)? {
                let (path, _) = place(i)?;
                let (part, from) = reach(&items[i], action)?;
                let hits: Vec<usize> = part.match_indices(find).map(|(at, _)| from + at).collect();
                for at in hits.into_iter().rev() {
                    word_range(surface, (&path, at), (&path, at + find.len()))?;
                    if with.is_empty() {
                        surface.exec("text.delete", json!({}))?;
                    } else {
                        surface.exec("text.insert", json!({"text":with}))?;
                    }
                }
            }
        }
        "rewrite" => {
            let (path, len) = place(select(items, &action.targets)?[0])?;
            let (from, to) = action.span.unwrap_or((0, len));
            surface.exec("review.trackChanges", json!({"value":tracked}))?;
            word_range(surface, (&path, from), (&path, to))?;
            surface.exec(
                "text.insert",
                json!({"text":required(&action.text, "text")?}),
            )?;
            surface.exec("review.trackChanges", json!({"value":false}))?;
        }
        "insert_after" => {
            let (path, len) = place(*select(items, &action.targets)?.last().ok_or("No target")?)?;
            word_range(surface, (&path, len), (&path, len))?;
            for line in required(&action.text, "text")?.split('\n') {
                if !line.trim().is_empty() {
                    surface.exec("text.newParagraph", json!({}))?;
                    surface.exec("text.insert", json!({"text":line}))?;
                }
            }
        }
        "delete_part" => {
            let i = select(items, &action.targets)?[0];
            let (path, len) = place(i)?;
            let block = |k: Option<usize>| {
                k.and_then(|k| items.get(k))
                    .and_then(|item| match &item.place {
                        Place::Word(path, len) if path.len() == 1 => {
                            Some((path.clone(), *len, item.style.clone()))
                        }
                        _ => None,
                    })
            };
            if let Some((before, end, _)) = block(i.checked_sub(1)) {
                word_range(surface, (&before, end), (&path, len))?;
                surface.exec("text.delete", json!({}))?;
            } else if let Some((after, _, style)) = block(Some(i + 1)) {
                word_range(surface, (&path, 0), (&after, 0))?;
                surface.exec("text.delete", json!({}))?;
                if !style.is_empty() {
                    surface.exec("para.style", json!({"style":style}))?;
                }
            } else {
                word_range(surface, (&path, 0), (&path, len))?;
                surface.exec("text.delete", json!({}))?;
            }
        }
        name => {
            for i in select(items, &action.targets)? {
                let (path, len) = place(i)?;
                let (from, to) = action.span.unwrap_or((0, len));
                word_range(surface, (&path, from), (&path, to))?;
                match name {
                    "format_text" => {
                        let mut props = json!({});
                        for (key, value) in [("bold", action.bold), ("italic", action.italic)] {
                            if let Some(on) = value {
                                props[key] = json!(on);
                            }
                        }
                        if let Some(on) = action.underline {
                            props["underline"] = json!(if on { "single" } else { "none" });
                        }
                        if let Some(size) = action.size {
                            props["size"] = json!(size);
                        }
                        if let Some(font) = &action.font {
                            props["font"] = json!(font);
                        }
                        if let Some(color) = &action.color {
                            props["color"] = json!(color.trim_start_matches('#'));
                        }
                        if props.as_object().is_some_and(|p| !p.is_empty()) {
                            surface.exec("format.set", json!({"props":props}))?;
                        }
                        resize(
                            surface,
                            action,
                            ("format.growFont", "format.shrinkFont"),
                            &json!({}),
                        )?;
                    }
                    "format_paragraph" => {
                        if let Some(style) = &action.style {
                            surface.exec(&format!("para.{style}"), json!({}))?;
                        }
                        if let Some(align) = &action.align {
                            surface.exec("para.set", json!({"props":{"align":align}}))?;
                        }
                    }
                    _ => {
                        let command = if action.rtl == Some(true) {
                            "para.rtl"
                        } else {
                            "para.ltr"
                        };
                        surface.exec(command, json!({}))?;
                    }
                }
            }
        }
    }
    Ok(())
}

fn sheet_step(
    surface: &mut dyn Surface,
    items: &[Item],
    sheets: &[String],
    action: &Action,
) -> Result<()> {
    if action.action == "replace_text" {
        let find = required(&action.find, "find")?;
        let with = action.replace.as_deref().unwrap_or_default();
        if action.targets.is_empty() || action.targets == ["all"] {
            let done = surface.exec(
                "edit.replace",
                json!({"what":find,"with":with,"matchCase":true,"all":true,"within":"workbook"}),
            )?;
            if done["replaced"].as_u64() == Some(0) {
                return Err("The editor found nothing to replace".into());
            }
            return Ok(());
        }
        let ranges = sheet_ranges(items, sheets, &action.targets)?;
        for item in items {
            if let Place::Cell { sheet, row, col } = &item.place
                && item.text.contains(find)
                && ranges.iter().any(|r| r.holds(item))
            {
                let range = format!("{}!{}{}", quoted(sheet), column_name(*col), row + 1);
                let text = item.text.replace(find, with);
                surface.exec("range.setValues", json!({"range":range,"values":[[text]]}))?;
            }
        }
        return Ok(());
    }
    for range in sheet_ranges(items, sheets, &action.targets)? {
        let full = range.full();
        match action.action.as_str() {
            "set_cells" => {
                let start = Range {
                    to: range.from,
                    ..range.clone()
                }
                .full();
                let start = start.split(':').next().unwrap_or_default();
                surface.exec(
                    "range.setValues",
                    json!({"range":start,"values":action.values}),
                )?;
            }
            "delete_part" if range.rows => {
                surface.exec("sheet.activate", json!({"sheet":range.sheet}))?;
                surface.exec("home.deleteRows", json!({"rows":range.local()}))?;
            }
            "delete_part" => {
                surface.exec("edit.clearContents", json!({"range":full}))?;
            }
            "format_text" => {
                for (command, value) in [
                    ("home.bold", action.bold),
                    ("home.italic", action.italic),
                    ("home.underline", action.underline),
                ] {
                    if let Some(on) = value {
                        surface.exec(command, json!({"range":full,"on":on}))?;
                    }
                }
                if let Some(size) = action.size {
                    surface.exec("home.fontSize", json!({"range":full,"size":size}))?;
                }
                let commands = ("home.increaseFontSize", "home.decreaseFontSize");
                resize(surface, action, commands, &json!({"range":full}))?;
                if let Some(font) = &action.font {
                    surface.exec("home.fontName", json!({"range":full,"name":font}))?;
                }
                if let Some(color) = &action.color {
                    let color = format!("#{}", color.trim_start_matches('#'));
                    surface.exec("home.fontColor", json!({"range":full,"color":color}))?;
                }
            }
            "format_paragraph" => {
                let command = match action.align.as_deref() {
                    Some("center") => "home.alignCenter",
                    Some("right") => "home.alignRight",
                    _ => "home.alignLeft",
                };
                surface.exec(command, json!({"range":full}))?;
            }
            _ => {
                surface.exec("sheet.activate", json!({"sheet":range.sheet}))?;
                surface.exec("view.rightToLeft", json!({"on":action.rtl}))?;
            }
        }
    }
    Ok(())
}

/// Two steps of the editor's own size list: one is hard to notice.
fn resize(
    surface: &mut dyn Surface,
    action: &Action,
    (grow, shrink): (&str, &str),
    params: &Value,
) -> Result<()> {
    if let Some(way) = &action.resize {
        let command = if way == "larger" { grow } else { shrink };
        for _ in 0..2 {
            surface.exec(command, params.clone())?;
        }
    }
    Ok(())
}

/// DeckCraft counts paragraphs and characters, not bytes.
fn slide_place(text: &str, at: usize) -> [usize; 2] {
    let before = text.get(..at).unwrap_or(text);
    let line = before.rsplit('\n').next().unwrap_or_default();
    [before.matches('\n').count(), line.chars().count()]
}

fn slide_byte(text: &str, at: &Value) -> Option<usize> {
    let line = usize::try_from(at[0].as_u64()?).ok()?;
    let column = usize::try_from(at[1].as_u64()?).ok()?;
    let mut start = 0;
    for (i, row) in text.split('\n').enumerate() {
        if i == line {
            let inside = row.char_indices().nth(column).map_or(row.len(), |(b, _)| b);
            return Some(start + inside);
        }
        start += row.len() + 1;
    }
    None
}

fn slide_step(surface: &mut dyn Surface, items: &[Item], action: &Action) -> Result<()> {
    let set = |surface: &mut dyn Surface, item: &Item, text: &str| -> Result<()> {
        let Place::Shape { slide, id, cell } = item.place else {
            return Err("That part has no text".into());
        };
        let mut params = json!({"id":id,"slide":slide,"text":text});
        if let Some((r, c)) = cell {
            params["cell"] = json!([r, c]);
        }
        surface.exec("text.set", params)?;
        Ok(())
    };
    match action.action.as_str() {
        "replace_text" => {
            let find = required(&action.find, "find")?;
            let with = action.replace.as_deref().unwrap_or_default();
            if action.targets.is_empty() || action.targets == ["all"] {
                let done = surface.exec(
                    "text.replace",
                    json!({"text":find,"with":with,"matchCase":true}),
                )?;
                if done["replaced"].as_u64() == Some(0) {
                    return Err("The editor found nothing to replace".into());
                }
                return Ok(());
            }
            for i in select(items, &action.targets)? {
                let part = reach(&items[i], action)?.0;
                if part.contains(find) {
                    let text = spliced(&items[i], action, &part.replace(find, with))?;
                    set(surface, &items[i], &text)?;
                }
            }
        }
        "rewrite" => {
            let i = select(items, &action.targets)?[0];
            let text = spliced(&items[i], action, required(&action.text, "text")?)?;
            set(surface, &items[i], &text)?;
        }
        "insert_after" => {
            let i = *select(items, &action.targets)?.last().ok_or("No target")?;
            let Place::Shape { slide, .. } = items[i].place else {
                return Err("Slide not found".into());
            };
            surface.exec(
                "slide.new",
                json!({"layout":"titleAndContent","at":slide + 1,
                    "title":action.title,"body":action.text.clone().unwrap_or_default()}),
            )?;
        }
        "delete_part" => {
            if let Some(index) = action.targets.first().and_then(|t| slide_number(t)) {
                surface.exec("slide.delete", json!({"index":index}))?;
            } else if let Place::Shape { slide, id, .. } =
                items[select(items, &action.targets)?[0]].place
            {
                surface.exec("slide.go", json!({"index":slide}))?;
                surface.exec("edit.delete", json!({"ids":[id]}))?;
            }
        }
        name => {
            let mut slides: BTreeMap<usize, BTreeSet<u64>> = BTreeMap::new();
            for i in select(items, &action.targets)? {
                if let Place::Shape { slide, id, .. } = items[i].place {
                    slides.entry(slide).or_default().insert(id);
                }
            }
            for (slide, ids) in slides {
                surface.exec("slide.go", json!({"index":slide}))?;
                surface.exec("edit.select", json!({"ids":ids}))?;
                if let Some((from, to)) = action.span {
                    let item = &items[select(items, &action.targets)?[0]];
                    let Place::Shape { id, cell, .. } = item.place else {
                        return Err("That part has no text".into());
                    };
                    let mut params = json!({"id":id});
                    if let Some((r, c)) = cell {
                        params["cell"] = json!([r, c]);
                    }
                    surface.exec("text.edit", params)?;
                    surface.exec(
                        "text.select",
                        json!({"anchor":slide_place(&item.text, from),"caret":slide_place(&item.text, to)}),
                    )?;
                }
                match name {
                    "format_text" => {
                        for (command, value) in [
                            ("format.bold", action.bold),
                            ("format.italic", action.italic),
                            ("format.underline", action.underline),
                        ] {
                            if let Some(on) = value {
                                surface.exec(command, json!({"on":on}))?;
                            }
                        }
                        if let Some(size) = action.size {
                            surface.exec("format.size", json!({"size":size}))?;
                        }
                        resize(
                            surface,
                            action,
                            ("format.grow", "format.shrink"),
                            &json!({}),
                        )?;
                        if let Some(font) = &action.font {
                            surface.exec("format.font", json!({"family":font}))?;
                        }
                        if let Some(color) = &action.color {
                            let color = format!("#{}", color.trim_start_matches('#'));
                            surface.exec("format.color", json!({"color":color}))?;
                        }
                    }
                    "format_paragraph" => {
                        surface.exec("format.align", json!({"align":action.align}))?;
                    }
                    _ => {
                        surface.exec("format.rtl", json!({"on":action.rtl}))?;
                    }
                }
            }
        }
    }
    Ok(())
}

/// Right-to-left layout after a translation. Page headers stay as they are.
pub fn arabic_layout(surface: &mut dyn Surface, items: &[Item]) -> Result<()> {
    surface.exec("select.all", json!({}))?;
    surface.exec("para.rtl", json!({}))?;
    let mut tables = BTreeSet::new();
    for item in items {
        if let Place::Word(path, _) = &item.place
            && path.len() > 1
            && tables.insert(path[0])
        {
            word_range(surface, (path, 0), (path, 0))?;
            surface.exec("table.rtl", json!({"value":true}))?;
        }
    }
    Ok(())
}

/// Read the document back and compare it with the rehearsal.
pub fn verify(
    ext: &str,
    before: &[Item],
    expected: &[Item],
    actual: &[Item],
    rows_deleted: bool,
) -> Result<()> {
    let wrong = |id: &str| -> Result<()> {
        Err(format!("The result did not match the plan at {id}. Nothing was saved.").into())
    };
    if ext != "xlsx" {
        let texts = |items: &[Item]| -> Vec<(String, String)> {
            items
                .iter()
                .filter(|i| !i.text.trim().is_empty())
                .map(|i| (i.id.clone(), i.text.clone()))
                .collect()
        };
        let (expected, actual) = (texts(expected), texts(actual));
        for (a, b) in expected.iter().zip(&actual) {
            if a.1 != b.1 {
                return wrong(&a.0);
            }
        }
        if expected.len() != actual.len() {
            return wrong("the end of the file");
        }
        return Ok(());
    }
    // Deleting rows renumbers every formula below them; the caller compares
    // structure instead.
    if rows_deleted {
        return Ok(());
    }
    let map = |items: &[Item]| -> BTreeMap<String, String> {
        items
            .iter()
            .map(|i| (i.id.clone(), i.text.clone()))
            .collect()
    };
    let (before, expected, actual) = (map(before), map(expected), map(actual));
    for id in before.keys().chain(expected.keys()).chain(actual.keys()) {
        let (was, want, got) = (before.get(id), expected.get(id), actual.get(id));
        // A typed value may be stored as a date or number, so a changed cell
        // only has to be filled or empty as planned.
        let fine = if was == want {
            got == want
        } else {
            got.is_some() == want.is_some()
        };
        if !fine {
            return wrong(id);
        }
    }
    Ok(())
}

pub fn sheet_names(surface: &mut dyn Surface, ext: &str) -> Result<Vec<String>> {
    if ext != "xlsx" {
        return Ok(Vec::new());
    }
    let book = surface.request("document.inspect", json!({}))?;
    Ok(book["sheets"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| s["name"].as_str().map(String::from))
        .collect())
}

#[cfg(test)]
mod tests;
