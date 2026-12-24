//! Moving files between the person's folders, the job folder and the editor.
use super::{Engine, digest, id, message, read, write_new};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use cl_craft::package::snapshot;
use cl_types::{Job, Result};
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::fs;
use std::path::{Path, PathBuf};

pub(super) const LETTERHEAD: &str = "letterhead.docx";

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

pub(super) fn encode(bytes: &[u8]) -> String {
    STANDARD.encode(bytes)
}

pub(super) fn decode(text: &str) -> Result<Vec<u8>> {
    if text.len() > 180 * 1024 * 1024 {
        return Err("File exceeds 128 MiB.".into());
    }
    STANDARD
        .decode(text)
        .map_err(|_| "The editor returned an unreadable file".into())
}

/// Template drafts mark their headings with # in the job record. Carry each
/// marker to the same line, or to the same text when lines have moved.
pub(super) fn keep_markers(old: &str, lines: &[String]) -> String {
    let split = |line: &str| -> (String, String) {
        let text = line.trim_start_matches('#');
        if text.len() < line.len() && text.starts_with(' ') {
            (
                line[..line.len() - text.len()].into(),
                text.trim_start().into(),
            )
        } else {
            (String::new(), line.into())
        }
    };
    let old: Vec<_> = old.split('\n').map(split).collect();
    let aligned = old.len() == lines.len();
    let mut marked: VecDeque<_> = old.iter().filter(|(m, _)| !m.is_empty()).collect();
    lines
        .iter()
        .enumerate()
        .map(|(i, line)| {
            let marker = if aligned {
                old[i].0.as_str()
            } else if let Some(at) = marked.iter().position(|(_, text)| text == line) {
                marked.drain(..=at).next_back().map_or("", |(m, _)| m)
            } else {
                ""
            };
            if marker.is_empty() || line.is_empty() {
                line.clone()
            } else {
                format!("{marker} {line}")
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Replace a file in one step, so a crash leaves the old or the new version.
fn replace_file(path: &Path, bytes: &[u8]) -> Result<()> {
    let folder = path.parent().ok_or("Invalid folder")?;
    let part = folder.join(format!(".cowork-{}.tmp", id()));
    let done = (|| -> Result<()> {
        write_new(&part, bytes)?;
        if let Ok(meta) = fs::metadata(path) {
            fs::set_permissions(&part, meta.permissions())?;
        }
        fs::rename(&part, path)?;
        Ok(())
    })();
    if done.is_err() {
        let _ = fs::remove_file(&part);
    }
    done
}

/// An unused name beside the file, such as "Lease (backup).docx".
fn backup_name(path: &Path) -> Result<PathBuf> {
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or("Invalid filename")?;
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or_default();
    for n in 1..1000 {
        let tag = if n == 1 {
            "backup".into()
        } else {
            format!("backup {n}")
        };
        let name = path.with_file_name(format!("{stem} ({tag}).{ext}"));
        if !name.try_exists()? {
            return Ok(name);
        }
    }
    Err("Too many backups in that folder. Remove some and save again.".into())
}

impl Engine {
    /// Take the bytes the open editor saved. Unchanged bytes make no version.
    pub(super) fn sync(&mut self, job: Job, data: &Value) -> Result<Value> {
        if data["revision"] != job.revision {
            return Err("A newer version exists. Reopen the document.".into());
        }
        let bytes = decode(data["data"].as_str().ok_or("Missing file")?)?;
        if bytes == read(&self.path(&job)?)? {
            return Ok(json!(job));
        }
        self.commit(job, &bytes, "manual_edit")
    }

    /// Write the current version to the person's own file. The first version
    /// that was there is kept beside it, and every later one is in the job.
    pub(super) fn save_file(
        &mut self,
        mut job: Job,
        to: Option<&Path>,
        allow: bool,
    ) -> Result<Value> {
        let format = OfficeFormat::for_job(&job)?;
        let path: PathBuf = match (to, &job.origin) {
            (Some(path), _) => path.into(),
            (None, Some(path)) => path.into(),
            (None, None) => return Err("Choose where to save this document.".into()),
        };
        if OfficeFormat::from_path(&path)?.ext != format.ext {
            return Err(format!("Choose a .{} filename.", format.ext).into());
        }
        if path.starts_with(&self.base) {
            return Err("Choose a folder outside the app's own data.".into());
        }
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or("Invalid filename")?;
        if path.with_file_name(format!("~${}", name)).exists()
            || path
                .with_file_name(format!("~${}", name.chars().skip(2).collect::<String>()))
                .exists()
        {
            return Err(
                "This file is open in Microsoft Office. Close it there and save again.".into(),
            );
        }
        let bytes = read(&self.path(&job)?)?;
        let hash = digest(&bytes)?;
        let mut backup = None;
        if path.try_exists()? {
            let current = read(&path)?;
            let found = digest(&current)?;
            let ours = to.is_none() || job.origin.as_deref() == path.to_str();
            if ours && found != job.origin_hash {
                return Err(
                    "This file was changed outside Cowork Lite. Use Save as to keep both versions."
                        .into(),
                );
            }
            if found != hash {
                let lost = snapshot(&current, format.main)
                    .map(|s| {
                        Ok::<_, Box<dyn std::error::Error>>(
                            s.losses(&snapshot(&bytes, format.main)?),
                        )
                    })
                    .unwrap_or_else(|_| Ok(Vec::new()))?;
                if ours && !lost.is_empty() && !allow {
                    return Ok(json!({"losses":lost}));
                }
                // Content this job wrote itself is already in its history.
                let known = self.store.holds(&job.id, &found)?;
                let first = ours && self.store.first(&job.id)? == found;
                if !known || first {
                    let beside = backup_name(&path)?;
                    write_new(&beside, &current)?;
                    backup = beside
                        .file_name()
                        .and_then(|s| s.to_str())
                        .map(String::from);
                }
            }
        }
        replace_file(&path, &bytes)?;
        if digest(&read(&path)?)? != hash {
            return Err("The saved file could not be verified. Save again.".into());
        }
        job.origin = path.canonicalize()?.to_str().map(String::from);
        job.origin_hash = hash;
        job.saved = Some(job.revision.clone());
        if let Some(backup) = &backup {
            job.messages.push(message(
                "notice",
                &format!("Saved. The previous file is kept as {backup} in the same folder."),
            ));
        }
        self.store.save(&job, "", "job_save")?;
        Ok(json!({"job":job,"backup":backup}))
    }

    /// Keep a copy of the office's headed paper for new drafts.
    pub(super) fn set_letterhead(&mut self, path: &Path) -> Result<Value> {
        if OfficeFormat::from_path(path)?.ext != "docx" {
            return Err("Choose a Word file with your header and footer.".into());
        }
        let bytes = read(path)?;
        if !snapshot(&bytes, "word/document.xml")?.has_page_furniture() {
            return Err(
                "That Word file has no header or footer. Choose your office's headed paper.".into(),
            );
        }
        replace_file(&self.base.join(LETTERHEAD), &bytes)?;
        Ok(json!(true))
    }
}
