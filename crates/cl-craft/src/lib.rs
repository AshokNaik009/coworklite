pub mod package;
mod word;
pub use word::{WordAction, word};

pub use cl_types::Result;
use serde_json::{Value, json};
use std::env;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

const PROTOCOL: &str = "2025-06-18";

pub struct Editor {
    pub name: &'static str,
    pub version: &'static str,
    required: &'static str,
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

pub fn desktop(bin: &Path, editor: &str, copy: &Path) -> Result<()> {
    if !EDITORS.iter().any(|e| e.name == editor) {
        return Err("Unsupported editor".into());
    }
    let exe = bin.join(format!("{editor}{}", env::consts::EXE_SUFFIX));
    let status = Command::new(exe)
        .current_dir(copy.parent().ok_or("Missing working directory")?)
        .arg(copy)
        .env_remove("WORDCRAFT_CONTROL_PORT")
        .env_remove("GRIDCRAFT_CONTROL_PORT")
        .env_remove("DECKCRAFT_CONTROL_PORT")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|_| format!("Cannot start {editor}. Install the pinned desktop app."))?;
    if !status.success() {
        return Err(format!("{editor} exited unexpectedly. Previous version retained.").into());
    }
    Ok(())
}

pub fn blank(bin: &Path, root: &Path, out: &Path) -> Result<()> {
    let (name, new, save) = match out.extension().and_then(|e| e.to_str()) {
        Some("xlsx") => ("gridcraft", "new_workbook", "save_workbook"),
        Some("pptx") => ("deckcraft", "new_presentation", "save_presentation"),
        _ => return Err("Unsupported blank document".into()),
    };
    if out.parent() != Some(root) || out.try_exists()? {
        return Err("Invalid destination".into());
    }
    let editor = EDITORS
        .iter()
        .find(|e| e.name == name)
        .ok_or("Editor missing")?;
    session(
        editor,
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
    session(editor, bin, root, &actions).map(|_| ())
}

fn session(
    editor: &Editor,
    bin: &Path,
    root: &Path,
    calls: &[(&str, Value)],
) -> Result<Vec<Value>> {
    let exe = bin.join(format!("{}-cli{}", editor.name, env::consts::EXE_SUFFIX));
    let mut command = Command::new(exe);
    command
        .env_clear()
        .current_dir(root)
        .args(["mcp", "--headless"])
        .arg("--automation-read-root")
        .arg(root)
        .arg("--automation-write-root")
        .arg(root);
    if editor.name == "wordcraft" {
        command.args(["--author", "Cowork Lite"]);
    }
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let result = (|| -> Result<Vec<Value>> {
        let mut input = child.stdin.take().ok_or("missing stdin")?;
        let output = child.stdout.take().ok_or("missing stdout")?;
        let (tx, rx) = mpsc::sync_channel(2);
        thread::spawn(move || {
            for line in BufReader::new(output.take(32 * 1024 * 1024)).lines() {
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
        let receive = |id: u32| -> Result<Value> {
            let line = rx.recv_timeout(Duration::from_secs(20))??;
            let reply: Value = serde_json::from_str(&line)?;
            if reply["jsonrpc"] != "2.0" || reply["id"] != id || !reply["result"].is_object() {
                return Err(format!("invalid MCP response for call {id}").into());
            }
            Ok(reply["result"].clone())
        };
        let init = json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{
            "protocolVersion":PROTOCOL,"capabilities":{},
            "clientInfo":{"name":"cl-bench","version":env!("CARGO_PKG_VERSION")}
        }});
        writeln!(input, "{init}")?;
        let hello = receive(1)?;
        if hello["protocolVersion"] != PROTOCOL
            || hello["serverInfo"]["name"] != editor.name
            || hello["serverInfo"]["version"] != editor.version
        {
            return Err("unexpected editor or protocol version".into());
        }
        let ready = json!({"jsonrpc":"2.0","method":"notifications/initialized"});
        let list = json!({"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}});
        writeln!(input, "{ready}\n{list}")?;
        verify_tools(editor, &receive(2)?)?;
        let mut responses = Vec::new();
        for (id, (name, arguments)) in (3u32..).zip(calls) {
            let call = json!({"jsonrpc":"2.0","id":id,"method":"tools/call",
                "params":{"name":name,"arguments":arguments}});
            writeln!(input, "{call}")?;
            let response = receive(id)?;
            if response["isError"] == true || !response["content"].is_array() {
                return Err(format!("{} rejected {name}", editor.name).into());
            }
            // Never print the response: it may contain names, paths or client text.
            if let Some(text) = response["content"][0]["text"].as_str()
                && let Ok(data) = serde_json::from_str::<Value>(text)
                && let Some(warnings) = data["warnings"].as_array()
                && !warnings.is_empty()
            {
                return Err(format!(
                    "{name}: {} editor warnings; review required",
                    warnings.len()
                )
                .into());
            }
            responses.push(response);
        }
        Ok(responses)
    })();
    if child.try_wait()?.is_none() {
        child.kill()?;
    }
    child.wait()?;
    result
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
