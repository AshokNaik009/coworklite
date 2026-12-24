//! Test transport for the real interface. Never linked into the desktop app.
//!
//! Commands arrive as JSON lines and answers leave the same way. While a
//! command runs, the engine can ask the page's editor for something: that goes
//! out as `{"editor":…}` and the next line in is its answer.
//!
//! COWORK_DATA  office folder to use (default: a new temporary one)
//! COWORK_FILES folder holding the file named by the `file` field of a request
use cl_core::{Engine, Result, Surface};
use serde_json::{Value, json};
use std::io::{self, BufRead};
use std::path::{Path, PathBuf};

struct Page;

fn next() -> Result<Value> {
    let mut line = String::new();
    if io::stdin().lock().read_line(&mut line)? == 0 {
        return Err("The page closed.".into());
    }
    Ok(serde_json::from_str(&line)?)
}

impl Surface for Page {
    fn request(&mut self, method: &str, params: Value) -> Result<Value> {
        println!(
            "{}",
            json!({"editor":{"id":0,"method":method,"params":params}})
        );
        let answer = next()?;
        match answer["reply"]["error"].as_str() {
            Some(error) => Err(error.into()),
            None => Ok(answer["reply"]["value"].clone()),
        }
    }
}

fn main() -> Result<()> {
    let base = std::env::var_os("COWORK_DATA").map_or_else(
        || std::env::temp_dir().join(format!("cowork-demo-{}", uuid::Uuid::now_v7())),
        PathBuf::from,
    );
    let files = std::env::var_os("COWORK_FILES").map_or_else(|| base.clone(), PathBuf::from);
    let mut office = Engine::open(&base, Path::new("apps/desktop/src-tauri/craft"))?;
    office.set_window(Box::new(Page));
    while let Ok(req) = next() {
        let cmd = req["cmd"].as_str().ok_or("Missing command")?;
        let result = if cmd == "model_inventory" {
            Ok(cl_models::inventory(&cl_models::directory(&base)))
        } else if cmd.starts_with("provider_") {
            Err("Provider access disabled during demo".into())
        } else {
            // The page under test cannot open a system file dialog.
            let path = req["file"].as_str().map(|name| files.join(name));
            office.call(cmd, req["data"].clone(), path.as_deref())
        };
        println!(
            "{}",
            match result {
                Ok(data) => json!({"value":data}),
                Err(error) => json!({"error":error.to_string()}),
            }
        );
    }
    cl_core::shutdown();
    Ok(())
}
