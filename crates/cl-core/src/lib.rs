mod library;
mod native;
use native::OfficeFormat;

use cl_craft::{WordAction, package::snapshot, word};
use cl_store::Store;
use cl_types::{Job, Message, Result, Skill, Template};
use library::field;
use regex::Regex;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use uuid::Uuid;

pub struct Engine {
    store: Store,
    base: PathBuf,
    bin: PathBuf,
    pending: Option<(String, String, String, Edit)>,
    handoff: Option<native::Handoff>,
    #[cfg(feature = "local")]
    active_model: Option<String>,
}

static STOPPED: AtomicBool = AtomicBool::new(false);
pub fn shutdown() {
    stop();
    #[cfg(feature = "local")]
    cl_llm::local::shutdown();
}
pub fn stop() {
    STOPPED.store(true, Ordering::Release);
    #[cfg(feature = "local")]
    cl_llm::local::cancel();
}

#[cfg(feature = "local")]
pub fn load_verified(dir: &Path, role: &str) -> Result<String> {
    cl_llm::local::load(role, cl_models::weight(dir, role)?)
}

enum Edit {
    Manual(Vec<String>),
    Replace(String, String),
    Format(Vec<String>, u8),
    Rewrite(String, String),
    Translate,
}

fn id() -> String {
    Uuid::now_v7().to_string()
}

// Resolve the labelled code, never a bare prefix that might also occur in prose.
fn reference(body: &str, phrase: &str, to: &str) -> Result<Option<(String, String)>> {
    let pattern = Regex::new(
        r"(?i)^(?:the\s+)?(?:reference|rerence|refrence|referance|ref)(?:\s+(?:number|no\.?|code|prefix))?(?:\s+(?:(?:from|ro|to)\s+)?([a-z0-9_-]+))?$",
    )?;
    let Some(parts) = pattern.captures(phrase) else {
        return Ok(None);
    };
    let label = Regex::new(
        r"(?im)^\s*(?:reference|ref)(?:\s+(?:number|no\.?|code))?\s*[:#]\s*([a-z0-9_-]+)",
    )?;
    let mut codes = label.captures_iter(body);
    let code = codes
        .next()
        .ok_or("No labelled reference. Use Replace OLD with NEW.")?[1]
        .to_string();
    if codes.any(|c| c[1] != code) || !Regex::new(r"^[A-Za-z0-9_-]+$")?.is_match(to) {
        return Err("Specify a single reference with Replace OLD with NEW.".into());
    }
    let old = parts.get(1).map_or(code.as_str(), |m| m.as_str());
    let suffix = code.get(old.len()..).ok_or("Reference does not match")?;
    if !code[..old.len()].eq_ignore_ascii_case(old)
        || (!suffix.is_empty() && !suffix.starts_with(['-', '_']))
    {
        return Err("Reference does not match. Check the prefix or enter the full code.".into());
    }
    let token = Regex::new(&format!(
        r"(?m)(?:^|[^a-zA-Z0-9_-]){}(?:$|[^a-zA-Z0-9_-])",
        regex::escape(&code)
    ))?;
    if token.find_iter(body).count() != body.matches(&code).count() {
        return Err("Reference overlaps another code. Use manual edit.".into());
    }
    Ok(Some((code.clone(), format!("{to}{suffix}"))))
}

fn digest(bytes: &[u8]) -> Result<String> {
    let mut s = String::new();
    for byte in Sha256::digest(bytes) {
        write!(s, "{byte:02x}")?;
    }
    Ok(s)
}

fn read(path: &Path) -> Result<Vec<u8>> {
    if !path.symlink_metadata()?.is_file() {
        return Err("Links are not supported.".into());
    }
    let mut bytes = Vec::new();
    File::open(path)?
        .take(128 * 1024 * 1024 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > 128 * 1024 * 1024 {
        return Err("File exceeds 128 MiB.".into());
    }
    Ok(bytes)
}

fn write_new(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut f = File::create_new(path)?;
    f.write_all(bytes)?;
    f.sync_all()?;
    Ok(())
}

fn message(role: &str, text: &str) -> Message {
    Message {
        role: role.into(),
        text: text.into(),
    }
}

impl Engine {
    pub fn check_editors(bin: &Path, expected: [(&str, &str); 3]) -> Result<()> {
        for (name, hash) in expected {
            let path = bin.join(format!("{name}-cli{}", std::env::consts::EXE_SUFFIX));
            if hash.is_empty() || digest(&read(&path)?)? != hash {
                return Err(format!(
                    "Missing or changed {name} executable. Rebuild with trusted Craft binaries."
                )
                .into());
            }
        }
        Ok(())
    }
    pub fn open(base: &Path, bin: &Path) -> Result<Self> {
        fs::create_dir_all(base)?;
        let base = base.canonicalize()?;
        let store = Store::open(&base.join("office.sqlite"))?;
        let (templates, skill) = library::defaults()?;
        if store.list("template")?.is_empty() {
            for t in templates {
                store.add("template", &t.id, json!(t))?;
            }
        }
        if store.list("skill")?.is_empty() {
            store.add("skill", &skill.id, json!(skill))?;
        }
        Ok(Self {
            store,
            base,
            bin: bin.canonicalize()?,
            pending: None,
            handoff: None,
            #[cfg(feature = "local")]
            active_model: None,
        })
    }

    #[cfg(feature = "local")]
    fn ensure_loaded(&mut self, role: &str) -> Result<()> {
        if self.active_model.as_deref() != Some(role) {
            self.active_model = None;
            let dir = cl_models::directory(&self.base);
            load_verified(&dir, role)?;
            self.active_model = Some(role.into());
        }
        Ok(())
    }

    fn root(&self, job: &Job) -> Result<PathBuf> {
        let dir = self.base.join(&job.id);
        if dir.canonicalize()? != dir {
            return Err("Invalid job folder".into());
        }
        Ok(dir)
    }

    fn path(&self, job: &Job) -> Result<PathBuf> {
        let extension = OfficeFormat::for_job(job)?.ext;
        let path = self
            .root(job)?
            .join(format!("{}.{extension}", job.revision));
        if path.canonicalize()? != path {
            return Err("Invalid document path".into());
        }
        let (_, hash) = self.store.version(&job.id, &job.revision)?;
        if digest(&read(&path)?)? != hash {
            return Err("File changed outside the app. Import a fresh copy.".into());
        }
        Ok(path)
    }

    fn library_item(&self, kind: &str, id: &str) -> Result<Value> {
        self.store
            .list(kind)?
            .into_iter()
            .find(|item| item["id"] == id)
            .ok_or_else(|| "Library item not found".into())
    }

    fn persist_new(&mut self, job: &Job, output: &Path, action: &str) -> Result<Value> {
        let bytes = read(output)?;
        let after = snapshot(&bytes, "word/document.xml")?;
        let plain = |s: &str| {
            s.lines()
                .map(|line| line.trim_start_matches('#').trim())
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join("\n")
        };
        if plain(&after.paragraphs()?.join("\n")) != plain(&job.body) {
            return Err(
                "Saved text differs from the requested draft. The prior file is unchanged.".into(),
            );
        }
        self.store.save(job, &digest(&bytes)?, action)?;
        Ok(json!(job))
    }

    fn create(&mut self, data: &Value, source: Option<&Path>) -> Result<Value> {
        let mut job = Job {
            id: id(),
            title: match source {
                Some(path) if data["title"].as_str().unwrap_or_default().trim().is_empty() => path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("Imported document")
                    .chars()
                    .take(100)
                    .collect(),
                _ => field(data, "title")?.into(),
            },
            client: data["client"].as_str().unwrap_or_default().trim().into(),
            document: String::new(),
            body: String::new(),
            status: "intake".into(),
            revision: id(),
            previous: None,
            skill: "uae-lease-clause".into(),
            cloud: false,
            model: String::new(),
            source: String::new(),
            findings: vec![],
            messages: vec![],
        };
        if job.title.chars().count() > 100 || job.client.chars().count() > 100 {
            return Err("Use shorter job and client names.".into());
        }
        let format = match source {
            Some(path) => OfficeFormat::from_path(path)?,
            None if data["blank"] == "xlsx" => OfficeFormat::from_path(Path::new("blank.xlsx"))?,
            None if data["blank"] == "pptx" => OfficeFormat::from_path(Path::new("blank.pptx"))?,
            None => OfficeFormat::from_path(Path::new("template.docx"))?,
        };
        job.document = format!("{}.{}", job.title, format.ext);
        let root = self.base.join(&job.id);
        fs::create_dir(&root)?;
        let out = root.join(format!("{}.{}", job.revision, format.ext));
        if source.is_none() && format.ext != "docx" {
            cl_craft::blank(&self.bin, &root, &out)?;
            let bytes = read(&out)?;
            job.body = snapshot(&bytes, format.main)?.outline();
            self.store.save(&job, &digest(&bytes)?, "job_create")?;
            return Ok(json!(job));
        }
        if let Some(source) = source {
            let bytes = read(source)?;
            let before = snapshot(&bytes, format.main)?;
            job.body = if format.ext == "docx" {
                before.paragraphs()?.join("\n")
            } else {
                before.outline()
            };
            // Opening a file must not require a lossless conversion through an editor.
            let hash = digest(&bytes)?;
            let intake = root.join(format!("intake.{}", format.ext));
            write_new(&intake, &bytes)?;
            write_new(&root.join("intake.sha256"), hash.as_bytes())?;
            write_new(&out, &bytes)?;
            self.store.save(&job, &hash, "job_create")?;
            return Ok(json!(job));
        } else {
            let template: Template =
                serde_json::from_value(self.library_item("template", field(data, "template")?)?)?;
            job.body = library::fill(&template, &data["values"])?;
            word(
                &self.bin,
                &root,
                None,
                WordAction::Create(&job.body),
                Some(&out),
            )?;
        }
        self.persist_new(&job, &out, "job_create")
    }

    fn plan(&mut self, job: &Job, request: &str) -> Result<Value> {
        self.pending = None;
        let lower = request.to_lowercase();
        let replace = Regex::new(
            r#"(?i)^(?:replace|change)\s+(.+?)\s+(?:with|to)\s+(.+?)(?:\s+everywhere)?$"#,
        )?;
        let (edit, description) = if lower.starts_with("translate") || lower.starts_with("ترجم")
        {
            if !job.source.is_empty() {
                return Err(
                    "This draft has already been translated. Undo to the English version first."
                        .into(),
                );
            }
            if self.root(job)?.join("intake.docx").exists() {
                return Err("Only template drafts support translation in this build. Imported Word parts must be preserved.".into());
            }
            if !job.cloud && !cfg!(feature = "local") {
                return Err(
                    "Translation needs an enabled provider for this job. No text has been sent."
                        .into(),
                );
            }
            (
                Edit::Translate,
                format!(
                    "Translate {} paragraphs to Arabic with {}. The English version will be retained.",
                    job.body.lines().filter(|l| !l.is_empty()).count(),
                    if job.cloud {
                        cl_llm::PROVIDER
                    } else {
                        "the local Reader (draft quality)"
                    }
                ),
            )
        } else if let Some(m) = replace.captures(request) {
            let mut from = m[1].trim_matches(['"', '“', '”']).to_owned();
            let mut to = m[2].trim_matches(['"', '“', '”']).to_owned();
            if let Some(pair) = reference(&job.body, &from, &to)? {
                (from, to) = pair;
            }
            if from.eq_ignore_ascii_case("the rent") || from.eq_ignore_ascii_case("rent") {
                let money = Regex::new(r"AED\s+[0-9][0-9,.]*[0-9]")?;
                let matches: Vec<_> = money.find_iter(&job.body).collect();
                if matches.len() != 1 {
                    return Err("Specify the exact amount to replace.".into());
                }
                from = matches[0].as_str().into();
            }
            if from.is_empty() || from == to || to.is_empty() || to.len() > 512 {
                return Err("Specify two different, nonempty values.".into());
            }
            let locations: Vec<_> = job
                .body
                .lines()
                .enumerate()
                .filter(|(_, s)| s.contains(&from))
                .map(|(i, s)| format!("Paragraph {}: {}", i + 1, s))
                .collect();
            if locations.is_empty() {
                return Err("No exact matches in this document.".into());
            }
            let text = format!(
                "Replace “{from}” with “{to}” in {} place(s).\n{}",
                job.body.matches(&from).count(),
                locations.join("\n")
            );
            (Edit::Replace(from, to), text)
        } else if lower.contains("heading") && lower.contains("bold") {
            let size = Regex::new(r"\b([0-9]{1,3})\s*(?:pt|point)")?
                .captures(&lower)
                .and_then(|m| m[1].parse::<u8>().ok())
                .unwrap_or(14);
            let headings: Vec<_> = job
                .body
                .lines()
                .filter_map(|s| s.strip_prefix("## ").map(String::from))
                .collect();
            if headings.is_empty() || !(8..=72).contains(&size) {
                return Err(
                    "Choose a template with section headings and a size from 8 to 72 pt.".into(),
                );
            }
            let text = format!("Make {} headings bold at {size} pt.", headings.len());
            (Edit::Format(headings, size), text)
        } else if let Some(m) =
            Regex::new(r"(?i)^rewrite paragraph (\d+) as (.+)$")?.captures(request)
        {
            let n = m[1].parse::<usize>()?;
            let from = job
                .body
                .lines()
                .nth(n.checked_sub(1).ok_or("Number paragraphs from 1")?)
                .ok_or("Paragraph not found")?;
            if from.is_empty() || from.starts_with('#') || job.body.matches(from).count() != 1 {
                return Err("Choose one unique body paragraph.".into());
            }
            (
                Edit::Rewrite(from.into(), m[2].into()),
                format!("Track a change to paragraph {n}:\n{}", &m[2]),
            )
        } else {
            return Err("Try “Replace AED 5,000 with AED 6,000”, “Make all headings bold and 14 point”, or “Rewrite paragraph 5 as …”.".into());
        };
        self.pending = Some((job.id.clone(), job.revision.clone(), request.into(), edit));
        Ok(json!({"description":description}))
    }

    fn apply(&mut self, mut job: Job, allow: bool) -> Result<Value> {
        let (job_id, rev, request, edit) = self.pending.take().ok_or("No pending plan")?;
        if job_id != job.id || rev != job.revision {
            return Err("Draft changed. Rehearse again.".into());
        }
        if !allow {
            return Ok(json!(job));
        }
        let root = self.root(&job)?;
        let input = self.path(&job)?;
        if root.join("intake.docx").exists() && !matches!(edit, Edit::Manual(_)) {
            let check = root.join(format!("check-{}.docx", id()));
            word(
                &self.bin,
                &root,
                Some(&input),
                WordAction::Copy,
                Some(&check),
            )?;
            let original = snapshot(&read(&input)?, "word/document.xml")?;
            let changes = original.changes(&snapshot(&read(&check)?, "word/document.xml")?);
            if !changes.is_empty() {
                return Err(format!(
                    "Edit stopped: WordCraft could not preserve the document. {}",
                    changes.join("; ")
                )
                .into());
            }
        }
        job.previous = Some(job.revision.clone());
        job.revision = id();
        let output = root.join(format!("{}.docx", job.revision));
        STOPPED.store(false, Ordering::Release);
        let mut expected = None;
        let before;
        let action = match &edit {
            Edit::Manual(lines) => {
                let mut package = snapshot(&read(&input)?, "word/document.xml")?;
                before = package.paragraphs()?.to_vec();
                let old: Vec<_> = job.body.split('\n').collect();
                if old.len() != lines.len() || before.len() != lines.len() {
                    return Err(
                        "The document layout does not match the editor. No changes saved.".into(),
                    );
                }
                let mut body = Vec::new();
                for ((original, actual), new) in old.iter().zip(&before).zip(lines) {
                    if new.contains('\r') || (!job.source.is_empty() && new.contains('\n')) {
                        return Err("Keep translated paragraphs aligned with their source.".into());
                    }
                    let marker = original
                        .strip_suffix(actual)
                        .ok_or("Cannot safely match this paragraph to the Word file.")?;
                    body.push(format!("{marker}{new}"));
                }
                if lines == &before {
                    return Err("No changes to save.".into());
                }
                job.body = body.join("\n");
                package
                    .expect_paragraphs(lines.join("\n").split('\n').map(String::from).collect())?;
                expected = Some(package);
                WordAction::Manual(&before, lines)
            }
            Edit::Replace(a, b) => {
                job.body = job.body.replace(a, b);
                WordAction::Replace(a, b)
            }
            Edit::Format(lines, size) => WordAction::Headings(lines.clone(), *size),
            Edit::Rewrite(a, b) => {
                job.body = job.body.replacen(a, b, 1);
                WordAction::Rewrite(a, b)
            }
            Edit::Translate => {
                if job.cloud && job.model.is_empty() {
                    return Err("No active translation provider".into());
                }
                #[cfg(feature = "local")]
                if !job.cloud {
                    self.ensure_loaded("reader")?;
                }
                let skill: Skill = serde_json::from_value(self.library_item("skill", &job.skill)?)?;
                let mut translated = Vec::new();
                for (index, line) in job.body.lines().enumerate() {
                    let text = line.trim_start_matches('#').trim();
                    if text.is_empty() {
                        translated.push(String::new());
                        continue;
                    }
                    if STOPPED.load(Ordering::Acquire) {
                        return Err("Translation cancelled. The draft is unchanged.".into());
                    }
                    let target =
                        cl_llm::translate(job.cloud.then_some(job.model.as_str()), &skill, text)
                            .map_err(|e| format!("Paragraph {}: {e}", index + 1))?;
                    translated.push(format!(
                        "{}{target}",
                        &line[..line.len() - line.trim_start_matches('#').trim_start().len()]
                    ));
                }
                if STOPPED.load(Ordering::Acquire) {
                    return Err("Translation cancelled. The draft is unchanged.".into());
                }
                job.source = std::mem::replace(&mut job.body, translated.join("\n"));
                job.status = "review".into();
                WordAction::Create(&job.body)
            }
        };
        let source = if matches!(edit, Edit::Translate) {
            None
        } else {
            Some(input.as_path())
        };
        word(&self.bin, &root, source, action, Some(&output))?;
        if let Some(expected) = expected {
            let changes = expected.changes(&snapshot(&read(&output)?, "word/document.xml")?);
            if !changes.is_empty() {
                return Err(format!(
                    "Word save did not match your edits. Previous version retained: {}",
                    changes.join("; ")
                )
                .into());
            }
        }
        Self::refresh_findings(&mut job)?;
        job.messages.push(message("user", &request));
        job.messages.push(message(
            "assistant",
            "Saved a new Word version. The previous file is available with Undo.",
        ));
        self.persist_new(&job, &output, "edit")
    }

    fn refresh_findings(job: &mut Job) -> Result<()> {
        if !job.source.is_empty() {
            job.findings.clear();
            for (i, (src, tgt)) in job.source.lines().zip(job.body.lines()).enumerate() {
                if src.trim().is_empty() {
                    continue;
                }
                for mut finding in cl_check::check_segment(src, tgt)? {
                    finding["paragraph"] = json!(i + 1);
                    job.findings.push(finding);
                }
            }
        }
        Ok(())
    }

    pub fn call(&mut self, cmd: &str, data: Value, path: Option<&Path>) -> Result<Value> {
        match cmd {
            "job_list" => {
                return Ok(
                    json!({"jobs":self.store.list("job")?,"templates":self.store.list("template")?,"skills":self.store.list("skill")?,"provider":cl_llm::PROVIDER,"local":cfg!(feature="local")}),
                );
            }
            "job_trash" => return Ok(json!(self.store.list("trash")?)),
            "job_delete" | "job_restore" => {
                let key = field(&data, "id")?;
                if self.handoff.is_some() {
                    return Err("Finish reviewing the desktop edit first.".into());
                }
                self.store
                    .trash(key, field(&data, "revision")?, cmd == "job_delete")?;
                if self.pending.as_ref().is_some_and(|(id, ..)| id == key) {
                    self.pending = None;
                }
                return Ok(Value::Null);
            }
            "template_create" => {
                let t = library::template(&data)?;
                self.store.add("template", &t.id, json!(t))?;
                return Ok(json!(t));
            }
            "skill_preview" | "skill_import" => {
                let s = library::skill(&data)?;
                if cmd == "skill_import" {
                    self.store.add("skill", &s.id, json!(s))?;
                }
                return Ok(json!(s));
            }
            "job_create" => return self.create(&data, None),
            "document_add" => {
                return self.create(&data, Some(path.ok_or("Select an Office file")?));
            }
            "provider_save_key" => {
                cl_llm::save_key(field(&data, "key")?)?;
                return Ok(json!(cl_llm::hint()));
            }
            "provider_delete_key" => {
                cl_llm::delete_key()?;
                return Ok(Value::Null);
            }
            "model_verify" => {
                let role = field(&data, "role")?;
                #[cfg(feature = "local")]
                if role == "reader" {
                    self.active_model = None;
                    self.ensure_loaded(role)?;
                    return Ok(json!("Ready"));
                }
                cl_models::weight(&cl_models::directory(&self.base), role)?;
                return Ok(json!("Verified"));
            }
            "model_status" => return Ok(json!({"hint":cl_llm::hint()})),
            _ => (),
        }
        let mut job = self.store.job(field(&data, "id")?)?;
        let format = OfficeFormat::for_job(&job)?;
        if format.ext != "docx"
            && !matches!(cmd, "job_get" | "native_decide" | "run_undo" | "job_export")
        {
            return Err(format!("Open in {} to edit this file.", format.editor).into());
        }
        match cmd {
            "native_decide" => self.accept_native(job, &data),
            "job_get" => Ok(json!(job)),
            "manual_get" => {
                if data["revision"] != job.revision {
                    return Err("Draft changed. Reopen the latest version.".into());
                }
                Ok(json!(
                    snapshot(&read(&self.path(&job)?)?, "word/document.xml")?.paragraphs()?
                ))
            }
            "manual_edit" => {
                if data["revision"] != job.revision {
                    return Err("Draft changed. Reopen the latest version.".into());
                }
                let lines: Vec<String> = serde_json::from_value(data["lines"].clone())?;
                self.pending = Some((
                    job.id.clone(),
                    job.revision.clone(),
                    "Edited document manually".into(),
                    Edit::Manual(lines),
                ));
                self.apply(job, true)
            }
            "job_settings" => {
                let skill = field(&data, "skill")?;
                self.library_item("skill", skill)?;
                job.skill = skill.into();
                job.cloud = data["cloud"] == true;
                if job.cloud && (data["consent"] != true || cl_llm::hint().is_none()) {
                    return Err("Save a key and confirm client permission first.".into());
                }
                job.model = if job.cloud {
                    field(&data, "model")?.into()
                } else {
                    String::new()
                };
                self.pending = None;
                self.store.save(
                    &job,
                    "",
                    if job.cloud {
                        "cloud_consent"
                    } else {
                        "local_only"
                    },
                )?;
                Ok(json!(job))
            }
            "preview_get" => {
                let page = data["page"].as_u64().unwrap_or(1).clamp(1, 9999) as u32;
                let png = word(
                    &self.bin,
                    &self.root(&job)?,
                    Some(&self.path(&job)?),
                    WordAction::Preview(page),
                    None,
                )?;
                Ok(json!(format!("data:image/png;base64,{png}")))
            }
            "chat_send" => self.plan(&job, field(&data, "text")?),
            "chat_decide" => self.apply(job, data["allow"] == true),
            "run_undo" => {
                let (mut old, hash) = self
                    .store
                    .version(&job.id, job.previous.as_deref().ok_or("Nothing to undo")?)?;
                self.path(&old)?;
                old.cloud = job.cloud;
                old.model = job.model;
                old.skill = job.skill;
                self.pending = None;
                self.store.save(&old, &hash, "undo")?;
                Ok(json!(old))
            }
            "job_export" => {
                let dest = path.ok_or("Choose an export location")?;
                let input = self.path(&job)?;
                let bytes = match dest.extension().and_then(|s| s.to_str()) {
                    Some("pdf") if format.ext == "docx" => {
                        let root = self.root(&job)?;
                        let pdf = root.join(format!("{}.pdf", id()));
                        word(&self.bin, &root, Some(&input), WordAction::Copy, Some(&pdf))?;
                        read(&pdf)?
                    }
                    Some(ext) if ext == format.ext => read(&input)?,
                    _ => return Err(format!("Choose a new .{} filename.", format.ext).into()),
                };
                write_new(dest, &bytes)?;
                Ok(Value::Null)
            }
            _ => Err("Unsupported command".into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires the pinned WordCraft CLI in CL_TEST_CRAFT"]
    fn manual_save_targets_repeated_text_and_preserves_import() -> Result<()> {
        let bin = std::env::var_os("CL_TEST_CRAFT").ok_or("Set CL_TEST_CRAFT")?;
        let base = std::env::temp_dir().join(id());
        let mut engine = Engine::open(&base, Path::new(&bin))?;
        let template = engine.call(
            "template_create",
            json!({"title":"Repeat","body":"{{name}}\n{{name}}\nFinal line"}),
            None,
        )?;
        let draft = engine.call(
            "job_create",
            json!({"title":"First","template":template["id"],"values":{"name":"Example"}}),
            None,
        )?;
        let path = base.join("Example.docx");
        engine.call("job_export", json!({"id":draft["id"]}), Some(&path))?;
        let original = read(&path)?;
        let job = engine.call("document_add", json!({"title":"Copy"}), Some(&path))?;
        let change = json!({"id":job["id"],"revision":job["revision"],"lines":["Example","Second","Final line\nNew clause"]});
        let updated = engine.call("manual_edit", change.clone(), None)?;
        assert_eq!(updated["body"], "Example\nSecond\nFinal line\nNew clause");
        assert!(engine.call("manual_edit", change, None).is_err());
        let restored = engine.call("run_undo", json!({"id":job["id"]}), None)?;
        assert_eq!(restored["revision"], job["revision"]);
        assert_eq!(read(&path)?, original);
        Ok(())
    }
    #[test]
    fn preserves_reference_suffix_and_unrelated_text() {
        let body = "Reference: DXB-2026-014\nAirport DXB\nDraft DXB-2026-014";
        let (old, new) = reference(body, "the rerence number ro DXB", "SSE")
            .unwrap()
            .unwrap();
        assert_eq!(
            body.replace(&old, &new),
            "Reference: SSE-2026-014\nAirport DXB\nDraft SSE-2026-014"
        );
        assert!(reference(body, "reference number from D", "SSE").is_err());
        assert!(reference(&format!("{body}\nReference: ABC-99"), "reference", "SSE").is_err());
    }
}
