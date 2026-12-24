use serde::{Deserialize, Serialize};

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Template {
    pub id: String,
    pub title: String,
    pub description: String,
    pub body: String,
    pub fields: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Skill {
    pub id: String,
    pub title: String,
    pub version: u32,
    pub prompt: String,
    pub checks: Vec<String>,
    pub temperature: f32,
    pub max_output_tokens: u32,
    /// "translate", "rewrite" or "check". Only the first existed at the start.
    #[serde(default = "translate")]
    pub task: String,
}

fn translate() -> String {
    "translate".into()
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Job {
    pub id: String,
    pub title: String,
    pub client: String,
    pub document: String,
    pub body: String,
    pub status: String,
    pub revision: String,
    pub previous: Option<String>,
    pub skill: String,
    pub cloud: bool,
    pub model: String,
    /// Whose model `model` is, when `cloud` is on.
    #[serde(default)]
    pub provider: String,
    pub source: String,
    #[serde(default)]
    pub findings: Vec<serde_json::Value>,
    pub messages: Vec<Message>,
    /// The person's own file, when this job was opened from one or saved to one.
    #[serde(default)]
    pub origin: Option<String>,
    /// SHA-256 of that file when the app last read or wrote it.
    #[serde(default)]
    pub origin_hash: String,
    /// The revision that file holds.
    #[serde(default)]
    pub saved: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Message {
    pub role: String,
    pub text: String,
}
