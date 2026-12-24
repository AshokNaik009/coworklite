use std::io::Write;
use std::path::Path;
use std::process::{ChildStdin, Command, Stdio};
use std::sync::Mutex;

static SESSION: Mutex<Option<ChildStdin>> = Mutex::new(None);

pub fn stop(cancel: bool) -> Result<(), String> {
    let mut session = SESSION.lock().map_err(|_| "Voice unavailable")?;
    if let Some(pipe) = session.as_mut() {
        writeln!(pipe, "{}", if cancel { "cancel" } else { "finish" })
            .map_err(|_| "Dictation already ended")?;
    }
    Ok(())
}

pub fn listen(bin: &Path, arabic: bool) -> Result<String, String> {
    if !cfg!(target_os = "macos") {
        return Err("On-device dictation requires macOS in this build.".into());
    }
    let mut session = SESSION.lock().map_err(|_| "Voice unavailable")?;
    if session.is_some() {
        return Err("Already dictating".into());
    }
    let mut child = Command::new(bin.join("cowork-dictation"))
        .arg(if arabic { "ar-AE" } else { "en-US" })
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "Cannot start dictation helper")?;
    *session = child.stdin.take();
    drop(session);
    let result = child.wait_with_output();
    SESSION.lock().map_err(|_| "Voice unavailable")?.take();
    let output = result.map_err(|_| "Dictation interrupted")?;
    match output.status.code() {
        Some(0) => String::from_utf8(output.stdout).map_err(|_| "Invalid transcript".into()),
        Some(2) => Err(
            "On-device speech unavailable for this language. Check macOS Dictation languages."
                .into(),
        ),
        Some(3) => Err(
            "Allow Microphone and Speech Recognition in System Settings > Privacy & Security."
                .into(),
        ),
        Some(4) => Err("Microphone unavailable. Check the input device.".into()),
        Some(5) => Err("No speech recognized. Try again.".into()),
        Some(6) => Err("Cancelled".into()),
        _ => Err("On-device dictation failed. Check macOS permissions.".into()),
    }
}
