//! On Windows, embeds `assets/promitrgb.ico` as icon resource 1: GPUI gives its windows
//! that icon (the taskbar and title bar show it), and Explorer shows it for the exe.

use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-changed=assets/promitrgb.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("set by cargo"));
    let ico = manifest.join("assets").join("promitrgb.ico");
    if !ico.exists() {
        // Made from the SVG by a test (write_ico_file), which needs this crate built.
        println!("cargo:warning=assets/promitrgb.ico is missing; the exe has no icon");
        return;
    }
    let out = PathBuf::from(std::env::var("OUT_DIR").expect("set by cargo"));
    let rc = out.join("promitrgb.rc");
    // Icon resource 1 is the one GPUI loads for its windows.
    let path = ico.display().to_string().replace('\\', "\\\\");
    std::fs::write(&rc, format!("1 ICON \"{path}\"\n")).expect("write the .rc file");
    embed_resource::compile(&rc, embed_resource::NONE)
        .manifest_optional()
        .expect("the icon resource compiles");
}
