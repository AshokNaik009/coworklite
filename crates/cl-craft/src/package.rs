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

fn inspect(doc: &Document<'_>, shared: &[Rc<str>]) -> Result<Contents> {
    let mut out = Contents::default();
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
                    let formula = f.text().ok_or("unsupported shared formula without text")?;
                    out.formulas.insert(addr.to_owned(), formula.to_owned());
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
                if rel
                    .attribute("TargetMode")
                    .is_some_and(|m| m.eq_ignore_ascii_case("external"))
                    || target.contains(':')
                    || target.starts_with("//")
                    || target.contains('\\')
                {
                    return Err("external relationship refused".into());
                }
            }
        } else if lower.ends_with(".xml") {
            if parts.insert(name, data).is_some() {
                return Err("duplicate Office part".into());
            }
        } else if lower.contains("/media/") {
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

    pub fn expect_paragraphs(&mut self, lines: Vec<String>) -> Result<()> {
        self.parts
            .get_mut("word/document.xml")
            .ok_or("Missing document body")?
            .text = lines;
        Ok(())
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
