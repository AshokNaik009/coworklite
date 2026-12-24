mod package;
mod roundtrip;

use serde_json::{Value, json};
use std::env;
use std::error::Error;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

type Result<T> = std::result::Result<T, Box<dyn Error>>;
const PROTOCOL: &str = "2025-06-18";

struct Editor {
    name: &'static str,
    version: &'static str,
    required: &'static str,
}

const EDITORS: &[Editor] = &[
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

fn verify_tools(editor: &Editor, result: &Value) -> Result<()> {
    let tools = result["tools"].as_array().ok_or("invalid tools/list")?;
    for name in editor.required.split_whitespace() {
        if !tools.iter().any(|t| t["name"] == name) {
            return Err(format!("{} missing {name}", editor.name).into());
        }
    }
    Ok(())
}

fn probe(editor: &Editor, bin: &Path, root: &Path, calls: &[(&str, &Path)]) -> Result<()> {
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
    let result = (|| -> Result<()> {
        let mut input = child.stdin.take().ok_or("missing stdin")?;
        let output = child.stdout.take().ok_or("missing stdout")?;
        let (tx, rx) = mpsc::sync_channel(2);
        thread::spawn(move || {
            for line in BufReader::new(output.take(4 * 1024 * 1024)).lines() {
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
        for (id, (name, path)) in (3u32..).zip(calls) {
            let call = json!({"jsonrpc":"2.0","id":id,"method":"tools/call",
                "params":{"name":name,"arguments":{"path":path.to_str().ok_or("non-UTF8 job path")?}}});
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
        }
        Ok(())
    })();
    if child.try_wait()?.is_none() {
        child.kill()?;
    }
    child.wait()?;
    result
}

fn main() -> Result<()> {
    let mut args = env::args().skip(1);
    let bin = fs::canonicalize(args.next().ok_or("usage: cl-bench BIN_DIR [editor]")?)?;
    let selected = args.next();
    if selected.as_deref() == Some("roundtrip") {
        return roundtrip::run(&bin, args);
    }
    if args.next().is_some()
        || selected
            .as_ref()
            .is_some_and(|s| !EDITORS.iter().any(|e| e.name == s))
    {
        return Err("expected wordcraft, gridcraft or deckcraft".into());
    }
    let root = env::temp_dir()
        .canonicalize()?
        .join(format!("cl-bench-{}", std::process::id()));
    fs::create_dir(&root)?;
    for editor in EDITORS {
        if selected.as_ref().is_none_or(|s| s == editor.name) {
            println!("Checking {} {}", editor.name, editor.version);
            let result = probe(editor, &bin, &root, &[]);
            if result.is_err() {
                fs::remove_dir(&root)?;
            }
            result?;
            println!("PASS: headless MCP handshake and required tools");
        }
    }
    fs::remove_dir(root)?;
    Ok(())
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
