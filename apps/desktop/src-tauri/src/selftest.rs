//! Drives the real app from a script, one JSON line in and one out:
//!
//! {"js":"return document.title"}  run an async function body in the page
//! {"file":"/path"}                answer the next file dialog (null cancels)
//! {"shot":"/path.tiff"}           picture of the page
//! {"hide":true}                   hide the window, or show it again
//! {"close":true}                  close the window as a person would
//!
//! Compiled only with `--features selftest`, which no release build sets.
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::io::BufRead;
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};
use tauri::Manager;

static FILES: Mutex<VecDeque<Option<PathBuf>>> = Mutex::new(VecDeque::new());

/// The scripted answer to a file dialog. Nothing queued means Cancel.
pub fn file() -> Option<PathBuf> {
    FILES
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .pop_front()
        .flatten()
}

fn say(value: &Value) {
    println!("{value}");
}

#[tauri::command]
pub fn selftest_reply(reply: Value) {
    say(&reply);
}

/// Editors do not paint in a covered window, which leaves pictures blank.
#[cfg(target_os = "macos")]
fn paint_when_covered(app: &tauri::AppHandle) {
    use objc2_web_kit::WKWebView;
    let Some(page) = app.get_webview_window("main") else {
        return;
    };
    let _ = page.with_webview(|view| {
        // SAFETY: Tauri runs this on the main thread with its live WKWebView,
        // which is asked first whether it has this private switch.
        unsafe {
            let view = &*view.inner().cast::<WKWebView>();
            let switch = objc2::sel!(_setWindowOcclusionDetectionEnabled:);
            let known: bool = objc2::msg_send![view, respondsToSelector: switch];
            if known {
                let _: () = objc2::msg_send![view, _setWindowOcclusionDetectionEnabled: false];
            }
        }
    });
}

pub fn start(app: tauri::AppHandle) {
    #[cfg(target_os = "macos")]
    paint_when_covered(&app);
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            if let Err(error) = step(&app, &line) {
                say(&json!({"error":error}));
            }
        }
        app.exit(0);
    });
}

fn step(app: &tauri::AppHandle, line: &str) -> Result<(), String> {
    let request: Value = serde_json::from_str(line).map_err(|e| e.to_string())?;
    let page = app.get_webview_window("main").ok_or("No window")?;
    if let Some(code) = request["js"].as_str() {
        return page
            .eval(format!(
                "(async()=>{{let reply;try{{reply={{value:(await(async()=>{{{code}}})())??null}}}}\
                 catch(e){{reply={{error:String(e)}}}}\
                 window.__TAURI_INTERNALS__.invoke('selftest_reply',{{reply}})}})()"
            ))
            .map_err(|e| e.to_string());
    }
    if let Some(path) = request["shot"].as_str() {
        return shot(&page, path.into());
    }
    if let Some(hide) = request["hide"].as_bool() {
        if hide { page.hide() } else { page.show() }.map_err(|e| e.to_string())?;
    } else if request["close"] == true {
        page.close().map_err(|e| e.to_string())?;
    } else if let Some(path) = request.get("file") {
        FILES
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push_back(path.as_str().map(PathBuf::from));
    } else {
        return Err("Unknown request".into());
    }
    say(&json!({"value":null}));
    Ok(())
}

#[cfg(target_os = "macos")]
fn shot(page: &tauri::WebviewWindow, path: PathBuf) -> Result<(), String> {
    use objc2_app_kit::NSImage;
    use objc2_web_kit::WKWebView;
    page.with_webview(move |view| {
        let done = block2::RcBlock::new(move |image: *mut NSImage, _| {
            // SAFETY: WebKit passes a valid image or null for this call.
            let data = unsafe { image.as_ref() }.and_then(NSImage::TIFFRepresentation);
            say(&match data.map(|d| std::fs::write(&path, d.to_vec())) {
                Some(Ok(())) => json!({"value":null}),
                _ => json!({"error":"No picture"}),
            });
        });
        // SAFETY: Tauri runs this on the main thread with its live WKWebView.
        unsafe {
            (*view.inner().cast::<WKWebView>())
                .takeSnapshotWithConfiguration_completionHandler(None, &done);
        }
    })
    .map_err(|e| e.to_string())
}

#[cfg(not(target_os = "macos"))]
fn shot(_: &tauri::WebviewWindow, _: PathBuf) -> Result<(), String> {
    Err("Pictures need macOS".into())
}
