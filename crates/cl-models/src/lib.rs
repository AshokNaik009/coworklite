use cl_types::Result;
use minisign_verify::{PublicKey, Signature};
use serde_json::Value;

pub fn verified_manifest(bytes: &[u8], signature: &str) -> Result<Value> {
    let public = option_env!("CL_MODEL_PUBLIC_KEY").ok_or("No model signing key configured")?;
    PublicKey::from_base64(public)?.verify(bytes, &Signature::decode(signature)?, false)?;
    let data: Value = serde_json::from_slice(bytes)?;
    if data["schema"] != 1 || data["files"].as_array().is_none_or(Vec::is_empty) {
        return Err("Unsupported model manifest".into());
    }
    Ok(data)
}
