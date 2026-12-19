// Gives the Windows exe its icon and version details.
fn main() {
    println!("cargo:rerun-if-changed=assets/starpanel.rc");
    println!("cargo:rerun-if-changed=assets/starpanel.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_resource::compile("assets/starpanel.rc", embed_resource::NONE).manifest_optional().ok();
    }
}
