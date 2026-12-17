//! Embed the app's existing tray ICO as a native PE icon resource so Windows
//! Explorer, shortcuts and the taskbar show it before the process starts.
//! Runtime decoding (src/app_icon.rs) is unchanged; non-Windows builds skip this.

fn main() {
    println!("cargo:rerun-if-changed=src/assets/zalo-toast.ico");
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap());
        let ico = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("src")
            .join("assets")
            .join("zalo-toast.ico");
        let rc = format!(
            "1 ICON \"{}\"\n",
            ico.to_string_lossy().replace('\\', "\\\\")
        );
        let rc_path = out.join("app_icon.rc");
        std::fs::write(&rc_path, rc).unwrap();
        embed_resource::compile(&rc_path, embed_resource::NONE).manifest_optional();
    }
}
