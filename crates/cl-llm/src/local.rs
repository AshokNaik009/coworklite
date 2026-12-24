use cl_types::Result;
use llama_cpp_4::{
    chat::{ChatApplyParams, ChatTemplates, ReasoningFormat},
    context::params::LlamaContextParams,
    llama_backend::LlamaBackend,
    llama_batch::LlamaBatch,
    model::{AddBos, LlamaModel, Special, params::LlamaModelParams},
    sampling::LlamaSampler,
};
use serde_json::{Value, json};
use std::num::NonZeroU32;
use std::path::PathBuf;
use std::sync::{
    Mutex,
    atomic::{AtomicBool, Ordering},
    mpsc,
};

type Reply = std::result::Result<String, String>;
struct Request {
    role: String,
    path: Option<PathBuf>,
    messages: Value,
    schema: Value,
    temperature: f32,
    limit: u32,
    reply: mpsc::Sender<Reply>,
}
struct Worker {
    tx: mpsc::Sender<Request>,
    thread: std::thread::JoinHandle<()>,
}
static WORKER: Mutex<Option<Worker>> = Mutex::new(None);
static EXITING: AtomicBool = AtomicBool::new(false);

// Metal must outlive both the model and the inference thread.
pub fn shutdown() {
    EXITING.store(true, Ordering::Release);
    crate::cancel();
    if let Some(worker) = WORKER.lock().unwrap_or_else(|e| e.into_inner()).take() {
        drop(worker.tx);
        if worker.thread.join().is_err() {
            eprintln!("Model worker exited unexpectedly");
        }
    }
}

fn infer(
    backend: &LlamaBackend,
    model: &LlamaModel,
    request: &Request,
    health: bool,
) -> Result<String> {
    let (messages, limit) = if health {
        (
            json!([{"role":"user","content":"What is the capital of France? Answer in one word."}]),
            64,
        )
    } else {
        (request.messages.clone(), request.limit)
    };
    let template = ChatTemplates::from_model(model, None)?;
    let mut params = ChatApplyParams::new(messages.to_string())
        .with_enable_thinking(false)
        .with_reasoning_format(ReasoningFormat::Auto);
    if !health {
        params = params.with_json_schema(request.schema.to_string());
    }
    let applied = template.apply(&params)?;
    let tokens = applied.tokenize_prompt(model, AddBos::Always)?;
    let size = if request.role == "reader" {
        8192
    } else {
        16384
    };
    if tokens.is_empty() || tokens.len() + limit as usize > size as usize {
        return Err(
            "This request and document are too long for the local model. Ask about a smaller part."
                .into(),
        );
    }
    let ctx_params = LlamaContextParams::default()
        .with_n_ctx(NonZeroU32::new(size))
        .with_n_batch(512);
    let mut ctx = model.new_context(backend, ctx_params)?;
    let mut batch = LlamaBatch::new(512, 1);
    for (chunk, items) in tokens.chunks(512).enumerate() {
        if crate::cancelled() {
            return Err(crate::STOPPED.into());
        }
        batch.clear();
        for (i, token) in items.iter().enumerate() {
            let pos = chunk * 512 + i;
            batch.add(*token, i32::try_from(pos)?, &[0], pos + 1 == tokens.len())?;
        }
        ctx.decode(&mut batch)?;
    }
    let mut samplers = Vec::new();
    if !health {
        samplers.push(
            applied
                .grammar_sampler(model)
                .ok_or("Output grammar missing")?,
        );
    }
    if health || request.temperature == 0.0 {
        samplers.push(LlamaSampler::greedy())
    } else {
        samplers.push(LlamaSampler::temp(request.temperature));
        samplers.push(LlamaSampler::dist(42));
    }
    let sampler = LlamaSampler::chain_simple(samplers);
    let mut bytes = Vec::new();
    for i in 0..limit {
        if crate::cancelled() {
            return Err(crate::STOPPED.into());
        }
        let token = sampler.try_sample(&ctx, batch.n_tokens() - 1)?;
        if model.is_eog_token(token) {
            let text = String::from_utf8(bytes)?;
            if let Ok(parsed) = applied.parse(&text, false) {
                let answer: Value = serde_json::from_str(&parsed)?;
                if let Some(content) = answer["content"].as_str() {
                    return Ok(content.into());
                }
            }
            // Qwen's empty thinking block can defeat the template's own parser.
            // The grammar still guarantees JSON after it, so check for that.
            let content = text.rsplit("</think>").next().unwrap_or_default().trim();
            serde_json::from_str::<Value>(content)
                .map_err(|_| "The model gave no usable answer")?;
            return Ok(content.into());
        }
        bytes.extend(model.token_to_raw_bytes(token, Special::Tokenize)?);
        batch.clear();
        batch.add(token, i32::try_from(tokens.len() + i as usize)?, &[0], true)?;
        ctx.decode(&mut batch)?;
    }
    Err("Answer exceeded the output limit".into())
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
    let mut active: Option<(String, LlamaModel)> = None;
    for req in rx {
        let response = (|| -> Result<String> {
            if let Some(path) = &req.path {
                drop(active.take());
                if !path.is_file() {
                    return Err("Model file is missing".into());
                }
                let layers = if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
                    999
                } else {
                    0
                };
                let model = LlamaModel::load_from_file(
                    &backend,
                    path,
                    &LlamaModelParams::default().with_n_gpu_layers(layers),
                )
                .map_err(|_| "Model did not load")?;
                let answer = infer(&backend, &model, &req, true)?;
                if !answer.contains("Paris") {
                    return Err("This model does not work with this app version".into());
                }
                active = Some((req.role.clone(), model));
                return Ok("Paris".into());
            }
            let (_, model) = active
                .as_ref()
                .filter(|(role, _)| role == &req.role)
                .ok_or("Load the local model first")?;
            infer(&backend, model, &req, false)
        })();
        let _ = req.reply.send(response.map_err(|e| e.to_string()));
    }
}

fn send(
    role: &str,
    path: Option<PathBuf>,
    messages: Value,
    schema: Value,
    temperature: f32,
    limit: u32,
) -> Result<String> {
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
            path,
            messages,
            schema,
            temperature,
            limit,
            reply,
        })
        .map_err(|_| "Model worker stopped")?;
    drop(guard);
    Ok(rx.recv()??)
}
pub fn load(role: &str, path: PathBuf) -> Result<String> {
    send(role, Some(path), Value::Null, Value::Null, 0.0, 64)
}
pub fn generate(
    role: &str,
    messages: Value,
    schema: Value,
    temperature: f32,
    limit: u32,
) -> Result<String> {
    send(role, None, messages, schema, temperature, limit)
}
