//! Synthetic UI walkthrough transport. Never linked into the desktop app.
use cl_core::Engine;
use serde_json::{Value, json};
use std::io::{self, BufRead};
use std::path::Path;

fn main() -> cl_types::Result<()> {
    let base = std::env::temp_dir().join(format!("cowork-demo-{}", uuid::Uuid::now_v7()));
    let mut office = Engine::open(&base, Path::new("apps/desktop/src-tauri/craft"))?;
    for line in io::stdin().lock().lines() {
        let req: Value = serde_json::from_str(&line?)?;
        let cmd = req["cmd"].as_str().ok_or("Missing command")?;
        if cmd == "model_inventory" {
            println!(
                "{}",
                json!({"value":cl_models::inventory(&base.join("models"))})
            );
            continue;
        }
        if cmd == "model_status" {
            println!("{}", json!({"value":{"hint":null}}));
            continue;
        }
        if cmd.starts_with("provider_") || cmd == "job_settings" {
            println!(
                "{}",
                json!({"error":"Provider access disabled during demo"})
            );
            continue;
        }
        let export = base.join("Export.docx");
        let fixture = std::env::args_os().nth(1).map(std::path::PathBuf::from);
        let path = if cmd == "document_add" {
            Some(fixture.as_deref().unwrap_or(&export))
        } else if cmd == "job_export" {
            Some(export.as_path())
        } else {
            None
        };
        let result = match office.call(cmd, req["data"].clone(), path) {
            Ok(data) => json!({"value":data}),
            Err(error) => json!({"error":error.to_string()}),
        };
        println!("{result}");
    }
    Ok(())
}
