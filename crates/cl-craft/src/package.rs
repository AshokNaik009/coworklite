use crate::Result;
use roxmltree::{Document, Node, ParsingOptions};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{Cursor, Read};
use std::rc::Rc;
use zip::ZipArchive;

const MAX_TOTAL: u64 = 256 * 1024 * 1024;
const MAX_PART: u64 = 32 * 1024 * 1024;

#[cfg(test)]
mod tests;

#[derive(Default, Debug, PartialEq)]
struct Contents {
    text: Vec<String>,
    counts: BTreeMap<&'static str, usize>,
    cells: BTreeMap<String, Rc<str>>,
    formulas: BTreeMap<String, String>,
}

#[derive(Default, Debug, PartialEq)]
pub struct Snapshot {
    parts: BTreeMap<String, Contents>,
    images: Vec<[u8; 32]>,
    /// Link addresses, kept as inert text. Nothing here ever opens one.
    links: Vec<String>,
}

fn xml(data: &[u8]) -> Result<Document<'_>> {
    let options = ParsingOptions {
        nodes_limit: 500_000,
        ..Default::default()
    };
    Document::parse_with_options(std::str::from_utf8(data)?, options)
        .map_err(|_| "invalid or oversized XML part".into())
}

fn runs(node: Node<'_, '_>) -> String {
    node.descendants()
        .filter(|n| n.has_tag_name("t"))
        .filter_map(|n| n.text())
        .collect()
}

/// Column letters and row number to zero-based coordinates.
pub fn cell_at(address: &str) -> Option<(u32, u32)> {
    let split = address.find(|c: char| c.is_ascii_digit())?;
    let (letters, digits) = address.split_at(split);
    if letters.is_empty() || letters.len() > 3 {
        return None;
    }
    let col = letters.bytes().try_fold(0_u32, |n, b| {
        b.is_ascii_alphabetic()
            .then(|| n * 26 + u32::from(b.to_ascii_uppercase() - b'A') + 1)
    })?;
    let row = digits.parse::<u32>().ok()?.checked_sub(1)?;
    (col <= 16_384 && row < 1_048_576).then_some((row, col - 1))
}

pub fn column_name(mut col: u32) -> String {
    let mut name = String::new();
    loop {
        name.insert(0, char::from(b'A' + (col % 26) as u8));
        if col < 26 {
            return name;
        }
        col = col / 26 - 1;
    }
}

/// Excel stores a shared formula once. Expand it for another cell by moving
/// every relative reference; quoted sheet names and strings stay as they are.
fn shift_formula(formula: &str, rows: i64, cols: i64) -> String {
    let bytes = formula.as_bytes();
    let word = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'$') || b >= 0x80;
    let mut out = String::with_capacity(formula.len());
    let mut i = 0;
    while i < bytes.len() {
        let start = i;
        if matches!(bytes[i], b'"' | b'\'') {
            let quote = bytes[i];
            i += 1;
            while i < bytes.len() && bytes[i] != quote {
                i += 1;
            }
            i = (i + 1).min(bytes.len());
            out.push_str(&formula[start..i]);
        } else if word(bytes[i]) {
            while i < bytes.len() && word(bytes[i]) {
                i += 1;
            }
            let token = &formula[start..i];
            // A name followed by ( or ! is a function or a sheet, not a cell.
            let next = bytes.get(i).copied();
            match (next, shift_reference(token, rows, cols)) {
                (Some(b'(' | b'!' | b'['), _) | (_, None) => out.push_str(token),
                (_, Some(moved)) => out.push_str(&moved),
            }
        } else {
            i += 1;
            out.push_str(&formula[start..i]);
        }
    }
    out
}

fn shift_reference(token: &str, rows: i64, cols: i64) -> Option<String> {
    let fixed_col = token.starts_with('$');
    let rest = token.strip_prefix('$').unwrap_or(token);
    let split = rest.find(|c: char| !c.is_ascii_alphabetic())?;
    let (letters, tail) = rest.split_at(split);
    let fixed_row = tail.starts_with('$');
    let digits = tail.strip_prefix('$').unwrap_or(tail);
    if !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let (row, col) = cell_at(&format!("{letters}{digits}"))?;
    let row = if fixed_row { 0 } else { rows } + i64::from(row);
    let col = if fixed_col { 0 } else { cols } + i64::from(col);
    let (Ok(row), Ok(col)) = (u32::try_from(row), u32::try_from(col)) else {
        return Some("#REF!".into());
    };
    Some(format!(
        "{}{}{}{}",
        if fixed_col { "$" } else { "" },
        column_name(col),
        if fixed_row { "$" } else { "" },
        row + 1
    ))
}

fn inspect(doc: &Document<'_>, shared: &[Rc<str>]) -> Result<Contents> {
    let mut out = Contents::default();
    let mut groups: BTreeMap<&str, (u32, u32, &str)> = BTreeMap::new();
    for node in doc.descendants().filter(Node::is_element) {
        let kind = match node.tag_name().name() {
            "tbl" => "tables",
            "tr" | "row" => "rows",
            "tc" => "cells",
            "pic" | "imagedata" => "pictures",
            "sheet" => {
                out.text.push(
                    node.attribute("name")
                        .ok_or("sheet without name")?
                        .to_owned(),
                );
                "sheets"
            }
            "sldId" => "slides",
            "p" => {
                out.text.push(runs(node));
                continue;
            }
            "c" if doc.root_element().has_tag_name("worksheet") => {
                let addr = node.attribute("r").ok_or("cell without address")?;
                let value = node
                    .children()
                    .find(|n| n.has_tag_name("v"))
                    .and_then(|n| n.text())
                    .unwrap_or_default();
                if let Some(f) = node.children().find(|n| n.has_tag_name("f")) {
                    let group = f
                        .attribute("si")
                        .filter(|_| f.attribute("t") == Some("shared"));
                    let at = cell_at(addr).ok_or("invalid cell address")?;
                    let formula = match (f.text(), group) {
                        (Some(text), Some(id)) => {
                            groups.insert(id, (at.0, at.1, text));
                            text.to_owned()
                        }
                        (Some(text), None) => text.to_owned(),
                        (None, Some(id)) => {
                            let (row, col, text) = groups
                                .get(id)
                                .ok_or("shared formula without its first cell")?;
                            shift_formula(
                                text,
                                i64::from(at.0) - i64::from(*row),
                                i64::from(at.1) - i64::from(*col),
                            )
                        }
                        // A what-if data table holds results, not a formula of its own.
                        (None, None) => format!("[{}]", f.attribute("t").unwrap_or("empty")),
                    };
                    out.formulas.insert(addr.to_owned(), formula);
                } else {
                    let cell = match node.attribute("t") {
                        Some("s") => shared
                            .get(value.parse::<usize>()?)
                            .ok_or("bad shared string index")?
                            .clone(),
                        Some("inlineStr") => runs(node).into(),
                        _ => value.into(),
                    };
                    out.cells.insert(addr.to_owned(), cell);
                }
                "cells"
            }
            _ => continue,
        };
        *out.counts.entry(kind).or_default() += 1;
    }
    Ok(out)
}

pub fn snapshot(bytes: &[u8], main: &str) -> Result<Snapshot> {
    let mut zip =
        ZipArchive::new(Cursor::new(bytes)).map_err(|_| "invalid or protected Office package")?;
    if zip.len() > 4096 {
        return Err("too many Office parts".into());
    }
    let mut remaining = MAX_TOTAL;
    let mut parts = BTreeMap::new();
    let mut result = Snapshot::default();
    for index in 0..zip.len() {
        let file = zip
            .by_index(index)
            .map_err(|_| "unreadable or protected Office part")?;
        let name = file.name()?.into_owned();
        if file.enclosed_name().is_none()
            || file.is_symlink()
            || name.contains('\\')
            || name.split('/').any(|s| s == "..")
            || file.encrypted()
        {
            return Err("unsafe Office part".into());
        }
        let limit = remaining.min(MAX_PART);
        let size = file.size();
        if size > limit {
            return Err("Office package exceeds size limits".into());
        }
        let mut data = Vec::new();
        file.take(limit + 1).read_to_end(&mut data)?;
        if data.len() as u64 != size {
            return Err("invalid Office part size".into());
        }
        remaining -= size;
        let lower = name.to_ascii_lowercase();
        if lower.contains("vbaproject") || lower.contains("/activex/") {
            return Err("active content refused".into());
        }
        if lower.ends_with(".rels") {
            for rel in xml(&data)?
                .descendants()
                .filter(|n| n.has_tag_name("Relationship"))
            {
                let target = rel.attribute("Target").unwrap_or_default();
                let link = rel
                    .attribute("Type")
                    .is_some_and(|t| t.ends_with("/hyperlink"));
                let external = rel
                    .attribute("TargetMode")
                    .is_some_and(|m| m.eq_ignore_ascii_case("external"));
                if link {
                    if external {
                        result.links.push(target.to_owned());
                    }
                } else if rel
                    .attribute("Type")
                    .is_some_and(|t| t.ends_with("/attachedTemplate"))
                {
                    // Names the template Word used. The editors never read it.
                } else if external
                    || target.contains(':')
                    || target.starts_with("//")
                    || target.contains('\\')
                {
                    return Err("This file loads content from outside itself, such as a linked picture or workbook. Embed that content and try again.".into());
                }
            }
        } else if lower.ends_with(".xml") {
            if parts.insert(name, data).is_some() {
                return Err("duplicate Office part".into());
            }
        } else if lower.contains("/media/") && !lower.ends_with('/') {
            result.images.push(Sha256::digest(&data).into());
        }
    }
    if !parts.contains_key(main) {
        return Err("missing main Office part".into());
    }
    let mut shared = Vec::new();
    if let Some(data) = parts.remove("xl/sharedStrings.xml") {
        shared.extend(
            xml(&data)?
                .descendants()
                .filter(|n| n.has_tag_name("si"))
                .map(|n| Rc::<str>::from(runs(n))),
        );
    }
    result.images.sort();
    result.links.sort();
    let (prefix, _) = main.split_once('/').ok_or("unknown format")?;
    for (path, data) in parts {
        if !path.starts_with(prefix) {
            continue;
        }
        let contents = inspect(&xml(&data)?, &shared)?;
        if contents != Contents::default() || path == main {
            result.parts.insert(path, contents);
        }
    }
    Ok(result)
}

impl Snapshot {
    pub fn outline(&self) -> String {
        let mut lines = Vec::new();
        if let Some(book) = self.parts.get("xl/workbook.xml") {
            lines.extend(book.text.iter().take(100).cloned());
        } else {
            let mut slides: Vec<_> = self
                .parts
                .iter()
                .filter_map(|(key, part)| {
                    let number = key
                        .strip_prefix("ppt/slides/slide")?
                        .strip_suffix(".xml")?
                        .parse::<u32>()
                        .ok()?;
                    Some((number, part))
                })
                .collect();
            slides.sort_by_key(|(n, _)| *n);
            for (number, part) in slides.into_iter().take(100) {
                let title = part
                    .text
                    .iter()
                    .find(|s| !s.trim().is_empty())
                    .map_or("", String::as_str);
                lines.push(format!(
                    "{number}. {}",
                    title.chars().take(150).collect::<String>()
                ));
            }
        }
        lines.join("\n")
    }

    pub fn paragraphs(&self) -> Result<&[String]> {
        self.parts
            .get("word/document.xml")
            .map(|p| p.text.as_slice())
            .ok_or_else(|| "No Word paragraphs".into())
    }

    /// Whether the document has a header or footer with text or a logo.
    pub fn has_page_furniture(&self) -> bool {
        self.parts.iter().any(|(name, part)| {
            (name.starts_with("word/header") || name.starts_with("word/footer"))
                && (part.counts.contains_key("pictures")
                    || part.text.iter().any(|t| !t.trim().is_empty()))
        })
    }

    /// What `other` no longer has. Additions and edited text are not losses.
    pub fn losses(&self, other: &Self) -> Vec<String> {
        let mut lost = Vec::new();
        let total = |s: &Self, kind: &str| -> usize {
            s.parts.values().filter_map(|p| p.counts.get(kind)).sum()
        };
        for kind in ["tables", "rows", "pictures", "sheets", "slides"] {
            let (before, after) = (total(self, kind), total(other, kind));
            if after < before {
                lost.push(format!("{} {kind}", before - after));
            }
        }
        let formulas = |s: &Self| -> usize { s.parts.values().map(|p| p.formulas.len()).sum() };
        let missing = |a: usize, b: usize, what: &str| (b < a).then(|| format!("{} {what}", a - b));
        lost.extend(missing(formulas(self), formulas(other), "formulas"));
        lost.extend(missing(
            self.images.len(),
            other.images.len(),
            "image files",
        ));
        lost.extend(missing(self.links.len(), other.links.len(), "links"));
        let notes = |s: &Self| {
            s.parts
                .iter()
                .filter(|(k, p)| {
                    ["header", "footer", "notes", "comments"]
                        .iter()
                        .any(|n| k.contains(n))
                        && p.text.iter().any(|t| !t.trim().is_empty())
                })
                .count()
        };
        lost.extend(missing(
            notes(self),
            notes(other),
            "headers, footers or notes",
        ));
        lost
    }

    pub fn changes(&self, other: &Self) -> Vec<String> {
        let mut changes = Vec::new();
        if self.images != other.images {
            changes.push(format!(
                "media changed ({} -> {})",
                self.images.len(),
                other.images.len()
            ));
        }
        if self.links != other.links {
            changes.push(format!(
                "links changed ({} -> {})",
                self.links.len(),
                other.links.len()
            ));
        }
        // Only structural locations and counts are safe to include in the report.
        for (index, key) in self
            .parts
            .keys()
            .chain(other.parts.keys())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .enumerate()
        {
            let label = format!("part {}", index + 1);
            match (self.parts.get(key), other.parts.get(key)) {
                (Some(a), Some(b)) => {
                    if a.text != b.text {
                        let first = a
                            .text
                            .iter()
                            .zip(&b.text)
                            .take_while(|(x, y)| x == y)
                            .count();
                        changes.push(format!("{label}: text differs at item {}", first + 1));
                    }
                    for kind in a
                        .counts
                        .keys()
                        .chain(b.counts.keys())
                        .collect::<BTreeSet<_>>()
                    {
                        let before = a.counts.get(kind).copied().unwrap_or_default();
                        let after = b.counts.get(kind).copied().unwrap_or_default();
                        if before != after {
                            changes.push(format!("{label}: {kind} {before} -> {after}"));
                        }
                    }
                    if a.cells != b.cells {
                        changes.push(format!("{label}: cell values changed"));
                    }
                    if a.formulas != b.formulas {
                        changes.push(format!("{label}: formulas changed"));
                    }
                }
                (Some(_), None) => changes.push(format!("{label}: missing")),
                _ => changes.push(format!("{label}: added")),
            }
        }
        changes
    }
}
