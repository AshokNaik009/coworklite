use cl_types::Result;
use llama_cpp_4::{
    chat::{ChatApplyParams, ChatParams, ChatTemplates, ReasoningFormat},
    context::{LlamaContext, params::LlamaContextParams},
    llama_backend::LlamaBackend,
    llama_batch::LlamaBatch,
    model::{AddBos, LlamaModel, Special, params::LlamaModelParams},
    sampling::LlamaSampler,
    token::{LlamaToken, data::LlamaTokenData, data_array::LlamaTokenDataArray},
};
use serde_json::{Value, json};
use std::num::NonZeroU32;
use std::path::PathBuf;
use std::sync::{
    Mutex,
    atomic::{AtomicBool, AtomicU64, Ordering},
    mpsc,
};
use std::time::Instant;

type Reply = std::result::Result<String, String>;
/// Finds and checks the model file. Runs on the worker, because hashing takes
/// seconds.
pub type Locate = Box<dyn FnOnce() -> Result<PathBuf> + Send>;
enum Job {
    /// Load a model unless it is loaded already. `again` forces a fresh check.
    Load { locate: Locate, again: bool },
    Answer {
        messages: Value,
        schema: Value,
        temperature: f32,
        limit: u32,
    },
    /// Read a prompt ahead of time. Given up as soon as anything else arrives.
    Warm { messages: Value, schema: Value },
}
struct Request {
    role: String,
    job: Job,
    number: u64,
    reply: mpsc::Sender<Reply>,
}
struct Worker {
    tx: mpsc::Sender<Request>,
    thread: std::thread::JoinHandle<()>,
}
static WORKER: Mutex<Option<Worker>> = Mutex::new(None);
static EXITING: AtomicBool = AtomicBool::new(false);
/// Number of the newest request, so older read-ahead work can give way.
static NEWEST: AtomicU64 = AtomicU64::new(0);

// Metal must outlive both the model and the inference thread.
pub fn shutdown() {
    EXITING.store(true, Ordering::Release);
    crate::cancel();
    NEWEST.fetch_add(1, Ordering::AcqRel);
    if let Some(worker) = WORKER.lock().unwrap_or_else(|e| e.into_inner()).take() {
        drop(worker.tx);
        if worker.thread.join().is_err() {
            eprintln!("Model worker exited unexpectedly");
        }
    }
}

const CHUNK: usize = 512;
/// llama.cpp's LLAMA_STATE_SEQ_FLAGS_PARTIAL_ONLY: just the part of the memory
/// that cannot be rolled back.
const PARTIAL: u32 = 1;
/// Room for saved points. Older ones go first.
const MARK_BYTES: usize = 1 << 30;

/// One conversation memory, kept between requests so that text the model has
/// already read is not read again.
struct Memory<'m> {
    ctx: LlamaContext<'m>,
    size: usize,
    tokens: Vec<LlamaToken>,
    /// Where the newest predictions sit in the last batch.
    last: i32,
    /// Places the memory can return to. This model family cannot simply forget
    /// its latest tokens, so its state is saved on the way.
    marks: Vec<(usize, Vec<u8>)>,
}

impl<'m> Memory<'m> {
    fn new(backend: &LlamaBackend, model: &'m LlamaModel, role: &str) -> Result<Self> {
        let size = if role == "reader" { 8192 } else { 16384 };
        let params = LlamaContextParams::default()
            .with_n_ctx(NonZeroU32::new(size))
            .with_n_batch(u32::try_from(CHUNK)?);
        Ok(Self {
            ctx: model.new_context(backend, params)?,
            size: size as usize,
            tokens: Vec::new(),
            last: 0,
            marks: Vec::new(),
        })
    }

    fn clear(&mut self) {
        self.ctx.clear_kv_cache();
        self.tokens.clear();
        self.marks.clear();
    }

    /// Go back to the furthest saved point at or before `common`.
    fn rewind(&mut self, common: usize) -> usize {
        self.marks.retain(|(at, _)| *at <= common);
        if let Some((at, state)) = self.marks.last() {
            let at = *at;
            if self.ctx.state_seq_set_data_ext(state, 0, PARTIAL) == state.len()
                && let Ok(from) = u32::try_from(at)
                && matches!(
                    self.ctx.clear_kv_cache_seq(Some(0), Some(from), None),
                    Ok(true)
                )
            {
                self.tokens.truncate(at);
                return at;
            }
        }
        self.clear();
        0
    }

    fn mark(&mut self) {
        let size = self.ctx.state_seq_get_size_ext(0, PARTIAL);
        while !self.marks.is_empty() && (self.marks.len() + 1) * size > MARK_BYTES {
            self.marks.remove(0);
        }
        let mut state = vec![0; size];
        if size > 0 && self.ctx.state_seq_get_data_ext(&mut state, 0, PARTIAL) == size {
            self.marks.push((self.tokens.len(), state));
        }
    }

    fn feed(&mut self, tokens: &[LlamaToken]) -> Result<()> {
        let mut batch = LlamaBatch::new(CHUNK, 1);
        for (i, token) in tokens.iter().enumerate() {
            let at = i32::try_from(self.tokens.len() + i)?;
            batch.add(*token, at, &[0], i + 1 == tokens.len())?;
        }
        if let Err(e) = self.ctx.decode(&mut batch) {
            self.clear();
            return Err(e.into());
        }
        self.last = batch.n_tokens() - 1;
        self.tokens.extend_from_slice(tokens);
        Ok(())
    }

    /// Read a prompt, starting where it first differs from the last one.
    fn read(&mut self, prompt: &[LlamaToken], stop: &dyn Fn() -> bool) -> Result<()> {
        let common = self
            .tokens
            .iter()
            .zip(prompt)
            .take_while(|(a, b)| a == b)
            .count()
            .min(prompt.len().saturating_sub(1));
        let mut at = self.rewind(common);
        while at < prompt.len() {
            if stop() {
                return Err(crate::STOPPED.into());
            }
            let mut end = (at + CHUNK).min(prompt.len());
            // The next prompt will probably part ways at the same place.
            if at < common && common < end {
                end = common;
            }
            self.feed(prompt.get(at..end).ok_or("Prompt out of range")?)?;
            at = end;
            if at < prompt.len() {
                self.mark();
            }
        }
        Ok(())
    }
}

fn prompt(
    model: &LlamaModel,
    messages: &Value,
    schema: Option<&Value>,
) -> Result<(ChatParams, Vec<LlamaToken>)> {
    let template = ChatTemplates::from_model(model, None)?;
    let mut params = ChatApplyParams::new(messages.to_string())
        .with_enable_thinking(false)
        .with_reasoning_format(ReasoningFormat::Auto);
    if let Some(schema) = schema {
        params = params.with_json_schema(schema.to_string());
    }
    let applied = template.apply(&params)?;
    let tokens = applied.tokenize_prompt(model, AddBos::Always)?;
    Ok((applied, tokens))
}

fn infer(
    model: &LlamaModel,
    memory: &mut Memory<'_>,
    messages: &Value,
    schema: Option<&Value>,
    temperature: f32,
    limit: u32,
) -> Result<String> {
    let started = Instant::now();
    let (applied, tokens) = prompt(model, messages, schema)?;
    if tokens.is_empty() || tokens.len() + limit as usize > memory.size {
        return Err(
            "This request and document are too long for the local model. Ask about a smaller part."
                .into(),
        );
    }
    memory.read(&tokens, &crate::cancelled)?;
    let ready = started.elapsed();
    let mut grammar = match schema {
        Some(_) => Some(
            applied
                .grammar_sampler(model)
                .ok_or("Output grammar missing")?,
        ),
        None => None,
    };
    let mut choice = if temperature == 0.0 {
        LlamaSampler::greedy()
    } else {
        LlamaSampler::chain_simple([LlamaSampler::temp(temperature), LlamaSampler::dist(42)])
    };
    let mut bytes = Vec::new();
    for i in 0..limit {
        if crate::cancelled() {
            return Err(crate::STOPPED.into());
        }
        let token = pick(&memory.ctx, memory.last, &mut choice, grammar.as_mut())?;
        if model.is_eog_token(token) {
            if std::env::var_os("COWORK_TIMING").is_some() {
                eprintln!(
                    "prompt {} tokens in {:?}, answer {i} tokens in {:?}",
                    tokens.len(),
                    ready,
                    started.elapsed() - ready
                );
            }
            let text = String::from_utf8(bytes)?;
            if let Ok(parsed) = applied.parse(&text, false) {
                let answer: Value = serde_json::from_str(&parsed)?;
                if let Some(content) = answer["content"].as_str() {
                    return Ok(content.into());
                }
            }
            // Qwen's empty thinking block and Gemma's code fence can defeat the
            // template's own parser. The JSON is still there, so check for that.
            let content = bare(&text);
            serde_json::from_str::<Value>(content)
                .map_err(|_| "The model gave no usable answer")?;
            return Ok(content.into());
        }
        bytes.extend(model.token_to_raw_bytes(token, Special::Tokenize)?);
        memory.feed(&[token])?;
    }
    Err("Answer exceeded the output limit".into())
}

/// The answer without a thinking block before it or a code fence around it.
fn bare(text: &str) -> &str {
    let text = text.rsplit("</think>").next().unwrap_or_default().trim();
    text.strip_prefix("```")
        .and_then(|t| t.strip_suffix("```"))
        .map_or(text, |t| t.strip_prefix("json").unwrap_or(t).trim())
}

/// Choose the next token. Testing one token against the grammar is far cheaper
/// than testing the whole vocabulary, and the first choice usually fits.
fn pick(
    ctx: &LlamaContext<'_>,
    last: i32,
    choice: &mut LlamaSampler,
    grammar: Option<&mut LlamaSampler>,
) -> Result<LlamaToken> {
    let token = choice.try_sample(ctx, last)?;
    let Some(grammar) = grammar else {
        return Ok(token);
    };
    let mut one = LlamaTokenDataArray::new(vec![LlamaTokenData::new(token, 1.0, 0.0)], false);
    grammar.apply(&mut one);
    let fits = one.data.first().is_some_and(|d| d.logit().is_finite());
    let token = if fits {
        token
    } else {
        let mut all = LlamaTokenDataArray::from_iter(ctx.candidates_ith(last), false);
        grammar.apply(&mut all);
        choice.apply(&mut all);
        all.selected_token()
            .ok_or("The model gave no usable answer")?
    };
    grammar.try_accept(token)?;
    Ok(token)
}

fn load(backend: &LlamaBackend, locate: Locate) -> Result<LlamaModel> {
    let path = locate()?;
    let layers = if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        999
    } else {
        0
    };
    LlamaModel::load_from_file(
        backend,
        path,
        &LlamaModelParams::default().with_n_gpu_layers(layers),
    )
    .map_err(|_| "Model did not load".into())
}

fn worker(rx: mpsc::Receiver<Request>) {
    let mut backend = match LlamaBackend::init() {
        Ok(value) => value,
        Err(_) => {
            for req in rx {
                let _ = req
                    .reply
                    .send(Err("Model backend initialization failed".into()));
            }
            return;
        }
    };
    backend.void_logs();
    let mut waiting = None;
    // Each turn of this loop holds one model, until another is asked for.
    while let Some(req) = waiting.take().or_else(|| rx.recv().ok()) {
        let Job::Load { locate, .. } = req.job else {
            let _ = req.reply.send(Err("Load the local model first".into()));
            continue;
        };
        let model = match load(&backend, locate) {
            Ok(model) => model,
            Err(e) => {
                let _ = req.reply.send(Err(e.to_string()));
                continue;
            }
        };
        let health =
            json!([{"role":"user","content":"What is the capital of France? Answer in one word."}]);
        let checked = Memory::new(&backend, &model, &req.role).and_then(|mut memory| {
            let answer = infer(&model, &mut memory, &health, None, 0.0, 64)?;
            if !answer.contains("Paris") {
                return Err("This model does not work with this app version".into());
            }
            Ok(memory)
        });
        let mut memory = match checked {
            Ok(memory) => memory,
            Err(e) => {
                let _ = req.reply.send(Err(e.to_string()));
                continue;
            }
        };
        let _ = req.reply.send(Ok("Paris".into()));
        let role = req.role;
        for req in rx.iter() {
            let other = req.role != role;
            let response = match &req.job {
                Job::Load { again, .. } if other || *again => {
                    waiting = Some(req);
                    break;
                }
                Job::Load { .. } => Ok("Paris".into()),
                _ if other => Err("Load the local model first".into()),
                Job::Answer {
                    messages,
                    schema,
                    temperature,
                    limit,
                } => infer(
                    &model,
                    &mut memory,
                    messages,
                    Some(schema),
                    *temperature,
                    *limit,
                ),
                Job::Warm { messages, schema } => {
                    let stop = || NEWEST.load(Ordering::Acquire) != req.number;
                    prompt(&model, messages, Some(schema)).and_then(|(_, tokens)| {
                        if tokens.len() < memory.size {
                            memory.read(&tokens, &stop)?;
                        }
                        Ok(String::new())
                    })
                }
            };
            let _ = req.reply.send(response.map_err(|e| e.to_string()));
        }
    }
}

fn post(role: &str, job: Job) -> Result<mpsc::Receiver<Reply>> {
    let mut guard = WORKER.lock().map_err(|_| "Model worker unavailable")?;
    if EXITING.load(Ordering::Acquire) {
        return Err("App is closing".into());
    }
    let handle = guard.get_or_insert_with(|| {
        let (tx, rx) = mpsc::channel();
        Worker {
            thread: std::thread::spawn(move || worker(rx)),
            tx,
        }
    });
    let (reply, rx) = mpsc::channel();
    handle
        .tx
        .send(Request {
            role: role.into(),
            job,
            number: NEWEST.fetch_add(1, Ordering::AcqRel) + 1,
            reply,
        })
        .map_err(|_| "Model worker stopped")?;
    Ok(rx)
}

/// Have this model ready. Returns at once when it already is.
pub fn load_model(role: &str, locate: Locate, again: bool) -> Result<String> {
    Ok(post(role, Job::Load { locate, again })?.recv()??)
}
pub fn generate(
    role: &str,
    messages: Value,
    schema: Value,
    temperature: f32,
    limit: u32,
) -> Result<String> {
    let job = Job::Answer {
        messages,
        schema,
        temperature,
        limit,
    };
    Ok(post(role, job)?.recv()??)
}
/// Load the model and read a prompt in the background. A later request with the
/// same beginning then only reads the rest. Failures show up on that request.
pub fn warm(role: &str, locate: Locate, messages: Value, schema: Value) -> Result<()> {
    post(
        role,
        Job::Load {
            locate,
            again: false,
        },
    )?;
    post(role, Job::Warm { messages, schema })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn finds_the_answer_inside_what_models_wrap_around_it() {
        for text in [
            "{\"target\":\"a\"}",
            "<think>\n\n</think>\n\n{\"target\":\"a\"}",
            "```json\n{\"target\":\"a\"}\n```",
        ] {
            assert_eq!(super::bare(text), "{\"target\":\"a\"}");
        }
    }
}
