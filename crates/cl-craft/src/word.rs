use crate::{EDITORS, Result, session};
use serde_json::{Value, json};
use std::path::Path;

pub enum WordAction<'a> {
    Create(&'a str),
    Replace(&'a str, &'a str),
    Manual(&'a [String], &'a [String]),
    Headings(Vec<String>, u8),
    Rewrite(&'a str, &'a str),
    Preview(u32),
    Copy,
}

fn execute(command: &str, params: Value) -> (&'static str, Value) {
    ("execute", json!({"command":command,"params":params}))
}

pub fn word(
    bin: &Path,
    root: &Path,
    source: Option<&Path>,
    action: WordAction<'_>,
    dest: Option<&Path>,
) -> Result<String> {
    let editor = EDITORS
        .iter()
        .find(|e| e.name == "wordcraft")
        .ok_or("Missing editor")?;
    let mut calls = Vec::new();
    if let Some(input) = source {
        if !input.canonicalize()?.starts_with(root) {
            return Err("Invalid working file".into());
        }
        calls.push(("open_document", json!({"path":input})));
    }
    match action {
        WordAction::Create(body) => {
            let lines: Vec<_> = body
                .lines()
                .map(|s| s.trim_start_matches('#').trim_start())
                .collect();
            calls.push((
                "type_text",
                json!({"text":lines.join("\n"),"paragraphs":true}),
            ));
            let mut headings = 0;
            for line in body
                .lines()
                .filter(|s| s.starts_with("# ") || s.starts_with("## "))
            {
                headings += 1;
                if headings > 100 {
                    return Err("Too many headings".into());
                }
                calls.push((
                    "select_text",
                    json!({"text":line.trim_start_matches('#').trim()}),
                ));
                let size = if line.starts_with("# ") { 20 } else { 14 };
                calls.push(execute(
                    "format.set",
                    json!({"props":{"bold":true,"size":size,"color":"195B50"}}),
                ));
            }
            if body.chars().any(|c| ('\u{0600}'..='\u{06ff}').contains(&c)) {
                calls.push(execute("select.all", json!({})));
                calls.push(execute("para.rtl", json!({})));
            }
        }
        WordAction::Manual(before, after) => {
            // Edit from the bottom so inserted paragraphs cannot shift pending ranges.
            for (block, (old, new)) in before.iter().zip(after).enumerate().rev() {
                if old == new {
                    continue;
                }
                let start = old
                    .chars()
                    .zip(new.chars())
                    .take_while(|(a, b)| a == b)
                    .map(|(c, _)| c.len_utf8())
                    .sum::<usize>();
                let suffix = old[start..]
                    .chars()
                    .rev()
                    .zip(new[start..].chars().rev())
                    .take_while(|(a, b)| a == b)
                    .map(|(c, _)| c.len_utf8())
                    .sum::<usize>();
                let replacement = &new[start..new.len() - suffix];
                calls.push(execute(
                    "select.range",
                    json!({
                        "anchor":{"block":block,"off":start},
                        "focus":{"block":block,"off":old.len()-suffix}
                    }),
                ));
                if replacement.is_empty() {
                    calls.push(execute("text.delete", json!({})));
                } else {
                    calls.push(("type_text", json!({"text":replacement,"paragraphs":true})));
                }
            }
        }
        WordAction::Replace(find, replace) => calls.push(execute(
            "edit.replaceAll",
            json!({"text":find,"with":replace,"special":false,"matchCase":true}),
        )),
        WordAction::Headings(lines, size) => {
            for line in lines {
                calls.push(("select_text", json!({"text":line})));
                calls.push(execute(
                    "format.set",
                    json!({"props":{"bold":true,"size":size}}),
                ));
            }
        }
        WordAction::Rewrite(find, text) => {
            calls.push(execute("review.trackChanges", json!({"value":true})));
            calls.push(("select_text", json!({"text":find})));
            calls.push(execute("text.insert", json!({"text":text})));
        }
        WordAction::Preview(page) => calls.push(("render_page", json!({"page":page,"scale":1.5}))),
        WordAction::Copy => {}
    }
    if let Some(path) = dest {
        if path.parent() != Some(root) || path.try_exists()? {
            return Err("Choose a new output file".into());
        }
        calls.push(("save_document", json!({"path":path})));
    }
    let responses = session(editor, bin, root, &calls)?;
    if dest.is_none() {
        return responses
            .last()
            .and_then(|v| v["content"][0]["data"].as_str())
            .map(String::from)
            .ok_or_else(|| "Preview unavailable".into());
    }
    Ok(String::new())
}
