use sha2::{Digest, Sha256};

fn main() {
    let folder = std::path::Path::new("craft");
    std::fs::create_dir_all(folder).expect("Cannot prepare Craft resources");
    #[cfg(target_os = "macos")]
    {
        println!("cargo:rerun-if-changed=Dictation.swift");
        println!("cargo:rerun-if-changed=Info.plist");
        let status = std::process::Command::new("xcrun")
            .args([
                "swiftc",
                "Dictation.swift",
                "-o",
                "craft/cowork-dictation",
                "-Xlinker",
                "-sectcreate",
                "-Xlinker",
                "__TEXT",
                "-Xlinker",
                "__info_plist",
                "-Xlinker",
                "Info.plist",
            ])
            .status()
            .expect("Swift compiler required for on-device dictation");
        assert!(status.success(), "Cannot build dictation helper");
    }
    for editor in ["wordcraft", "gridcraft", "deckcraft"] {
        for (suffix, key) in [("-cli", "SHA"), ("", "DESKTOP_SHA")] {
            let exe = folder.join(format!("{editor}{suffix}{}", std::env::consts::EXE_SUFFIX));
            println!("cargo:rerun-if-changed={}", exe.display());
            let hash = std::fs::read(&exe)
                .map(|data| {
                    Sha256::digest(data)
                        .iter()
                        .map(|b| format!("{b:02x}"))
                        .collect::<String>()
                })
                .unwrap_or_default();
            println!("cargo:rustc-env=CL_{editor}_{key}={hash}");
        }
    }
    tauri_build::build()
}
