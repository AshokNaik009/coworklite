use crate::{EDITORS, Result, package::snapshot, probe};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::Path;

fn read(path: &Path) -> Result<Vec<u8>> {
    const MAX: u64 = 128 * 1024 * 1024;
    if !path.symlink_metadata()?.is_file() {
        return Err("expected a regular file, not a link".into());
    }
    let mut bytes = Vec::new();
    File::open(path)?.take(MAX + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX {
        return Err("file exceeds 128 MiB".into());
    }
    Ok(bytes)
}

fn save(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut file = File::create_new(path)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    Ok(())
}

fn one(bin: &Path, job: &Path, source: &Path) -> Result<Vec<String>> {
    let ext = source
        .extension()
        .and_then(|s| s.to_str())
        .ok_or("missing file extension")?
        .to_ascii_lowercase();
    let (name, main, open, save_as) = match ext.as_str() {
        "docx" => (
            "wordcraft",
            "word/document.xml",
            "open_document",
            "save_document",
        ),
        "xlsx" => (
            "gridcraft",
            "xl/workbook.xml",
            "open_workbook",
            "save_workbook",
        ),
        "pptx" => (
            "deckcraft",
            "ppt/presentation.xml",
            "open_presentation",
            "save_presentation",
        ),
        _ => return Err("expected docx, xlsx or pptx".into()),
    };
    let editor = EDITORS
        .iter()
        .find(|e| e.name == name)
        .ok_or("unknown editor")?;
    let root = job.join("work");
    fs::create_dir(&root)?;
    let input = root.join(format!("input.{ext}"));
    let output = root.join(format!("saved.{ext}"));
    // The editor's roots exclude both the original and the intake copy.
    let bytes = read(source)?;
    let mut hash = String::with_capacity(64);
    for byte in Sha256::digest(&bytes) {
        write!(hash, "{byte:02x}")?;
    }
    save(&job.join(format!("intake.{ext}")), &bytes)?;
    save(&job.join("sha256.txt"), hash.as_bytes())?;
    let before = snapshot(&bytes, main)?;
    save(&input, &bytes)?;
    drop(bytes);
    probe(editor, bin, &root, &[(open, &input), (save_as, &output)])?;
    let after = snapshot(&read(&output)?, main)?;
    let changes = before.changes(&after);
    let report = json!({"editor":name,"version":editor.version,"sha256":hash,"changes":changes});
    save(
        &job.join("report.json"),
        &serde_json::to_vec_pretty(&report)?,
    )?;
    Ok(changes)
}

pub fn run(bin: &Path, mut args: impl Iterator<Item = String>) -> Result<()> {
    let usage = "usage: cl-bench BIN_DIR roundtrip NEW_PRIVATE_DIR FILE...";
    let directory = args.next().ok_or(usage)?;
    let mut files = args.peekable();
    files.peek().ok_or(usage)?;
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(&directory)?;
    let root = fs::canonicalize(directory)?;
    let mut count = 0;
    for (index, source) in files.enumerate() {
        let id = index + 1;
        let job = root.join(format!("case-{id:02}"));
        fs::create_dir(&job)?;
        println!("Checking case {id}");
        let changes = one(bin, &job, Path::new(&source))?;
        if !changes.is_empty() {
            for change in changes {
                eprintln!("case {id}: {change}");
            }
            return Err("CONTENT_LOSS: stopped at first difference".into());
        }
        count += 1;
    }
    println!("No differences detected in {count} file(s)");
    Ok(())
}
