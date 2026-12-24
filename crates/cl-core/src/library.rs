use cl_types::{Result, Skill, Template};
use regex::Regex;
use serde::Deserialize;
use serde_json::{Value, json};
use uuid::Uuid;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Spec {
    id: String,
    title: String,
    version: u32,
    #[serde(default = "translate")]
    task: String,
    model_role: String,
    thinking: bool,
    temperature: f32,
    max_output_tokens: u32,
    tools: Vec<String>,
    output_schema: String,
    checks: Vec<String>,
    max_retries: u8,
    when: Scope,
    context: Limits,
}

fn translate() -> String {
    "translate".into()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Scope {
    segment_kinds: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Limits {
    max_terms: u8,
    max_names: u8,
    max_examples: u8,
    neighbour_segments: u8,
}

pub fn field<'a>(data: &'a Value, key: &str) -> Result<&'a str> {
    data[key]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty() && s.len() <= 65536 && !s.contains('\0'))
        .ok_or_else(|| format!("Missing or invalid {key}").into())
}

fn fields(body: &str) -> Result<Vec<String>> {
    let re = Regex::new(r"\{\{([a-z][a-z0-9_]{0,47})\}\}")?;
    let rest = re.replace_all(body, "");
    if rest.contains("{{") || rest.contains("}}") {
        return Err("Use lowercase fields such as {{tenant_name}}.".into());
    }
    let mut fields = Vec::new();
    for item in re.captures_iter(body) {
        if !fields.iter().any(|f| f == &item[1]) {
            fields.push(item[1].to_string());
        }
    }
    if fields.len() > 40 {
        return Err("Use at most 40 fields.".into());
    }
    Ok(fields)
}

pub fn skill(files: &Value) -> Result<Skill> {
    if files.as_object().is_none_or(|m| m.len() != 3) {
        return Err("Choose only skill.toml, prompt.md and output.schema.json.".into());
    }
    let spec: Spec = toml::from_str(field(files, "skill.toml")?)
        .map_err(|_| "Invalid skill.toml. Check the example and remove unknown options.")?;
    let prompt = field(files, "prompt.md")?;
    let schema: Value = serde_json::from_str(field(files, "output.schema.json")?)
        .map_err(|_| "Invalid JSON schema.")?;
    let mut expected = json!({"type":"object","properties":{"target":{"type":"string"}},"required":["target"],"additionalProperties":false});
    if schema["properties"]["target"]["minLength"] == 1 {
        expected["properties"]["target"]["minLength"] = json!(1);
    }
    if schema != expected
        || !spec.tools.is_empty()
        || spec.model_role
            != match spec.task.as_str() {
                "translate" => "reader",
                "rewrite" | "check" => "doer",
                _ => return Err("Set task to translate, rewrite or check.".into()),
            }
        || spec.thinking
        || spec.output_schema != "output.schema.json"
        || spec.max_retries > 1
        || !spec.when.segment_kinds.iter().any(|s| s == "paragraph")
        || spec.context.max_terms > 10
        || spec.context.max_names > 10
        || spec.context.max_examples > 2
        || spec.context.neighbour_segments > 1
    {
        return Err("Only skills with a single target string, no tools and standard context limits are supported. Translation uses the reader; rewrite and check use the doer.".into());
    }
    if !(0.0..=1.0).contains(&spec.temperature)
        || !(1..=1500).contains(&spec.max_output_tokens)
        || !Regex::new("^[a-z][a-z0-9-]{1,63}$")?.is_match(&spec.id)
        || spec.title.trim().is_empty()
        || spec.title.chars().count() > 80
        || spec.version == 0
        || prompt.len() > 8000
        || !["names", "facts", "tags", "terms"]
            .iter()
            .all(|k| spec.checks.iter().any(|c| c == k))
        || spec.checks.len() != 4
    {
        return Err("Check the ID, version, generation limits and four required checks.".into());
    }
    let vars = fields(prompt)?;
    if !vars.iter().any(|f| f == "source")
        || vars.iter().any(|f| {
            !matches!(
                f.as_str(),
                "source" | "names" | "terms" | "neighbours" | "examples"
            )
        })
    {
        return Err("Include {{source}} and only supported context fields.".into());
    }
    Ok(Skill {
        id: spec.id,
        title: spec.title,
        version: spec.version,
        prompt: prompt.into(),
        checks: spec.checks,
        temperature: spec.temperature,
        max_output_tokens: spec.max_output_tokens,
        task: spec.task,
    })
}

pub fn template(input: &Value) -> Result<Template> {
    let title = field(input, "title")?;
    let body = field(input, "body")?;
    let description = input["description"].as_str().unwrap_or_default().trim();
    if title.chars().count() > 100
        || description.chars().count() > 240
        || body.chars().count() > 20000
    {
        return Err(
            "Limit the title to 100 characters, description to 240 and body to 20,000.".into(),
        );
    }
    Ok(Template {
        id: Uuid::now_v7().to_string(),
        title: title.into(),
        body: body.into(),
        fields: fields(body)?,
        description: description.into(),
    })
}

pub fn fill(template: &Template, values: &Value) -> Result<String> {
    for key in &template.fields {
        let value = field(values, key)?;
        if value.len() > 512 || value.contains(['\n', '\r']) {
            return Err(format!("Use one short line for {key}.").into());
        }
    }
    // Substitutions are literal. Values never become a second template.
    let re = Regex::new(r"\{\{([a-z][a-z0-9_]{0,47})\}\}")?;
    let result = re.replace_all(&template.body, |m: &regex::Captures<'_>| {
        values[&m[1]].as_str().unwrap_or_default().trim().to_owned()
    });
    if result.len() > 65536 {
        return Err("Filled document exceeds 64 KiB.".into());
    }
    Ok(result.into_owned())
}

pub fn defaults() -> Result<(Vec<Template>, Vec<Skill>)> {
    let mut templates = Vec::new();
    for (id, title, description, body) in [
        (
            "lease",
            "Residential lease",
            "Parties, property, payment and term.",
            "# Residential lease agreement\nReference: {{reference}} | Dubai, United Arab Emirates\n\n## 01. Parties\nThis agreement is made between {{landlord}} (the Landlord) and {{tenant}} (the Tenant).\n\n## 02. Leased premises\nThe Landlord agrees to lease the premises at {{property}} to the Tenant for residential use.\n\n## 03. Rent and payment\nThe monthly rent is AED {{monthly_rent}}, payable on the first day of each month.\n\n## 04. Term\nThe lease begins on {{start_date}} and ends on {{end_date}}.\n\nDraft for review only • {{reference}}",
        ),
        (
            "authority",
            "Letter of authority",
            "Scope of authority and expiry date.",
            "# Letter of authority\nDate: {{date}}\n\nTo: {{recipient}}\n\nI, {{principal}}, authorise {{representative}} to {{scope}}.\n\n## Validity\nThis authority expires on {{expiry_date}}.\n\nDraft for review only.",
        ),
        (
            "invoice",
            "Translation quotation",
            "Scope, word count and quoted fees.",
            "# Translation quotation\nReference: {{reference}}\n\nPrepared for {{client}}\n\n## Scope of work\n{{description}}\n\n## Fees\nEstimated words: {{word_count}}\nTotal fee: AED {{fee}}\n\nValid until {{expiry_date}}.",
        ),
    ] {
        let mut t = template(&json!({"title":title,"body":body,"description":description}))?;
        t.id = id.into();
        templates.push(t);
    }
    macro_rules! built_in {
        ($($id:literal),+) => { vec![$(skill(&json!({
            "skill.toml":include_str!(concat!("../../../docs/examples/skills/",$id,"/skill.toml")),
            "prompt.md":include_str!(concat!("../../../docs/examples/skills/",$id,"/prompt.md")),
            "output.schema.json":include_str!(concat!("../../../docs/examples/skills/",$id,"/output.schema.json"))
        }))?),+] };
    }
    // Lists show the newest first, so the translation skill goes in last.
    let skills = built_in!(
        "handover-note",
        "check-before-sending",
        "plain-rewrite",
        "uae-lease-clause"
    );
    Ok((templates, skills))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fields_are_required_unique_and_literal() {
        let t = template(&json!({"title":"Lease","body":"{{name}} {{rent}} {{name}}"})).unwrap();
        assert_eq!(t.fields, ["name", "rent"]);
        assert!(fill(&t, &json!({"name":"Example"})).is_err());
        assert_eq!(
            fill(&t, &json!({"name":"{{rent}}","rent":"6,000"})).unwrap(),
            "{{rent}} 6,000 {{rent}}"
        );
        assert!(template(&json!({"title":"Test","body":"{{bad field}}"})).is_err());
    }
    #[test]
    fn rejects_tools_and_external_schema() {
        assert!(defaults().is_ok());
        let spec = include_str!("../../../docs/examples/skills/uae-lease-clause/skill.toml");
        let mut files = json!({"skill.toml":spec.replace("tools = []","tools = [\"export\"]"),"prompt.md":"{{source}}","output.schema.json":include_str!("../../../docs/examples/skills/uae-lease-clause/output.schema.json")});
        assert!(skill(&files).is_err());
        files["skill.toml"] = json!(spec);
        files["output.schema.json"] = json!(r#"{"$ref":"file:///private"}"#);
        assert!(skill(&files).is_err());
    }
}
