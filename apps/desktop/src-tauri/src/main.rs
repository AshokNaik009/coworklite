#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use cl_core::Engine;
use rfd::FileDialog;
use serde_json::Value;
use std::sync::{Arc, Mutex};
use tauri::Manager;

type Office = Arc<Mutex<Engine>>;

#[tauri::command]
fn chat_stop() {
    cl_core::stop();
}

async fn run(
    app: tauri::AppHandle,
    office: Office,
    cmd: &'static str,
    data: Value,
) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        // Download and poll independently of the job and inference lock.
        if matches!(
            cmd,
            "model_inventory" | "model_download" | "model_install_file"
        ) {
            let dir = cl_models::directory(&app.path().app_data_dir().map_err(|e| e.to_string())?);
            if cmd != "model_inventory" {
                let source = if cmd == "model_install_file" {
                    Some(
                        FileDialog::new()
                            .add_filter("Model", &["gguf"])
                            .pick_file()
                            .ok_or("Cancelled")?,
                    )
                } else {
                    None
                };
                cl_models::install(
                    &dir,
                    data["role"].as_str().ok_or("Select a model")?,
                    source.as_deref(),
                )
                .map_err(|e| e.to_string())?;
            }
            return Ok(cl_models::inventory(&dir));
        }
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
            async fn $name(app:tauri::AppHandle,office:tauri::State<'_, Office>, data:Value)->Result<Value,String>{
                run(app,office.inner().clone(),stringify!($name),data).await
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
                .invoke_handler(tauri::generate_handler![chat_stop,$($name),+])
                .build(tauri::generate_context!())?
                .run(|_,event|if matches!(event,tauri::RunEvent::Exit){cl_core::shutdown()});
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
    manual_edit,
    manual_get,
    chat_decide,
    run_undo,
    provider_save_key,
    provider_delete_key,
    model_inventory,
    model_download,
    model_install_file,
    model_verify,
    model_status
);
