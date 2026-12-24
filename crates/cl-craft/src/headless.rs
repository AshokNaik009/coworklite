use crate::{Editor, PROTOCOL, Result, Surface, find_editor, verify_tools};
use serde_json::{Value, json};
use std::env;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

/// An editor program without a window, confined to one job folder.
pub struct Headless {
    editor: &'static Editor,
    child: Child,
    input: ChildStdin,
    lines: Receiver<std::io::Result<String>>,
    next: u32,
}

impl Drop for Headless {
    fn drop(&mut self) {
        // Only this session's unsaved scratch copy is discarded.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Headless {
    pub fn start(name: &str, bin: &Path, root: &Path) -> Result<Self> {
        let editor = find_editor(name)?;
        let exe = bin.join(format!("{name}-cli{}", env::consts::EXE_SUFFIX));
        let mut command = Command::new(exe);
        command
            .env_clear()
            .current_dir(root)
            .args(["mcp", "--headless"])
            .arg("--automation-read-root")
            .arg(root)
            .arg("--automation-write-root")
            .arg(root);
        if name == "wordcraft" {
            command.args(["--author", "Cowork Lite"]);
        }
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| format!("Cannot start {name}. Rebuild the editors."))?;
        let input = child.stdin.take().ok_or("missing stdin")?;
        let output = child.stdout.take().ok_or("missing stdout")?;
        let (tx, lines) = mpsc::sync_channel(2);
        std::thread::spawn(move || {
            for line in BufReader::new(output.take(256 * 1024 * 1024)).lines() {
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
        let mut session = Self {
            editor,
            child,
            input,
            lines,
            next: 1,
        };
        let hello = session.rpc(
            "initialize",
            json!({"protocolVersion":PROTOCOL,"capabilities":{},
                "clientInfo":{"name":"cowork-lite","version":env!("CARGO_PKG_VERSION")}}),
        )?;
        if hello["protocolVersion"] != PROTOCOL
            || hello["serverInfo"]["name"] != editor.name
            || hello["serverInfo"]["version"] != editor.version
        {
            return Err("unexpected editor or protocol version".into());
        }
        let ready = json!({"jsonrpc":"2.0","method":"notifications/initialized"});
        writeln!(session.input, "{ready}")?;
        let tools = session.rpc("tools/list", json!({}))?;
        verify_tools(editor, &tools)?;
        Ok(session)
    }

    /// Start a session with one working copy open.
    pub fn open(name: &str, bin: &Path, root: &Path, file: &Path) -> Result<Self> {
        if !file.canonicalize()?.starts_with(root) {
            return Err("Invalid working file".into());
        }
        let mut session = Self::start(name, bin, root)?;
        session.exec("file.open", json!({"path":file}))?;
        Ok(session)
    }

    pub fn save(&mut self, path: &Path) -> Result<()> {
        if path.try_exists()? {
            return Err("Choose a new output file".into());
        }
        self.exec("file.save", json!({"path":path}))?;
        Ok(())
    }

    fn rpc(&mut self, method: &str, params: Value) -> Result<Value> {
        let id = self.next;
        self.next += 1;
        writeln!(
            self.input,
            "{}",
            json!({"jsonrpc":"2.0","id":id,"method":method,"params":params})
        )?;
        let line = self
            .lines
            .recv_timeout(Duration::from_secs(60))
            .map_err(|_| format!("{} stopped responding", self.editor.name))??;
        let reply: Value = serde_json::from_str(&line)?;
        if reply["jsonrpc"] != "2.0" || reply["id"] != id || !reply["result"].is_object() {
            return Err(format!("invalid MCP response for call {id}").into());
        }
        Ok(reply["result"].clone())
    }

    pub fn tool(&mut self, name: &str, arguments: &Value) -> Result<Value> {
        let response = self.rpc("tools/call", json!({"name":name,"arguments":arguments}))?;
        if response["isError"] == true || !response["content"].is_array() {
            let reason = response["content"][0]["text"].as_str().unwrap_or_default();
            return Err(format!(
                "{} rejected {name}: {}",
                self.editor.name,
                reason.chars().take(200).collect::<String>()
            )
            .into());
        }
        Ok(response)
    }
}

impl Surface for Headless {
    fn request(&mut self, method: &str, params: Value) -> Result<Value> {
        let word = self.editor.name == "wordcraft";
        let tool = match (method, self.editor.name) {
            ("engine.execute", "wordcraft") => "execute",
            ("engine.execute", "gridcraft") => "execute_command",
            ("engine.execute", _) => "run_command",
            ("document.inspect", "gridcraft") => "inspect_workbook",
            ("document.inspect", _) => "inspect_document",
            ("ui.render", _) if word => "render_page",
            ("ui.render", "deckcraft") => "render_slide",
            _ => return Err("Unsupported editor request".into()),
        };
        let response = self.tool(tool, &params)?;
        let content = &response["content"][0];
        if let Some(image) = content["data"].as_str() {
            return Ok(json!(image));
        }
        let text = content["text"].as_str().ok_or("Empty editor reply")?;
        // A few commands answer with plain words instead of JSON.
        Ok(serde_json::from_str(text).unwrap_or_else(|_| json!(text)))
    }
}
