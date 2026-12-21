// Gives the Windows exe its icon and version details (from Cargo.toml's version).
fn main() {
    println!("cargo:rerun-if-changed=assets/starscreen.rc");
    println!("cargo:rerun-if-changed=assets/starscreen.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let ver = std::env::var("CARGO_PKG_VERSION").unwrap();
        let nums: Vec<String> = ver.split(['.', '-']).take(3).map(|n| n.parse::<u16>().unwrap_or(0).to_string()).collect();
        let manifest = std::env::var("CARGO_MANIFEST_DIR").unwrap();
        let icon = format!("{manifest}/assets/starscreen.ico").replace('\\', "/");
        let rc = std::fs::read_to_string("assets/starscreen.rc")
            .unwrap()
            .replace("@ICON@", &icon)
            .replace("@VERC@", &format!("{},0", nums.join(",")))
            .replace("@VER@", &ver);
        let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("starscreen.rc");
        std::fs::write(&out, rc).unwrap();
        embed_resource::compile(&out, embed_resource::NONE).manifest_optional().ok();
    }
}
