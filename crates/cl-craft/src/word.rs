use crate::{Headless, Result, Surface};
use serde_json::{Value, json};
use std::path::Path;

pub enum WordAction<'a> {
    /// Write a new draft. With a source file, keep that file's page setup,
    /// headers, footers and logos and replace only its body.
    Create(&'a str),
    Preview(u32),
    Copy,
}

pub fn word(
    bin: &Path,
    root: &Path,
    source: Option<&Path>,
    action: WordAction<'_>,
    dest: Option<&Path>,
) -> Result<String> {
    let mut editor = match source {
        Some(input) => Headless::open("wordcraft", bin, root, input)?,
        None => Headless::start("wordcraft", bin, root)?,
    };
    match action {
        WordAction::Create(body) => create(&mut editor, body, source.is_some())?,
        WordAction::Preview(page) => {
            let image = editor.request("ui.render", json!({"page":page,"scale":1.5}))?;
            return image
                .as_str()
                .map(String::from)
                .ok_or_else(|| "Preview unavailable".into());
        }
        WordAction::Copy => {}
    }
    let path = dest.ok_or("Missing output file")?;
    if path.parent() != Some(root) {
        return Err("Choose a new output file".into());
    }
    editor.save(path)?;
    Ok(String::new())
}

fn create(editor: &mut Headless, body: &str, letterhead: bool) -> Result<()> {
    editor.exec("tools.autocorrect", json!({"enabled":false}))?;
    if letterhead {
        editor.exec("select.all", json!({}))?;
        editor.exec("text.delete", json!({}))?;
        editor.exec("para.normal", json!({}))?;
    }
    let plain: Vec<_> = body
        .lines()
        .map(|s| s.trim_start_matches('#').trim_start())
        .collect();
    editor.exec(
        "text.insert",
        json!({"text":plain.join("\n"),"paragraphs":true}),
    )?;
    let headings: Vec<_> = body
        .lines()
        .enumerate()
        .filter(|(_, s)| s.starts_with("# ") || s.starts_with("## "))
        .collect();
    if headings.len() > 100 {
        return Err("Too many headings".into());
    }
    for (block, line) in headings {
        let (style, size) = if line.starts_with("# ") {
            ("para.heading1", 20)
        } else {
            ("para.heading2", 14)
        };
        editor.exec(
            "select.range",
            json!({"anchor":{"block":block,"off":0},"focus":{"block":block,"off":plain[block].len()}}),
        )?;
        // A real heading style, so Word's navigation and the assistant see it.
        editor.exec(style, json!({}))?;
        editor.exec(
            "format.set",
            json!({"props":{"bold":true,"size":size,"color":"195B50"}}),
        )?;
    }
    if body.chars().any(|c| ('\u{0600}'..='\u{06ff}').contains(&c)) {
        editor.exec("select.all", json!({}))?;
        editor.exec("para.rtl", json!({}))?;
    }
    Ok(())
}

/// Picture of one slide, counted from 1.
pub fn slide_image(bin: &Path, root: &Path, file: &Path, slide: u32) -> Result<String> {
    let mut editor = Headless::open("deckcraft", bin, root, file)?;
    let image: Value = editor.request("ui.render", json!({"slide":slide.saturating_sub(1)}))?;
    image
        .as_str()
        .map(String::from)
        .ok_or_else(|| "Preview unavailable".into())
}
