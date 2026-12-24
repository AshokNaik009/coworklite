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

/// Turn one recording into text on this computer. With Whisper downloaded the
/// sound goes to it through memory; otherwise macOS does the recognition.
pub fn listen(bin: &Path, arabic: bool, whisper: Option<&Path>) -> Result<String, String> {
    let Some(model) = whisper else {
        let text = capture(bin, if arabic { "ar-AE" } else { "en-US" })?;
        return String::from_utf8(text).map_err(|_| "Invalid transcript".into());
    };
    let sound = capture(bin, "record")?;
    transcribe(bin, &sound, arabic, model)
}

fn transcribe(bin: &Path, sound: &[u8], arabic: bool, model: &Path) -> Result<String, String> {
    let failed = |_| "Whisper could not read the recording. Try again.".to_string();
    let mut child = Command::new(bin.join("whisper-cli"))
        .arg("--model")
        .arg(model)
        .args(["--language", if arabic { "ar" } else { "en" }])
        .args([
            "--no-timestamps",
            "--no-prints",
            "--suppress-nst",
            // Reading from a pipe hides the text unless a format is named.
            "--output-txt",
            "--file",
            "-",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "Whisper is missing from this build. Run tools/build-whisper.sh.")?;
    child
        .stdin
        .take()
        .ok_or("Whisper did not start")?
        .write_all(sound)
        .map_err(failed)?;
    let output = child.wait_with_output().map_err(failed)?;
    if !output.status.success() {
        return Err("Whisper could not read the recording. Try again.".into());
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.is_empty() || text == "[BLANK_AUDIO]" {
        return Err("No speech recognized. Try again.".into());
    }
    Ok(text)
}

fn capture(bin: &Path, mode: &str) -> Result<Vec<u8>, String> {
    if !cfg!(target_os = "macos") {
        return Err("On-device dictation requires macOS in this build.".into());
    }
    let mut session = SESSION.lock().map_err(|_| "Voice unavailable")?;
    if session.is_some() {
        return Err("Already dictating".into());
    }
    let mut child = Command::new(bin.join("cowork-dictation"))
        .arg(mode)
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
        Some(0) => Ok(output.stdout),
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

#[cfg(test)]
mod tests {
    use super::*;

    /// CL_TEST_WHISPER names the model file, CL_TEST_SOUND a 16 kHz WAV of
    /// someone speaking English and saying the word "rent".
    #[test]
    #[ignore = "requires CL_TEST_WHISPER and CL_TEST_SOUND"]
    fn whisper_reads_a_recording_from_memory() {
        let path = |name| std::path::PathBuf::from(std::env::var_os(name).unwrap());
        let bin = Path::new(env!("CARGO_MANIFEST_DIR")).join("craft");
        let sound = std::fs::read(path("CL_TEST_SOUND")).unwrap();
        let text = transcribe(&bin, &sound, false, &path("CL_TEST_WHISPER")).unwrap();
        assert!(text.to_lowercase().contains("rent"), "{text}");
    }
}
