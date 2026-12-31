use std::{env, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=assets/dynamic-island-light.ico");
    println!("cargo:rerun-if-changed=assets/dynamic-island.rc");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR"));
    // Embed the Explorer/EXE icon when the Windows resource tool is available.
    // The Rust tray code independently includes the same ICO for standalone use.
    let target = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    let (file, status) = if target == "gnu" {
        let file = out.join("dynamic-island-icon.o");
        let status = Command::new("windres")
            .args(["-i", "assets/dynamic-island.rc", "-O", "coff", "-o"])
            .arg(&file)
            .status();
        (file, status)
    } else {
        let file = out.join("dynamic-island-icon.res");
        let status = Command::new("rc.exe")
            .arg("/nologo")
            .arg(format!("/fo{}", file.display()))
            .arg("assets/dynamic-island.rc")
            .status();
        (file, status)
    };
    if status.is_ok_and(|s| s.success()) {
        println!("cargo:rustc-link-arg={}", file.display());
    } else {
        println!(
            "cargo:warning=Windows resource compiler unavailable; tray icon remains embedded."
        );
    }
}
