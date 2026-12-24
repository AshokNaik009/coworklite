#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod frame;
#[cfg(feature = "selftest")]
mod selftest;
mod voice;
use cl_core::Engine;
use rfd::FileDialog;
use serde_json::Value;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tauri::Manager;

type Office = Arc<Mutex<Engine>>;

fn resources(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    if cfg!(debug_assertions) {
        Ok(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("craft"))
    } else {
        Ok(app
            .path()
            .resource_dir()
            .map_err(|e| e.to_string())?
            .join("craft"))
    }
}

/// Show a file dialog, or take the scripted answer in a test build.
fn pick(dialog: impl FnOnce() -> Option<PathBuf>) -> Result<PathBuf, String> {
    #[cfg(feature = "selftest")]
    let dialog = {
        let _ = dialog;
        selftest::file
    };
    dialog().ok_or_else(|| "Cancelled".into())
}

#[tauri::command]
fn chat_stop() {
    cl_core::stop();
}

/// The page is ready to host an editor and to be told when the app is closing.
#[tauri::command]
fn editor_connect(page: tauri::ipc::Channel<Value>) {
    frame::connect(page);
}

/// Runs outside the engine lock: the engine holds it while it waits for this.
#[tauri::command]
fn editor_reply(id: u64, reply: Value) {
    frame::reply(id, reply);
}

#[tauri::command]
fn app_close(app: tauri::AppHandle) {
    app.exit(0);
}

async fn run(
    app: tauri::AppHandle,
    office: Office,
    cmd: &'static str,
    data: Value,
) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        if cmd == "voice_start" {
            return voice::listen(&resources(&app)?, data["arabic"] == true).map(Value::String);
        }
        if cmd == "voice_stop" {
            voice::stop(data["cancel"] == true)?;
            return Ok(Value::Null);
        }
        // Download and poll independently of the job and inference lock.
        if matches!(
            cmd,
            "model_inventory" | "model_download" | "model_install_file"
        ) {
            let dir = cl_models::directory(&app.path().app_data_dir().map_err(|e| e.to_string())?);
            if cmd != "model_inventory" {
                let source = if cmd == "model_install_file" {
                    Some(pick(|| {
                        FileDialog::new().add_filter("Model", &["gguf"]).pick_file()
                    })?)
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
            "letterhead_set" => Some(pick(|| {
                FileDialog::new().add_filter("Word", &["docx"]).pick_file()
            })?),
            "job_save" if data["as"] == true => {
                let name = data["name"].as_str().unwrap_or("Draft.docx");
                let ext = name.rsplit('.').next().unwrap_or("docx");
                Some(pick(|| {
                    FileDialog::new()
                        .set_file_name(name)
                        .add_filter("Document", &[ext])
                        .save_file()
                })?)
            }
            "document_add" => Some(pick(|| {
                FileDialog::new()
                    .add_filter("Office", &["docx", "xlsx", "pptx"])
                    .pick_file()
            })?),
            "job_export" => {
                let ext = match data["format"].as_str() {
                    Some("pdf") => "pdf",
                    Some("xlsx") => "xlsx",
                    Some("pptx") => "pptx",
                    _ => "docx",
                };
                Some(pick(|| {
                    FileDialog::new()
                        .set_file_name(format!("Draft.{ext}"))
                        .add_filter("Draft", &[ext])
                        .save_file()
                })?)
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
                    let bin=resources(app.handle())?;
                    Engine::check_editors(&bin,[("wordcraft",env!("CL_wordcraft_SHA")),("gridcraft",env!("CL_gridcraft_SHA")),("deckcraft",env!("CL_deckcraft_SHA"))])?;
                    let mut engine=Engine::open(&base,&bin)?;
                    engine.set_window(Box::new(frame::Frame(0)));
                    app.manage(Arc::new(Mutex::new(engine)));
                    #[cfg(feature="selftest")]
                    selftest::start(app.handle().clone());
                    Ok(())
                })
                .on_window_event(|_,event|{
                    // Let the page keep unsaved work first. A second close always works.
                    static ASKED:AtomicBool=AtomicBool::new(false);
                    if let tauri::WindowEvent::CloseRequested{api,..}=event
                        && !ASKED.swap(true,Ordering::Relaxed)
                        && frame::send(serde_json::json!({"closing":true})){
                        api.prevent_close();
                    }
                })
                .invoke_handler(tauri::generate_handler![#[cfg(feature="selftest")] selftest::selftest_reply,chat_stop,editor_connect,editor_reply,app_close,$($name),+])
                .build(tauri::generate_context!())?
                .run(|_,event|if matches!(event,tauri::RunEvent::Exit){let _=voice::stop(true);cl_core::shutdown()});
            Ok(())
        }
    }
}

commands!(
    job_list,
    job_trash,
    job_delete,
    job_restore,
    job_get,
    job_create,
    job_settings,
    job_export,
    document_add,
    document_bytes,
    document_sync,
    job_save,
    letterhead_set,
    letterhead_clear,
    voice_start,
    voice_stop,
    preview_get,
    template_create,
    skill_preview,
    skill_import,
    chat_send,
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
