mod roundtrip;
use cl_craft::{EDITORS, Result, package, probe};
use std::{env, fs};
fn main() -> Result<()> {
    let mut args = env::args().skip(1);
    let bin = fs::canonicalize(args.next().ok_or("usage: cl-bench BIN_DIR [editor]")?)?;
    let selected = args.next();
    if selected.as_deref() == Some("roundtrip") {
        return roundtrip::run(&bin, args);
    }
    if args.next().is_some()
        || selected
            .as_ref()
            .is_some_and(|s| !EDITORS.iter().any(|e| e.name == s))
    {
        return Err("expected wordcraft, gridcraft or deckcraft".into());
    }
    let root = env::temp_dir()
        .canonicalize()?
        .join(format!("cl-bench-{}", std::process::id()));
    fs::create_dir(&root)?;
    for editor in EDITORS {
        if selected.as_ref().is_none_or(|s| s == editor.name) {
            println!("Checking {} {}", editor.name, editor.version);
            let result = probe(editor, &bin, &root, &[]);
            if result.is_err() {
                fs::remove_dir(&root)?;
            }
            result?;
            println!("PASS: headless MCP handshake and required tools");
        }
    }
    fs::remove_dir(root)?;
    Ok(())
}
