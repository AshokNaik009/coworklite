use super::{Engine, digest, field, id, message, read, write_new};
use cl_craft::package::snapshot;
use cl_types::{Job, Result};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

pub(super) struct OfficeFormat {
    pub ext: &'static str,
    pub main: &'static str,
    pub editor: &'static str,
}

impl OfficeFormat {
    pub fn from_path(path: &Path) -> Result<Self> {
        let (ext, main, editor) = match path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase()
            .as_str()
        {
            "docx" => ("docx", "word/document.xml", "wordcraft"),
            "xlsx" => ("xlsx", "xl/workbook.xml", "gridcraft"),
            "pptx" => ("pptx", "ppt/presentation.xml", "deckcraft"),
            _ => return Err("Choose a DOCX, XLSX or PPTX file.".into()),
        };
        Ok(Self { ext, main, editor })
    }
    pub fn for_job(job: &Job) -> Result<Self> {
        Self::from_path(Path::new(&job.document))
    }
}

pub(super) struct Handoff {
    job: String,
    revision: String,
    path: PathBuf,
    hash: String,
}

impl Engine {
    pub fn open_native(&mut self, data: &Value, hashes: [(&str, &str); 3]) -> Result<Value> {
        let job = self.store.job(field(data, "id")?)?;
        if data["revision"] != job.revision || self.handoff.is_some() {
            return Err("Finish the pending edit or reopen the latest version.".into());
        }
        let format = OfficeFormat::for_job(&job)?;
        let (_, hash) = hashes
            .iter()
            .find(|(name, _)| *name == format.editor)
            .ok_or("Unknown desktop editor")?;
        let exe = self
            .bin
            .join(format!("{}{}", format.editor, std::env::consts::EXE_SUFFIX));
        if hash.is_empty() || !exe.symlink_metadata().is_ok_and(|m| m.is_file()) {
            return Err(format!(
                "{} desktop is missing. Build the native editors and restart.",
                format.editor
            )
            .into());
        }
        let mut sha = Sha256::new();
        let mut file = File::open(&exe)?;
        let mut buf = vec![0; 1024 * 1024];
        loop {
            let n = file.read(&mut buf)?;
            if n == 0 {
                break;
            }
            sha.update(&buf[..n]);
        }
        let actual: String = sha.finalize().iter().map(|b| format!("{b:02x}")).collect();
        if actual != *hash {
            return Err(
                "Desktop editor changed since build. Rebuild with trusted binaries.".into(),
            );
        }
        self.pending = None;
        let prior = read(&self.path(&job)?)?;
        let copy = self
            .root(&job)?
            .join(format!("edit-{}.{}", id(), format.ext));
        write_new(&copy, &prior)?;
        cl_craft::desktop(&self.bin, format.editor, &copy)?;
        self.inspect_native(&job, copy, &prior)
    }

    fn inspect_native(&mut self, job: &Job, path: PathBuf, prior: &[u8]) -> Result<Value> {
        let bytes = read(&path)?;
        if bytes == prior {
            return Ok(Value::Null);
        }
        let format = OfficeFormat::for_job(job)?;
        let before = snapshot(prior, format.main)?;
        let after = snapshot(&bytes, format.main)?;
        let changes = before.changes(&after);
        self.handoff = Some(Handoff {
            job: job.id.clone(),
            revision: job.revision.clone(),
            path,
            hash: digest(&bytes)?,
        });
        Ok(json!({"changes":changes}))
    }

    pub(super) fn accept_native(&mut self, mut job: Job, data: &Value) -> Result<Value> {
        let pending = self.handoff.as_ref().ok_or("No desktop changes pending.")?;
        if pending.job != job.id {
            return Err("Wrong job for the desktop edit.".into());
        }
        if data["allow"] != true {
            self.handoff = None;
            return Ok(json!(job));
        }
        if pending.revision != job.revision {
            return Err("A newer revision exists. Desktop changes not applied.".into());
        }
        let bytes = read(&pending.path)?;
        if digest(&bytes)? != pending.hash {
            return Err("Desktop file changed after review. Reopen it before saving.".into());
        }
        let format = OfficeFormat::for_job(&job)?;
        let package = snapshot(&bytes, format.main)?;
        if format.ext == "docx" {
            let lines = package.paragraphs()?;
            if !job.source.is_empty() && lines.len() != job.source.split('\n').count() {
                return Err("Paragraph count changed. Cannot align the translation safely.".into());
            }
            let old: Vec<_> = job.body.split('\n').collect();
            job.body = lines
                .iter()
                .enumerate()
                .map(|(i, line)| {
                    let marker = if old.len() == lines.len() && old[i].starts_with("## ") {
                        "## "
                    } else if old.len() == lines.len() && old[i].starts_with("# ") {
                        "# "
                    } else {
                        ""
                    };
                    format!("{marker}{line}")
                })
                .collect::<Vec<_>>()
                .join("\n");
            Self::refresh_findings(&mut job)?;
        } else {
            job.body = package.outline();
        }
        job.previous = Some(job.revision.clone());
        job.revision = id();
        job.messages.push(message(
            "assistant",
            "Saved the desktop editor changes as a new version.",
        ));
        write_new(
            &self
                .root(&job)?
                .join(format!("{}.{}", job.revision, format.ext)),
            &bytes,
        )?;
        self.store.save(&job, &pending.hash, "native_edit")?;
        self.handoff = None;
        Ok(json!(job))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Cursor, Write};
    use zip::{ZipWriter, write::SimpleFileOptions};

    fn package(ext: &str, text: &str) -> Result<Vec<u8>> {
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        let options = SimpleFileOptions::default();
        if ext == "xlsx" {
            zip.start_file("xl/workbook.xml", options)?;
            write!(zip, "<workbook><sheet name=\"{text}\"/></workbook>")?;
        } else {
            zip.start_file("ppt/presentation.xml", options)?;
            write!(zip, "<presentation/>")?;
            zip.start_file("ppt/slides/slide1.xml", options)?;
            write!(zip, "<slide><p><t>{text}</t></p></slide>")?;
        }
        Ok(zip.finish()?.into_inner())
    }

    #[test]
    fn docx_intake_is_byte_exact_without_an_editor_or_title() -> Result<()> {
        let base = std::env::temp_dir().join(id());
        let mut engine = Engine::open(&base, &base)?;
        let mut archive = ZipWriter::new(Cursor::new(Vec::new()));
        archive.start_file("word/document.xml", SimpleFileOptions::default())?;
        write!(
            archive,
            "<document><body><p><r><t>Existing text</t></r></p></body></document>"
        )?;
        archive.start_file("word/header1.xml", SimpleFileOptions::default())?;
        write!(archive, "<hdr><p><t>Office</t></p></hdr>")?;
        let bytes = archive.finish()?.into_inner();
        let path = base.join("Existing contract.DOCX");
        write_new(&path, &bytes)?;
        let imported = engine.call("document_add", json!({}), Some(&path))?;
        assert_eq!(imported["title"], "Existing contract");
        assert_eq!(imported["body"], "Existing text");
        let key = json!({"id":imported["id"],"revision":imported["revision"]});
        engine.call("job_delete", key.clone(), None)?;
        assert!(engine.call("job_get", key.clone(), None).is_err());
        engine.call("job_restore", key.clone(), None)?;
        let output = base.join("Reopened.docx");
        engine.call("job_export", key, Some(&output))?;
        assert_eq!(read(&output)?, bytes);
        assert_eq!(read(&path)?, bytes);
        Ok(())
    }

    #[test]
    fn native_edits_require_review_and_restore_the_import() -> Result<()> {
        let base = std::env::temp_dir().join(id());
        let mut engine = Engine::open(&base, &base)?;
        for ext in ["xlsx", "pptx"] {
            let source = base.join(format!("original.{ext}"));
            let original = package(ext, "Original")?;
            write_new(&source, &original)?;
            let created = engine.call("document_add", json!({"title":"Draft"}), Some(&source))?;
            let job: Job = serde_json::from_value(created)?;
            let key = json!({"id":job.id,"allow":true});
            let copy = engine.root(&job)?.join(format!("edit.{ext}"));
            let edited = package(ext, "Edited")?;
            write_new(&copy, &edited)?;
            engine.inspect_native(&job, copy.clone(), &original)?;
            assert_eq!(read(&engine.path(&job)?)?, original);
            std::fs::write(&copy, &original)?;
            assert!(engine.call("native_decide", key.clone(), None).is_err());
            std::fs::write(&copy, &edited)?;
            let changed = engine.call("native_decide", key.clone(), None)?;
            assert!(changed["body"].as_str().unwrap().contains("Edited"));
            let export = base.join(format!("draft.{ext}"));
            engine.call("job_export", key.clone(), Some(&export))?;
            assert_eq!(read(&export)?, edited);
            assert_eq!(
                engine.call("run_undo", key, None)?["revision"],
                job.revision
            );
            assert_eq!(read(&source)?, original);
        }
        Ok(())
    }
}
