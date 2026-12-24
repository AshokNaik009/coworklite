mod agent;
mod files;
mod library;
use files::OfficeFormat;

use agent::{Document, Outcome};
pub use cl_craft::Surface;
use cl_craft::actions::{self, Action, Item};
use cl_craft::{Headless, WordAction, package::snapshot, slide_image, word};
use cl_store::Store;
pub use cl_types::Result;
use cl_types::{Job, Message, Skill, Template};
use library::field;
use regex::Regex;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use uuid::Uuid;

pub struct Engine {
    store: Store,
    base: PathBuf,
    bin: PathBuf,
    pending: Option<Pending>,
    window: Option<Box<dyn Surface + Send>>,
    planner: Option<Planner>,
    #[cfg(feature = "local")]
    active_model: Option<String>,
}

/// Stands in for the model in tests: messages and schema in, reply out.
pub type Planner = Box<dyn FnMut(&Value, &Value) -> Result<String> + Send>;

pub fn shutdown() {
    stop();
    #[cfg(feature = "local")]
    cl_llm::local::shutdown();
}
pub fn stop() {
    cl_llm::cancel();
}

#[cfg(feature = "local")]
pub fn load_verified(dir: &Path, role: &str) -> Result<String> {
    cl_llm::local::load(role, cl_models::weight(dir, role)?)
}

/// A plan the person has not answered yet, tied to the revision it was made for.
struct Pending {
    job: String,
    revision: String,
    request: String,
    description: String,
    edit: Edit,
}

enum Edit {
    Actions {
        actions: Vec<Action>,
        items: Vec<Item>,
        sheets: Vec<String>,
        expected: Vec<Item>,
        deletes: bool,
    },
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
            window: None,
            planner: None,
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
            origin: None,
            origin_hash: String::new(),
            saved: None,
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
            job.origin = source.canonicalize()?.to_str().map(String::from);
            job.origin_hash.clone_from(&hash);
            job.saved = Some(job.revision.clone());
            self.store.save(&job, &hash, "job_create")?;
            return Ok(json!(job));
        } else {
            let template: Template =
                serde_json::from_value(self.library_item("template", field(data, "template")?)?)?;
            job.body = library::fill(&template, &data["values"])?;
            // Start from the office's own headed paper when there is one.
            let paper = self.base.join(files::LETTERHEAD);
            let copy = root.join(files::LETTERHEAD);
            let headed = paper.exists() && data["letterhead"] != false;
            if headed {
                write_new(&copy, &read(&paper)?)?;
            }
            word(
                &self.bin,
                &root,
                headed.then_some(copy.as_path()),
                WordAction::Create(&job.body),
                Some(&out),
            )?;
        }
        self.persist_new(&job, &out, "job_create")
    }

    /// Replace the model with scripted answers. For tests only.
    pub fn with_planner(mut self, planner: Planner) -> Self {
        self.planner = Some(planner);
        self
    }

    /// Connect the editor that is open inside the app window.
    pub fn set_window(&mut self, window: Box<dyn Surface + Send>) {
        self.window = Some(window);
    }

    fn model_ready(&self, job: &Job) -> bool {
        job.cloud || self.planner.is_some() || (cfg!(feature = "local") && self.has_weight("doer"))
    }

    fn has_weight(&self, role: &str) -> bool {
        cl_models::inventory(&cl_models::directory(&self.base))
            .as_array()
            .into_iter()
            .flatten()
            .any(|m| m["role"] == role && m["state"] == "Downloaded")
    }

    fn open_headless(&self, job: &Job) -> Result<Headless> {
        let format = OfficeFormat::for_job(job)?;
        Headless::open(format.editor, &self.bin, &self.root(job)?, &self.path(job)?)
    }

    fn plan(&mut self, job: &Job, request: &str) -> Result<Outcome> {
        let lower = request.to_lowercase();
        if lower.starts_with("translate") && !lower.contains("english") || lower.starts_with("ترجم")
        {
            return Ok(Outcome::Translate);
        }
        let ext = OfficeFormat::for_job(job)?.ext;
        let mut session = self.open_headless(job)?;
        let items = actions::outline(&mut session, ext)?;
        let sheets = actions::sheet_names(&mut session, ext)?;
        drop(session);
        let document = Document {
            ext,
            items: &items,
            sheets: &sheets,
        };
        if !self.model_ready(job) {
            return agent::phrases(&document, &job.body, request);
        }
        if let Some(planner) = &mut self.planner {
            return agent::plan(&document, job, request, planner);
        }
        #[cfg(feature = "local")]
        if !job.cloud {
            self.ensure_loaded("doer")?;
        }
        let cloud = job.cloud.then_some(job.model.as_str());
        agent::plan(&document, job, request, &mut |messages, schema| {
            cl_llm::complete(&cl_llm::Ask {
                role: "doer",
                cloud,
                messages: messages.clone(),
                schema: schema.clone(),
                temperature: 0.2,
                limit: 2000,
            })
        })
    }

    /// Answer one chat message. Every request ends in something the person can
    /// read later: a plan, an answer or the reason it failed.
    fn chat(&mut self, mut job: Job, request: &str) -> Result<Value> {
        self.pending = None;
        cl_llm::begin();
        let outcome = self.plan(&job, request).and_then(|outcome| {
            Ok(match outcome {
                Outcome::Translate => {
                    let text = self.plan_translation(&job)?;
                    Err((Edit::Translate, text))
                }
                Outcome::Edit(list, rehearsal, note) => {
                    let ext = OfficeFormat::for_job(&job)?.ext;
                    let mut session = self.open_headless(&job)?;
                    let edit = Edit::Actions {
                        actions: list,
                        items: actions::outline(&mut session, ext)?,
                        sheets: actions::sheet_names(&mut session, ext)?,
                        expected: rehearsal.items,
                        deletes: rehearsal.deletes,
                    };
                    Err((edit, format!("{}{note}", rehearsal.description)))
                }
                Outcome::Say(text) => Ok(text),
            })
        });
        let (role, text) = match outcome {
            Ok(Err((edit, description))) => {
                self.pending = Some(Pending {
                    job: job.id.clone(),
                    revision: job.revision.clone(),
                    request: request.into(),
                    description: description.clone(),
                    edit,
                });
                return Ok(json!({"plan":description}));
            }
            Ok(Ok(text)) => ("assistant", text),
            Err(e) => ("notice", e.to_string()),
        };
        job.messages.push(message("user", request));
        job.messages.push(message(role, &text));
        self.store.save(&job, "", "chat")?;
        Ok(json!({"job":job}))
    }

    fn plan_translation(&self, job: &Job) -> Result<String> {
        if OfficeFormat::for_job(job)?.ext != "docx" {
            return Err("Translation works on Word documents in this build.".into());
        }
        if !job.source.is_empty() {
            return Err(
                "This draft has already been translated. Undo to the English version first.".into(),
            );
        }
        if !job.cloud && !(cfg!(feature = "local") && self.has_weight("reader")) {
            return Err("Translation needs the Reader model or your own API key. Set one up in Settings. No text has been sent.".into());
        }
        Ok(format!(
            "Translate {} paragraphs to Arabic with {}, right to left. Tables, pictures and page layout stay. Headers and footers are left as they are. The English version is kept.",
            job.body
                .lines()
                .filter(|l| l.chars().any(char::is_alphabetic))
                .count(),
            if job.cloud {
                cl_llm::PROVIDER
            } else {
                "the Reader on this computer (draft quality)"
            }
        ))
    }

    fn apply(&mut self, mut job: Job, allow: bool, live: bool) -> Result<Value> {
        let plan = self.pending.take().ok_or("No pending plan")?;
        if plan.job != job.id || plan.revision != job.revision {
            return Err("The document changed after this plan was made. Ask again.".into());
        }
        if !allow {
            return Ok(json!(job));
        }
        cl_llm::begin();
        let mut note = String::new();
        let bytes = match &plan.edit {
            Edit::Actions {
                actions,
                items,
                sheets,
                expected,
                deletes,
            } => {
                let plan = Change {
                    actions,
                    items,
                    sheets,
                    expected,
                    deletes: *deletes,
                    tracked: true,
                };
                self.edit(&job, &plan, live)?
            }
            Edit::Translate => {
                let (bytes, problems) = self.translate(&job, live)?;
                job.source = job.body.clone();
                job.status = "review".into();
                note = problems;
                bytes
            }
        };
        let format = OfficeFormat::for_job(&job)?;
        let before = snapshot(&read(&self.path(&job)?)?, format.main)?;
        let lost = before.losses(&snapshot(&bytes, format.main)?);
        let deletes = matches!(plan.edit, Edit::Actions { deletes: true, .. });
        if !lost.is_empty() && !deletes {
            let _ = write!(
                note,
                "\n\nCheck the result: it no longer has {}.",
                lost.join(", ")
            );
        }
        job.messages.push(message("user", &plan.request));
        job.messages.push(message(
            "assistant",
            &format!(
                "Done. Undo brings the previous version back.\n\n{}{note}",
                plan.description
            ),
        ));
        self.commit(job, &bytes, "edit")
    }

    /// Run checked actions in the open editor, or without a window, and return
    /// the saved file. Nothing is kept unless the result matches the rehearsal.
    fn edit(&mut self, job: &Job, change: &Change<'_>, live: bool) -> Result<Vec<u8>> {
        let ext = OfficeFormat::for_job(job)?.ext;
        let root = self.root(job)?;
        if live && let Some(window) = &mut self.window {
            run(window.as_mut(), ext, change)?;
            let data = window.request("cowork.save", json!({}))?;
            return files::decode(data.as_str().ok_or("The editor returned no file")?);
        }
        let mut session = self.open_headless(job)?;
        run(&mut session, ext, change)?;
        let output = root.join(format!("edit-{}.{ext}", id()));
        session.save(&output)?;
        let bytes = read(&output)?;
        fs::remove_file(output)?;
        Ok(bytes)
    }

    fn translate(&mut self, job: &Job, live: bool) -> Result<(Vec<u8>, String)> {
        #[cfg(feature = "local")]
        if !job.cloud {
            self.ensure_loaded("reader")?;
        }
        let skill: Skill = serde_json::from_value(self.library_item("skill", &job.skill)?)?;
        let mut session = self.open_headless(job)?;
        let items = actions::outline(&mut session, "docx")?;
        drop(session);
        let mut list = Vec::new();
        let mut problems = Vec::new();
        let todo: Vec<&Item> = items
            .iter()
            .filter(|i| !i.fixed() && i.text.chars().any(char::is_alphabetic))
            .collect();
        for (done, item) in todo.iter().enumerate() {
            if !item.plain() {
                problems.push(format!(
                    "{} holds a field, picture or tracked change",
                    item.id
                ));
                continue;
            }
            if live && let Some(window) = &mut self.window {
                window.request("cowork.progress", json!({"done":done,"total":todo.len()}))?;
            }
            let cloud = job.cloud.then_some(job.model.as_str());
            let text = item.text.trim();
            let target = cl_llm::translate(cloud, &skill, text)
                .or_else(|_| cl_llm::translate(cloud, &skill, text));
            if cl_llm::cancelled() {
                return Err(cl_llm::STOPPED.into());
            }
            match target {
                Ok(text) => list.push(Action {
                    action: "rewrite".into(),
                    targets: vec![item.id.clone()],
                    text: Some(text),
                    ..Action::default()
                }),
                Err(e) => problems.push(format!("{}: {e}", item.id)),
            }
        }
        if list.is_empty() {
            return Err(format!("Nothing was translated. {}", problems.join("; ")).into());
        }
        let mut expected = items.clone();
        // The action limit protects against runaway plans, not long documents.
        for part in list.chunks(100) {
            expected = actions::rehearse("docx", &expected, &[], part)?.items;
        }
        let bytes = self.edit(
            job,
            &Change {
                actions: &list,
                items: &items,
                sheets: &[],
                expected: &expected,
                deletes: false,
                tracked: false,
            },
            live,
        )?;
        let note = if problems.is_empty() {
            String::new()
        } else {
            format!("\n\nStill in English: {}.", problems.join("; "))
        };
        Ok((bytes, note))
    }

    /// Store finished bytes as the next version. The one before stays for Undo.
    fn commit(&mut self, mut job: Job, bytes: &[u8], action: &str) -> Result<Value> {
        let format = OfficeFormat::for_job(&job)?;
        let package = snapshot(bytes, format.main)?;
        job.body = if format.ext == "docx" {
            files::keep_markers(&job.body, package.paragraphs()?)
        } else {
            package.outline()
        };
        Self::refresh_findings(&mut job)?;
        job.previous = Some(job.revision.clone());
        job.revision = id();
        let path = self
            .root(&job)?
            .join(format!("{}.{}", job.revision, format.ext));
        write_new(&path, bytes)?;
        self.pending = None;
        self.store.save(&job, &digest(bytes)?, action)?;
        Ok(json!(job))
    }

    fn refresh_findings(job: &mut Job) -> Result<()> {
        if !job.source.is_empty() {
            job.findings.clear();
            let (from, to) = (job.source.split('\n').count(), job.body.split('\n').count());
            if from != to {
                // Pairs no longer line up, so checking them would mislead.
                job.findings.push(
                    json!({"rule":"ALIGNMENT_LOST","severity":"error","paragraph":1,
                    "expected":format!("{from} paragraphs"),"found":format!("{to} paragraphs")}),
                );
                return Ok(());
            }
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
                    json!({"jobs":self.store.list("job")?,"templates":self.store.list("template")?,"skills":self.store.list("skill")?,"provider":cl_llm::PROVIDER,"local":cfg!(feature="local"),"letterhead":self.base.join(files::LETTERHEAD).exists()}),
                );
            }
            "job_trash" => return Ok(json!(self.store.list("trash")?)),
            "job_delete" | "job_restore" => {
                let key = field(&data, "id")?;
                self.store
                    .trash(key, field(&data, "revision")?, cmd == "job_delete")?;
                if self.pending.as_ref().is_some_and(|p| p.job == key) {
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
            "letterhead_set" => {
                return self.set_letterhead(path.ok_or("Select a Word file")?);
            }
            "letterhead_clear" => {
                fs::remove_file(self.base.join(files::LETTERHEAD))?;
                return Ok(Value::Null);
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
                if matches!(role, "reader" | "doer") {
                    cl_llm::begin();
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
        match cmd {
            "job_get" => Ok(json!(job)),
            "document_bytes" => Ok(json!({
                "name":job.document,"revision":job.revision,
                "data":files::encode(&read(&self.path(&job)?)?)
            })),
            "document_sync" => self.sync(job, &data),
            "job_save" => self.save_file(job, path, data["allow"] == true),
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
                let (root, file) = (self.root(&job)?, self.path(&job)?);
                let png = match format.ext {
                    "docx" => {
                        let action = WordAction::Preview(page);
                        word(&self.bin, &root, Some(&file), action, None)?
                    }
                    "pptx" => slide_image(&self.bin, &root, &file, page)?,
                    _ => return Err("No picture preview for workbooks.".into()),
                };
                Ok(json!(format!("data:image/png;base64,{png}")))
            }
            "chat_send" => self.chat(job, field(&data, "text")?),
            "chat_decide" => {
                let request = self.pending.as_ref().map(|p| p.request.clone());
                let done = self.apply(job.clone(), data["allow"] == true, data["live"] == true);
                if let (Err(e), Some(request)) = (&done, request) {
                    // The failure stays in the conversation, not only on screen.
                    job.messages.push(message("user", &request));
                    job.messages.push(message("notice", &e.to_string()));
                    self.store.save(&job, "", "edit_failed")?;
                }
                done
            }
            "run_undo" => {
                let (mut old, hash) = self
                    .store
                    .version(&job.id, job.previous.as_deref().ok_or("Nothing to undo")?)?;
                self.path(&old)?;
                old.cloud = job.cloud;
                old.model = job.model;
                old.skill = job.skill;
                old.origin = job.origin;
                old.origin_hash = job.origin_hash;
                old.saved = job.saved;
                old.messages = job.messages;
                old.messages
                    .push(message("notice", "Undid the last change."));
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

/// Actions ready to run, with the file they were checked against.
struct Change<'a> {
    actions: &'a [Action],
    items: &'a [Item],
    sheets: &'a [String],
    expected: &'a [Item],
    deletes: bool,
    tracked: bool,
}

fn run(surface: &mut dyn Surface, ext: &str, change: &Change<'_>) -> Result<()> {
    if actions::outline(surface, ext)? != change.items {
        return Err("The document changed after this plan was made. Ask again.".into());
    }
    actions::apply(
        surface,
        ext,
        change.items,
        change.sheets,
        change.actions,
        change.tracked,
        &cl_llm::cancelled,
    )?;
    if !change.tracked && ext == "docx" {
        actions::arabic_layout(surface, change.items)?;
    }
    let actual = actions::outline(surface, ext)?;
    let rows = change.deletes && ext == "xlsx";
    actions::verify(ext, change.items, change.expected, &actual, rows)
}

#[cfg(test)]
mod tests;
