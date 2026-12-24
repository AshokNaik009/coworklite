pub mod actions;
mod headless;
pub mod package;
mod word;
pub use headless::Headless;
pub use word::{WordAction, slide_image, word};

pub use cl_types::Result;
use serde_json::{Value, json};
use std::path::Path;

const PROTOCOL: &str = "2025-06-18";

pub struct Editor {
    pub name: &'static str,
    pub version: &'static str,
    required: &'static str,
}

/// One open file in one editor. The window and the windowless program run the
/// same commands, so everything above this line works with either.
pub trait Surface {
    fn request(&mut self, method: &str, params: Value) -> Result<Value>;
    fn exec(&mut self, command: &str, params: Value) -> Result<Value> {
        self.request("engine.execute", json!({"command":command,"params":params}))
    }
}

fn find_editor(name: &str) -> Result<&'static Editor> {
    EDITORS
        .iter()
        .find(|e| e.name == name)
        .ok_or_else(|| "Unsupported editor".into())
}

pub const EDITORS: &[Editor] = &[
    Editor {
        name: "wordcraft",
        version: "0.22.0",
        required: "open_document save_document inspect_document get_text execute batch render_page",
    },
    Editor {
        name: "gridcraft",
        version: "0.20.0",
        required: "open_workbook save_workbook inspect_workbook read_range execute_command write_range format_range",
    },
    Editor {
        name: "deckcraft",
        version: "0.20.0",
        required: "open_presentation save_presentation inspect_document inspect_slide run_command batch set_text list_commands render_slide",
    },
];

pub fn blank(bin: &Path, root: &Path, out: &Path) -> Result<()> {
    let (name, new, save) = match out.extension().and_then(|e| e.to_str()) {
        Some("xlsx") => ("gridcraft", "new_workbook", "save_workbook"),
        Some("pptx") => ("deckcraft", "new_presentation", "save_presentation"),
        _ => return Err("Unsupported blank document".into()),
    };
    if out.parent() != Some(root) || out.try_exists()? {
        return Err("Invalid destination".into());
    }
    session(
        find_editor(name)?,
        bin,
        root,
        &[(new, json!({})), (save, json!({"path":out}))],
    )?;
    Ok(())
}

fn verify_tools(editor: &Editor, result: &Value) -> Result<()> {
    let tools = result["tools"].as_array().ok_or("invalid tools/list")?;
    for name in editor.required.split_whitespace() {
        if !tools.iter().any(|t| t["name"] == name) {
            return Err(format!("{} missing {name}", editor.name).into());
        }
    }
    Ok(())
}

pub fn probe(editor: &Editor, bin: &Path, root: &Path, calls: &[(&str, &Path)]) -> Result<()> {
    let actions = calls
        .iter()
        .map(|(name, path)| {
            Ok((
                *name,
                json!({"path":path.to_str().ok_or("non-UTF8 job path")?}),
            ))
        })
        .collect::<Result<Vec<_>>>()?;
    for response in session(editor, bin, root, &actions)? {
        // Never print the response: it may contain names, paths or client text.
        if let Some(text) = response["content"][0]["text"].as_str()
            && let Ok(data) = serde_json::from_str::<Value>(text)
            && let Some(warnings) = data["warnings"].as_array()
            && !warnings.is_empty()
        {
            return Err(format!("{} editor warnings; review required", warnings.len()).into());
        }
    }
    Ok(())
}

fn session(
    editor: &Editor,
    bin: &Path,
    root: &Path,
    calls: &[(&str, Value)],
) -> Result<Vec<Value>> {
    let mut session = Headless::start(editor.name, bin, root)?;
    calls
        .iter()
        .map(|(name, arguments)| session.tool(name, arguments))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_partial_tool_list_even_when_description_mentions_missing_tool() {
        let editor = Editor {
            name: "test",
            version: "1",
            required: "open save",
        };
        let result = json!({"tools":[{"name":"open","description":"open and save"}]});
        assert!(
            verify_tools(&editor, &result)
                .unwrap_err()
                .to_string()
                .contains("missing save")
        );
    }
}
