use sha2::{Digest, Sha256};

fn main() {
    let folder = std::path::Path::new("craft");
    std::fs::create_dir_all(folder).expect("Cannot prepare Craft resources");
    for editor in ["wordcraft", "gridcraft", "deckcraft"] {
        let exe = folder.join(format!("{editor}-cli{}", std::env::consts::EXE_SUFFIX));
        println!("cargo:rerun-if-changed={}", exe.display());
        let hash = std::fs::read(&exe)
            .map(|data| {
                Sha256::digest(data)
                    .iter()
                    .map(|b| format!("{b:02x}"))
                    .collect::<String>()
            })
            .unwrap_or_default();
        println!("cargo:rustc-env=CL_{editor}_SHA={hash}");
    }
    tauri_build::build()
}
