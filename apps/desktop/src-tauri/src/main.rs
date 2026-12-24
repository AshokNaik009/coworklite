#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use cl_core::Engine;
use rfd::FileDialog;
use serde_json::Value;
use std::sync::{Arc, Mutex};
use tauri::Manager;

type Office = Arc<Mutex<Engine>>;

async fn run(office: Office, cmd: &'static str, data: Value) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let path = match cmd {
            "document_add" => Some(
                FileDialog::new()
                    .add_filter("Word", &["docx"])
                    .pick_file()
                    .ok_or("Cancelled")?,
            ),
            "job_export" => {
                let ext = if data["format"] == "pdf" {
                    "pdf"
                } else {
                    "docx"
                };
                Some(
                    FileDialog::new()
                        .set_file_name(format!("Draft.{ext}"))
                        .add_filter("Draft", &[ext])
                        .save_file()
                        .ok_or("Cancelled")?,
                )
            }
            _ => None,
        };
        office
            .lock()
            .map_err(|_| "Office unavailable")?
            .call(cmd, data, path.as_deref())
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|_| "Command interrupted".to_string())?
}

macro_rules! commands {
    ($($name:ident),+) => {
        $(
            #[tauri::command]
            async fn $name(office:tauri::State<'_, Office>, data:Value)->Result<Value,String>{
                run(office.inner().clone(),stringify!($name),data).await
            }
        )+
        fn main()->Result<(), Box<dyn std::error::Error>>{
            tauri::Builder::default()
                .setup(|app|{
                    let base=app.path().app_data_dir()?;
                    let bin=if cfg!(debug_assertions) {
                        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("craft")
                    }else{app.path().resource_dir()?.join("craft")};
                    Engine::check_editors(&bin,[("wordcraft",env!("CL_wordcraft_SHA")),("gridcraft",env!("CL_gridcraft_SHA")),("deckcraft",env!("CL_deckcraft_SHA"))])?;
                    app.manage(Arc::new(Mutex::new(Engine::open(&base,&bin)?)));
                    Ok(())
                })
                .invoke_handler(tauri::generate_handler![$($name),+])
                .run(tauri::generate_context!())?;
            Ok(())
        }
    }
}

commands!(
    job_list,
    job_get,
    job_create,
    job_settings,
    job_export,
    document_add,
    preview_get,
    template_create,
    skill_preview,
    skill_import,
    chat_send,
    chat_decide,
    run_undo,
    provider_save_key,
    provider_delete_key,
    model_status
);
