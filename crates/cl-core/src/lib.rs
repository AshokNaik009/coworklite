mod agent;
mod figures;
mod files;
mod library;
mod translator;
use files::OfficeFormat;

use agent::{Document, Outcome};
pub use cl_craft::Surface;
use cl_craft::actions::{self, Action, Item, Selected};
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
}

/// What a request came to.
enum Reply {
    /// Changes to approve, in words, and whether they are small enough to run
    /// without asking.
    Plan(Edit, String, bool),
    Say(String),
}

/// Stands in for the model in tests: messages and schema in, reply out.
pub type Planner = Box<dyn FnMut(&Value, &Value) -> Result<String> + Send>;

pub fn shutdown() {
    stop();
    #[cfg(feature = "local")]
    cl_llm::local::shutdown();
}
pub fn key_page(provider: &str) -> Result<&'static str> {
    cl_llm::key_page(provider)
}
/// Asks the provider, with the saved key, which models this account has.
pub fn provider_models(provider: &str) -> Result<Vec<String>> {
    cl_llm::models(provider)
}
pub fn stop() {
    cl_llm::cancel();
}

#[cfg(feature = "local")]
pub fn load_verified(dir: &Path, role: &str) -> Result<String> {
    cl_llm::local::load_model(role, locate(dir, role), true)
}
#[cfg(feature = "local")]
fn locate(dir: &Path, role: &str) -> cl_llm::local::Locate {
    let (dir, role) = (dir.to_path_buf(), role.to_string());
    Box::new(move || cl_models::weight(&dir, &role))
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
    /// Run a skill over the text, one part at a time.
    Skill {
        skill: Box<Skill>,
        parts: Vec<Item>,
        actions: Vec<Action>,
        wish: String,
    },
}

/// One chat request as the window sent it.
struct Request<'a> {
    text: &'a str,
    /// The editor's own description of what is marked, or null.
    selection: &'a Value,
    /// A skill picked in the chat.
    skill: Option<&'a str>,
    /// The file is open in the window's editor.
    live: bool,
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
        let (templates, skills) = library::defaults()?;
        if store.list("template")?.is_empty() {
            for t in templates {
                store.add("template", &t.id, json!(t))?;
            }
        }
        let known = store.list("skill")?;
        for skill in skills {
            match known.iter().find(|k| k["id"] == skill.id) {
                None => store.add("skill", &skill.id, json!(skill))?,
                // Nobody can edit a saved skill, so an older one is our own.
                Some(old) if old["version"].as_u64() < Some(skill.version.into()) => {
                    store.renew("skill", &skill.id, json!(skill))?;
                }
                Some(_) => (),
            }
        }
        Ok(Self {
            store,
            base,
            bin: bin.canonicalize()?,
            pending: None,
            window: None,
            planner: None,
        })
    }

    #[cfg(feature = "local")]
    fn ensure_loaded(&self, role: &str) -> Result<()> {
        let dir = cl_models::directory(&self.base);
        cl_llm::local::load_model(role, locate(&dir, role), false)?;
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
            provider: String::new(),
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
        cl_models::installed(&cl_models::directory(&self.base), role).is_some()
    }

    fn open_headless(&self, job: &Job) -> Result<Headless> {
        let format = OfficeFormat::for_job(job)?;
        Headless::open(format.editor, &self.bin, &self.root(job)?, &self.path(job)?)
    }

    /// Read the parts of the file, from the open editor when there is one.
    fn outline(&mut self, job: &Job, live: bool) -> Result<(Vec<Item>, Vec<String>)> {
        let ext = OfficeFormat::for_job(job)?.ext;
        let mut session;
        let surface: &mut dyn Surface = match &mut self.window {
            Some(window) if live => window.as_mut(),
            _ => {
                session = self.open_headless(job)?;
                &mut session
            }
        };
        let items = actions::outline(surface, ext)?;
        let sheets = actions::sheet_names(surface, ext)?;
        Ok((items, sheets))
    }

    fn plan(&mut self, job: &Job, request: &str, document: &Document<'_>) -> Result<Outcome> {
        if let Some(outcome) = agent::quick(document, request)? {
            return Ok(outcome);
        }
        if !self.model_ready(job) {
            return agent::phrases(document, &job.body, request);
        }
        // The likeliest plan first. Only a retry may try something else, or it
        // would repeat its mistake.
        let mut temperature = 0.0;
        agent::plan(document, job, request, &mut |messages, schema| {
            let answer = self.ask(job, "doer", messages, schema, temperature, 2000);
            temperature = 0.4;
            answer
        })
    }

    /// One question to whichever model this job uses.
    fn ask(
        &mut self,
        job: &Job,
        role: &str,
        messages: &Value,
        schema: &Value,
        temperature: f32,
        limit: u32,
    ) -> Result<String> {
        if let Some(planner) = &mut self.planner {
            return planner(messages, schema);
        }
        #[cfg(feature = "local")]
        if !job.cloud {
            self.ensure_loaded(role)?;
        }
        cl_llm::complete(&cl_llm::Ask {
            role,
            cloud: job
                .cloud
                .then_some((job.provider.as_str(), job.model.as_str())),
            messages: messages.clone(),
            schema: schema.clone(),
            temperature,
            limit,
        })
    }

    /// Load the model and let it read the open file before the first request.
    fn warm(&mut self, job: &Job, live: bool) -> Result<()> {
        #[cfg(feature = "local")]
        if !job.cloud && self.planner.is_none() && self.has_weight("doer") {
            let ext = OfficeFormat::for_job(job)?.ext;
            let (items, sheets) = self.outline(job, live)?;
            let document = Document {
                ext,
                items: &items,
                sheets: &sheets,
                selected: None,
            };
            let (messages, schema) = agent::ahead(&document, job)?;
            let dir = cl_models::directory(&self.base);
            cl_llm::local::warm("doer", locate(&dir, "doer"), messages, schema)?;
        }
        #[cfg(not(feature = "local"))]
        let _ = (job, live);
        Ok(())
    }

    /// Answer one chat message. Every request ends in something the person can
    /// read later: a plan, an answer or the reason it failed.
    fn chat(&mut self, mut job: Job, request: &Request<'_>) -> Result<Value> {
        self.pending = None;
        cl_llm::begin();
        let title = match request.skill.filter(|id| *id != translator::ID) {
            Some(id) => self.library_item("skill", id)?["title"]
                .as_str()
                .map(|t| format!("/{t}\n{}", request.text).trim().to_string()),
            None => None,
        };
        let said = title.unwrap_or_else(|| request.text.into());
        let (role, text) = match self.respond(&job, request) {
            Ok(Reply::Plan(edit, description, small)) => {
                self.pending = Some(Pending {
                    job: job.id.clone(),
                    revision: job.revision.clone(),
                    request: said,
                    description: description.clone(),
                    edit,
                });
                return Ok(json!({"plan":description,"small":small}));
            }
            Ok(Reply::Say(text)) => ("assistant", text),
            Err(e) => ("notice", e.to_string()),
        };
        job.messages.push(message("user", &said));
        job.messages.push(message(role, &text));
        self.store.save(&job, "", "chat")?;
        Ok(json!({"job":job}))
    }

    fn respond(&mut self, job: &Job, request: &Request<'_>) -> Result<Reply> {
        let lower = request.text.to_lowercase();
        let translate = request.skill.is_none()
            && (lower.starts_with("translate") && !lower.contains("english")
                || lower.starts_with("ترجم"));
        let ext = OfficeFormat::for_job(job)?.ext;
        let (items, sheets) = self.outline(job, request.live)?;
        let selected = if request.selection.is_null() {
            None
        } else {
            Some(actions::selected(ext, &items, &sheets, request.selection)?)
        };
        if let Some(selected) = &selected
            && (request.skill == Some(translator::ID)
                || request.skill.is_none() && translator::asked(&lower))
        {
            return self.translate_selection(job, &lower, ext, &items, &sheets, selected);
        }
        if request.skill == Some(translator::ID) {
            return Err("Select the text to translate first.".into());
        }
        if let Some(id) = request.skill.or(translate.then_some(job.skill.as_str())) {
            let skill: Skill = serde_json::from_value(self.library_item("skill", id)?)?;
            let wish = if translate { "" } else { request.text };
            return self.use_skill(job, skill, &items, selected.as_ref(), wish);
        }
        let document = Document {
            ext,
            items: &items,
            sheets: &sheets,
            selected: selected.as_ref(),
        };
        let outcome = self.plan(job, request.text, &document)?;
        match outcome {
            Outcome::Translate => {
                let skill: Skill = serde_json::from_value(self.library_item("skill", &job.skill)?)?;
                self.use_skill(job, skill, &items, selected.as_ref(), "")
            }
            Outcome::Edit(actions, rehearsal, note) => {
                // Formatting the person's own selection is like pressing Bold:
                // it needs no second click. The spec asks only for whole files.
                let small = selected.as_ref().is_some_and(|s| !s.everything(&items))
                    && actions.iter().all(|a| {
                        matches!(
                            a.action.as_str(),
                            "format_text" | "format_paragraph" | "set_direction"
                        )
                    });
                let edit = Edit::Actions {
                    actions,
                    items,
                    sheets,
                    expected: rehearsal.items,
                    deletes: rehearsal.deletes,
                };
                let description = format!("{}{note}", rehearsal.description);
                Ok(Reply::Plan(edit, description, small))
            }
            Outcome::Say(text) => Ok(Reply::Say(text)),
        }
    }

    /// Prepare a skill. A check answers at once; the others change text, so
    /// they wait for the person.
    fn use_skill(
        &mut self,
        job: &Job,
        skill: Skill,
        items: &[Item],
        selected: Option<&Selected>,
        wish: &str,
    ) -> Result<Reply> {
        if skill.task == "check" {
            return self
                .check(job, &skill, items, selected, wish)
                .map(Reply::Say);
        }
        let ext = OfficeFormat::for_job(job)?.ext;
        let translate = skill.task == "translate";
        if translate {
            if ext != "docx" {
                return Err("Translation works on Word documents in this build.".into());
            }
            if selected.is_some() {
                return Err("Translation works on the whole document. Remove the selection and send it again.".into());
            }
            if !job.source.is_empty() {
                return Err(
                    "This draft has already been translated. Undo to the English version first."
                        .into(),
                );
            }
        }
        let role = if translate { "reader" } else { "doer" };
        if !job.cloud
            && self.planner.is_none()
            && !(cfg!(feature = "local") && self.has_weight(role))
        {
            let name = if translate { "Reader" } else { "Doer" };
            return Err(format!("This skill needs the {name} model or your own API key. Set one up in Settings. No text has been sent.").into());
        }
        let wanted = |item: &Item| {
            !item.fixed()
                && item.text.chars().any(char::is_alphabetic)
                && (translate
                    || !matches!(
                        item.kind.as_str(),
                        "heading" | "title" | "formula" | "number"
                    ) && item.text.split_whitespace().count() > 3)
        };
        let (parts, actions): (Vec<Item>, Vec<Action>) = match selected {
            Some(selected) => {
                let all = Action {
                    action: "rewrite".into(),
                    targets: vec!["selection".into()],
                    ..Action::default()
                };
                let mut found = Vec::new();
                for item in selected.items(items) {
                    if !wanted(&item) {
                        continue;
                    }
                    let one = Action {
                        targets: vec![item.id.clone()],
                        ..all.clone()
                    };
                    for action in selected.limit(items, &[], vec![one])? {
                        found.push((item.clone(), action));
                    }
                }
                found.into_iter().unzip()
            }
            None => items
                .iter()
                .filter(|i| wanted(i))
                .map(|item| {
                    let action = Action {
                        action: "rewrite".into(),
                        targets: vec![item.id.clone()],
                        ..Action::default()
                    };
                    (item.clone(), action)
                })
                .unzip(),
        };
        if parts.is_empty() {
            return Err("There is no text here for this skill to work on.".into());
        }
        let who = if job.cloud {
            cl_llm::name(&job.provider)
        } else if translate {
            "the Reader on this computer (draft quality)"
        } else {
            "the Doer on this computer"
        };
        let count = match parts.len() {
            1 => "1 part".to_string(),
            n => format!("{n} parts"),
        };
        let text = if translate {
            format!(
                "Translate {count} to Arabic with {who}, right to left. Tables, pictures and page layout stay. Headers and footers are left as they are. The English version is kept."
            )
        } else {
            format!(
                "{}: go through {count} with {who}. {}A part is left alone if a number, date or reference would change.",
                skill.title,
                if ext == "docx" {
                    "Changes are tracked. "
                } else {
                    ""
                }
            )
        };
        let edit = Edit::Skill {
            skill: Box::new(skill),
            parts,
            actions,
            wish: wish.into(),
        };
        Ok(Reply::Plan(edit, text, false))
    }

    /// Read the file and report. Code looks for unfinished parts; the model
    /// reads for meaning. Nothing is changed.
    fn check(
        &mut self,
        job: &Job,
        skill: &Skill,
        items: &[Item],
        selected: Option<&Selected>,
        wish: &str,
    ) -> Result<String> {
        let parts = selected.map_or_else(|| items.to_vec(), |s| s.items(items));
        let mut found = Vec::new();
        let mut periods = Vec::new();
        for item in &parts {
            for text in cl_check::leftovers(&item.text)? {
                found.push(format!("- {}: {text}", item.id));
            }
            for period in cl_check::periods(&item.text)? {
                if let Some(problem) = period.problem() {
                    found.push(format!("- {}: {problem}", item.id));
                }
                periods.push(period);
            }
        }
        if !job.findings.is_empty() {
            found.push(format!(
                "- Stamp Check has {} open findings. See Review.",
                job.findings.len()
            ));
        }
        let mut report = if found.is_empty() {
            "Checked by the app: no unfinished parts, placeholders or formula errors.".to_string()
        } else {
            format!("Checked by the app, still to fix:\n{}", found.join("\n"))
        };
        if !self.model_ready(job) {
            report.push_str("\n\nNo model is ready, so nobody read the text for meaning. Set one up in Settings.");
            return Ok(report);
        }
        let room = if job.cloud { 160_000 } else { 28_000 };
        let mut source = String::new();
        let mut unread = 0;
        for item in parts.iter().filter(|i| i.kind != "blank") {
            let text = item.reading();
            if source.len() + text.len() < room {
                source.push_str(&text);
                source.push('\n');
            } else {
                unread += 1;
            }
        }
        let (messages, schema) = cl_llm::skill_request(skill, &source, wish);
        let answer = self.ask(
            job,
            "doer",
            &messages,
            &schema,
            skill.temperature,
            skill.max_output_tokens,
        )?;
        // Code decides the order of dates. A remark it has shown to be wrong
        // is kept apart, and still shown.
        let answer = cl_llm::skill_answer(skill, &answer)?;
        let (mut kept, mut aside) = (Vec::new(), Vec::new());
        for line in answer.trim().lines() {
            if cl_check::wrong_about_dates(line, &periods)? {
                aside.push(line);
            } else {
                kept.push(line);
            }
        }
        if kept.iter().all(|line| line.trim().is_empty()) {
            kept = vec!["Nothing else was reported."];
        }
        let _ = write!(
            report,
            "\n\n{}, read by the model:\n{}",
            skill.title,
            kept.join("\n").trim()
        );
        if !aside.is_empty() {
            let _ = write!(
                report,
                "\n\nSet aside, because the app compared these dates and the end is after the start:\n{}",
                aside.join("\n")
            );
        }
        if unread > 0 {
            let _ = write!(
                report,
                "\n\nThis file is long. The last {unread} parts were not read. Select them and run the check again."
            );
        }
        report.push_str("\n\nThis is help, not approval. A person decides whether it is ready.");
        Ok(report)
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
                    arabic: false,
                };
                self.edit(&job, &plan, live)?
            }
            Edit::Skill {
                skill,
                parts,
                actions,
                wish,
            } => {
                let (bytes, problems) = self.draft(&job, skill, parts, actions, wish, live)?;
                if skill.task == "translate" {
                    job.source = job.body.clone();
                    job.status = "review".into();
                }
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

    /// Run a skill over the chosen parts and put the results in the file.
    fn draft(
        &mut self,
        job: &Job,
        skill: &Skill,
        parts: &[Item],
        actions: &[Action],
        wish: &str,
        live: bool,
    ) -> Result<(Vec<u8>, String)> {
        let translate = skill.task == "translate";
        let role = if translate { "reader" } else { "doer" };
        let ext = OfficeFormat::for_job(job)?.ext;
        let (items, sheets) = self.outline(job, live)?;
        let mut list = Vec::new();
        let mut problems = Vec::new();
        let mut doubts = Vec::new();
        let mut names = translator::Names::new();
        if translate {
            if live && let Some(window) = &mut self.window {
                window.request("cowork.progress", json!({"done":0,"total":parts.len()}))?;
            }
            let (found, unread) = self.all_names(job, parts)?;
            names = found;
            if unread {
                doubts.push(
                    "the names in some of the text could not be settled first, so check every name"
                        .into(),
                );
            }
        }
        for (done, (item, action)) in parts.iter().zip(actions).enumerate() {
            if !item.plain() {
                problems.push(self.obstacle(job, item));
                continue;
            }
            if live && let Some(window) = &mut self.window {
                window.request("cowork.progress", json!({"done":done,"total":parts.len()}))?;
            }
            let text = item.text.trim();
            let near = if translate {
                translator::before(&items, item)
            } else {
                ""
            };
            let known = translator::known(&names, text);
            let (messages, schema) = cl_llm::skill_request_near(skill, text, wish, near, &known);
            let mut once = |messages: &Value| -> Result<(String, Vec<String>)> {
                let limit = skill.max_output_tokens;
                let answer = self.ask(job, role, messages, &schema, skill.temperature, limit)?;
                let new = cl_llm::skill_answer(skill, &answer)?;
                if !translate {
                    return Ok((new, Vec::new()));
                }
                if translator::untranslated(text, &new) {
                    return Err("the model did not translate it".into());
                }
                let flaws = translator::flaws(text, &new, &names)?;
                Ok((new, flaws))
            };
            let mut target = once(&messages);
            // One more try, told what was wrong. The better of the two is kept.
            if !cl_llm::cancelled() {
                match &target {
                    Ok((_, flaws)) if flaws.is_empty() => (),
                    Ok((_, flaws)) => {
                        if let Ok(second) = once(&cl_llm::skill_retry(&messages, flaws))
                            && second.1.len() < flaws.len()
                        {
                            target = Ok(second);
                        }
                    }
                    Err(e) if translate => {
                        target = once(&cl_llm::skill_retry(&messages, &[e.to_string()]));
                    }
                    Err(_) => target = once(&messages),
                }
            }
            if cl_llm::cancelled() {
                return Err(cl_llm::STOPPED.into());
            }
            let target = target.map(|(new, flaws)| {
                doubts.extend(flaws.iter().map(|flaw| format!("{}: {flaw}", item.id)));
                new
            });
            match target {
                Ok(new) if new.trim() == text => (),
                Ok(new) => {
                    // A translation shows its findings in Review. A rewrite has
                    // no such step, so it may not touch a fact at all.
                    if !translate && let Some(fact) = changed_fact(text, &new)? {
                        problems.push(format!("{}: {fact} would have changed", item.id));
                        continue;
                    }
                    list.push(Action {
                        text: Some(new.trim().into()),
                        ..action.clone()
                    });
                }
                Err(e) => problems.push(format!("{}: {e}", item.id)),
            }
        }
        if list.is_empty() {
            return Err(if problems.is_empty() {
                "Nothing needed to change.".into()
            } else {
                format!("Nothing was changed. {}", problems.join("; ")).into()
            });
        }
        let mut expected = items.clone();
        // The action limit protects against runaway plans, not long documents.
        for part in list.chunks(100) {
            expected = actions::rehearse(ext, &expected, &sheets, part)?.items;
        }
        let bytes = self.edit(
            job,
            &Change {
                actions: &list,
                items: &items,
                sheets: &sheets,
                expected: &expected,
                deletes: false,
                tracked: !translate,
                arabic: translate,
            },
            live,
        )?;
        let mut note = String::new();
        if !translate {
            let _ = write!(note, "\n\nChanged {} of {}.", list.len(), parts.len());
        }
        if !problems.is_empty() {
            let label = if translate {
                "Still in English"
            } else {
                "Left as it was"
            };
            let _ = write!(note, "\n\n{label}: {}.", problems.join("; "));
        }
        if !doubts.is_empty() {
            let _ = write!(
                note,
                "\n\nCheck these against the original:\n- {}",
                doubts.join("\n- ")
            );
        }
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
                    json!({"jobs":self.store.list("job")?,"templates":self.store.list("template")?,"skills":self.store.list("skill")?,"providers":cl_llm::providers(),"local":cfg!(feature="local"),"letterhead":self.base.join(files::LETTERHEAD).exists()}),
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
                let id = field(&data, "provider")?;
                cl_llm::save_key(id, field(&data, "key")?)?;
                return Ok(json!(cl_llm::hint(id)));
            }
            "provider_delete_key" => {
                cl_llm::delete_key(field(&data, "provider")?)?;
                return Ok(Value::Null);
            }
            "model_verify" => {
                let role = field(&data, "role")?;
                #[cfg(feature = "local")]
                if matches!(role, "reader" | "doer") {
                    cl_llm::begin();
                    load_verified(&cl_models::directory(&self.base), role)?;
                    return Ok(json!("Ready"));
                }
                cl_models::weight(&cl_models::directory(&self.base), role)?;
                return Ok(json!("Verified"));
            }
            "model_status" => {
                return Ok(json!({"hint":cl_llm::hint(field(&data, "provider")?)}));
            }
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
                let chosen: Skill = serde_json::from_value(self.library_item("skill", skill)?)?;
                if chosen.task != "translate" {
                    return Err(
                        "Choose a translation skill here. Pick the others in the chat.".into(),
                    );
                }
                job.skill = skill.into();
                job.cloud = data["cloud"] == true;
                job.provider = data["provider"].as_str().unwrap_or_default().into();
                if job.cloud && (data["consent"] != true || !cl_llm::usable(&job.provider)) {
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
            "chat_warm" => {
                self.warm(&job, data["live"] == true)?;
                Ok(Value::Null)
            }
            "chat_send" => {
                let skill = data["skill"].as_str();
                self.chat(
                    job,
                    &Request {
                        // A skill needs no further words.
                        text: match skill {
                            Some(_) => data["text"].as_str().unwrap_or_default().trim(),
                            None => field(&data, "text")?,
                        },
                        selection: &data["selection"],
                        skill,
                        live: data["live"] == true,
                    },
                )
            }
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
                old.provider = job.provider;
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
    /// Lay the document out right to left afterwards.
    arabic: bool,
}

/// The first number, date or code a rewrite lost or made up.
fn changed_fact(before: &str, after: &str) -> Result<Option<String>> {
    Ok(cl_check::check_segment(before, after)?
        .iter()
        .find(|f| matches!(f["rule"].as_str(), Some("FACT_MISSING" | "FACT_EXTRA")))
        .and_then(|f| f["expected"].as_str().or(f["found"].as_str()))
        .map(String::from))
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
    if change.arabic {
        actions::arabic_layout(surface, change.items)?;
    }
    let actual = actions::outline(surface, ext)?;
    let rows = change.deletes && ext == "xlsx";
    actions::verify(ext, change.items, change.expected, &actual, rows)
}

#[cfg(test)]
mod tests;
