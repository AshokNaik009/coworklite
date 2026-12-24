//! The editor inside the app window. Rust sends a request over the page's
//! channel; the page runs it in the editor and answers with `editor_reply`.
use cl_core::Surface;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;
use tauri::ipc::Channel;

static PAGE: Mutex<Option<Channel<Value>>> = Mutex::new(None);
static WAITING: Mutex<Option<HashMap<u64, Sender<Value>>>> = Mutex::new(None);

pub fn connect(page: Channel<Value>) {
    *PAGE.lock().unwrap_or_else(PoisonError::into_inner) = Some(page);
    // A reloaded page will never answer what the old one was asked.
    *WAITING.lock().unwrap_or_else(PoisonError::into_inner) = None;
}

pub fn send(message: Value) -> bool {
    PAGE.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
        .is_some_and(|page| page.send(message).is_ok())
}

pub fn reply(id: u64, reply: Value) {
    let waiting = WAITING
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_mut()
        .and_then(|map| map.remove(&id));
    if let Some(waiting) = waiting {
        let _ = waiting.send(reply);
    }
}

pub struct Frame(pub u64);

impl Surface for Frame {
    fn request(&mut self, method: &str, params: Value) -> cl_core::Result<Value> {
        self.0 += 1;
        let (tx, rx) = channel();
        WAITING
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get_or_insert_default()
            .insert(self.0, tx);
        if !send(json!({"id":self.0,"method":method,"params":params})) {
            return Err("The editor is not open.".into());
        }
        let answer = match rx.recv_timeout(Duration::from_secs(60)) {
            Ok(answer) => answer,
            Err(RecvTimeoutError::Timeout) => {
                return Err("The editor did not answer. Reopen the document.".into());
            }
            Err(RecvTimeoutError::Disconnected) => return Err("The editor was closed.".into()),
        };
        match answer["error"].as_str() {
            Some(error) => Err(error.into()),
            None => Ok(answer["value"].clone()),
        }
    }
}
