use cl_types::Result;
use minisign_verify::{PublicKey, Signature};
use reqwest::blocking::Client;
use reqwest::header::{CONTENT_RANGE, RANGE};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

// Developer builds use a reviewed, compile-time allowlist. No mutable JSON
// or environment variable can select a different hash.
const WEIGHTS: [(&str, &str, u64, &str); 5] = [
    (
        "reader",
        "gemma-4-E4B-it-qat-UD-Q4_K_XL.gguf",
        4215695776,
        "df0fd4ee07072c607c29a0a1cb4f98918426cca12f45a2776bdd6ee6d09a4de3",
    ),
    (
        "vision",
        "mmproj-F16.gguf",
        990372672,
        "6a255159ee4b01b304f633a57f017dd7d5a69d30fff52abb2614bf0813cef034",
    ),
    (
        "doer",
        "Qwen3.5-9B-Q4_K_M.gguf",
        5680522464,
        "03b74727a860a56338e042c4420bb3f04b2fec5734175f4cb9fa853daf52b7e8",
    ),
    (
        "large",
        "Qwen3.5-27B-Q4_K_M.gguf",
        16740812704,
        "84b5f7f112156d63836a01a69dc3f11a6ba63b10a23b8ca7a7efaf52d5a2d806",
    ),
    (
        "speech",
        "ggml-medium.bin",
        1533763059,
        "6c14d5adee5f86394037b4e4e8b59f1673b6cee10e3cf0b11bbdbee79c156208",
    ),
];

pub fn directory(base: &Path) -> PathBuf {
    if let Some(path) = std::env::var_os("CL_MODEL_DIR") {
        return path.into();
    }
    if cfg!(debug_assertions) {
        let staged = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../coworklite-models/staging");
        if staged.is_dir() {
            return staged;
        }
    }
    base.join("models")
}

pub fn inventory(dir: &Path) -> Value {
    Value::Array(
        WEIGHTS
            .iter()
            .map(|(role, name, size, _)| {
                let file = dir.join(name);
                let part = dir.join(format!("{name}.part"));
                let meta = file.symlink_metadata().ok();
                let downloaded = meta
                    .as_ref()
                    .or(part.symlink_metadata().ok().as_ref())
                    .map_or(0, |m| m.len());
                let state = match meta {
                    Some(m) if m.is_file() && m.len() == *size => "Downloaded",
                    Some(_) => "Invalid file",
                    None if downloaded > 0 => "Partial",
                    None => "Not installed",
                };
                json!({"role":role,"size":size,"downloaded":downloaded,"state":state})
            })
            .collect(),
    )
}

/// The file of a model that has been downloaded. Installing checked its hash.
pub fn installed(dir: &Path, role: &str) -> Option<PathBuf> {
    let (_, name, size, _) = WEIGHTS.iter().find(|w| w.0 == role)?;
    let file = dir.join(name);
    let meta = file.symlink_metadata().ok()?;
    (meta.is_file() && meta.len() == *size).then_some(file)
}

fn copy_exact(mut input: impl Read, mut output: impl Write, remaining: u64) -> Result<()> {
    let written = std::io::copy(&mut input.by_ref().take(remaining), &mut output)?;
    if written != remaining || input.read(&mut [0])? != 0 {
        return Err("Unexpected model length".into());
    }
    Ok(())
}

fn transfer(client: &Client, url: &str, file: &mut File, size: u64) -> Result<()> {
    let offset = file.metadata()?.len();
    if offset == size {
        return Ok(());
    }
    if offset > size {
        return Err("Partial file exceeds expected size".into());
    }
    let mut request = client.get(url);
    if offset != 0 {
        request = request.header(RANGE, format!("bytes={offset}-"));
    }
    let response = request
        .send()
        .map_err(|_| "Connection failed. Retry or install from file.")?;
    let remaining = match response.status().as_u16() {
        206 if response
            .headers()
            .get(CONTENT_RANGE)
            .and_then(|v| v.to_str().ok())
            == Some(&format!("bytes {offset}-{}/{size}", size - 1)) =>
        {
            size - offset
        }
        200 => {
            file.set_len(0)?;
            size
        }
        _ => return Err("Model server refused the requested range.".into()),
    };
    copy_exact(response, file, remaining)
}

pub fn install(dir: &Path, role: &str, source: Option<&Path>) -> Result<()> {
    let (_, name, size, hash) = WEIGHTS
        .iter()
        .find(|w| w.0 == role)
        .ok_or("Unknown model")?;
    let upstream = match role {
        "reader" | "vision" => {
            "unsloth/gemma-4-E4B-it-qat-GGUF/resolve/8c5a9e4fd5482e2be20fe0bf013b4c262a8f4265"
        }
        "doer" => "unsloth/Qwen3.5-9B-GGUF/resolve/3885219b6810b007914f3a7950a8d1b469d598a5",
        "large" => "unsloth/Qwen3.5-27B-GGUF/resolve/3221f178a6b842d04f1fb42f1c413534adcc0a6a",
        "speech" => "ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1",
        _ => return Err("Unknown model".into()),
    };
    fs::create_dir_all(dir)?;
    let dest = dir.join(name);
    if dest.try_exists()? {
        return Err("Already installed. Verify the existing file instead.".into());
    }
    if let Some(path) = source {
        let meta = path.symlink_metadata()?;
        if !meta.is_file() || meta.len() != *size {
            return Err("Select the matching model file.".into());
        }
    }
    let part = dir.join(format!("{name}.part"));
    if let Ok(meta) = part.symlink_metadata() {
        if !meta.is_file() || source.is_some() {
            return Err("Existing partial file. Resume the download instead.".into());
        }
        #[cfg(unix)]
        if std::os::unix::fs::MetadataExt::nlink(&meta) != 1 {
            return Err("Unsafe partial file".into());
        }
    }
    let mut file = OpenOptions::new().append(true).create(true).open(&part)?;
    file.try_lock()
        .map_err(|_| "Model transfer already in progress")?;
    let needed = size.saturating_sub(file.metadata()?.len()) + 500_000_000;
    if fs2::available_space(dir)? < needed {
        return Err(format!("Need {} MB free.", needed.div_ceil(1_000_000)).into());
    }
    if let Some(path) = source {
        copy_exact(File::open(path)?, &mut file, *size)?;
    } else {
        let url = format!("https://huggingface.co/{upstream}/{name}");
        let client = Client::builder()
            .https_only(true)
            .connect_timeout(Duration::from_secs(20))
            .timeout(Duration::from_secs(14400))
            .build()?;
        for attempt in 0..=3 {
            match transfer(&client, &url, &mut file, *size) {
                Ok(()) => break,
                Err(e) if attempt == 3 => return Err(e),
                Err(_) => std::thread::sleep(Duration::from_secs(1 << attempt)),
            }
        }
    }
    file.sync_all()?;
    if let Err(e) = verify(&part, *size, hash) {
        let rejected = dir.join(format!(
            "{name}.rejected-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_nanos()
        ));
        fs::rename(&part, rejected)?;
        return Err(e);
    }
    fs::hard_link(&part, dest)?;
    fs::remove_file(part)?;
    Ok(())
}

pub fn weight(dir: &Path, role: &str) -> Result<PathBuf> {
    let (_, name, size, hash) = WEIGHTS
        .iter()
        .find(|w| w.0 == role)
        .ok_or("Unknown local model")?;
    let file = dir.canonicalize()?.join(name);
    verify(&file, *size, hash)?;
    Ok(file)
}

fn verify(file: &Path, size: u64, hash: &str) -> Result<()> {
    let meta = file.symlink_metadata().map_err(|_| "Model not installed")?;
    if !meta.is_file() || meta.len() != size {
        return Err("Wrong model size or unsafe file".into());
    }
    let mut input = File::open(file)?;
    let mut buf = vec![0; 1024 * 1024];
    let mut digest = Sha256::new();
    loop {
        let read = input.read(&mut buf)?;
        if read == 0 {
            break;
        }
        digest.update(&buf[..read]);
    }
    for (i, b) in digest.finalize().iter().enumerate() {
        if u8::from_str_radix(hash.get(2 * i..2 * i + 2).ok_or("Invalid weight hash")?, 16)? != *b {
            return Err("Model SHA-256 mismatch".into());
        }
    }
    Ok(())
}

pub fn verified_manifest(bytes: &[u8], signature: &str) -> Result<Value> {
    let public = option_env!("CL_MODEL_PUBLIC_KEY").ok_or("No model signing key configured")?;
    PublicKey::from_base64(public)?.verify(bytes, &Signature::decode(signature)?, false)?;
    let data: Value = serde_json::from_slice(bytes)?;
    if data["schema"] != 1 || data["files"].as_array().is_none_or(Vec::is_empty) {
        return Err("Unsupported model manifest".into());
    }
    Ok(data)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;

    #[test]
    fn resumes_only_at_the_expected_offset_and_checks_digest() -> Result<()> {
        let path = std::env::temp_dir().join(format!("cowork-model-{}.part", std::process::id()));
        let mut file = OpenOptions::new()
            .create_new(true)
            .append(true)
            .open(&path)?;
        file.write_all(b"a")?;
        let client = Client::builder().no_proxy().build()?;
        for (status, content, success) in [
            (
                "206 Partial Content\r\nContent-Range: bytes 0-1/3",
                "ab",
                false,
            ),
            (
                "206 Partial Content\r\nContent-Range: bytes 1-2/3",
                "bc",
                true,
            ),
            ("200 OK", "abc", true),
        ] {
            file.set_len(1)?;
            let listener = TcpListener::bind("127.0.0.1:0")?;
            let url = format!("http://{}", listener.local_addr()?);
            let server = std::thread::spawn(move || {
                let (mut stream, _) = listener.accept().unwrap();
                let lines = BufReader::new(&stream)
                    .lines()
                    .map_while(std::result::Result::ok)
                    .take_while(|s| !s.is_empty())
                    .collect::<Vec<_>>();
                assert!(
                    lines
                        .iter()
                        .any(|s| s.eq_ignore_ascii_case("Range: bytes=1-"))
                );
                write!(
                    stream,
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{content}",
                    content.len()
                )
                .unwrap();
            });
            assert_eq!(transfer(&client, &url, &mut file, 3).is_ok(), success);
            server.join().unwrap();
            if success {
                verify(
                    &path,
                    3,
                    "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
                )?;
                assert!(verify(&path, 3, &"0".repeat(64)).is_err());
            } else {
                assert_eq!(fs::read(&path)?, b"a");
            }
        }
        fs::remove_file(path)?;
        Ok(())
    }
}
