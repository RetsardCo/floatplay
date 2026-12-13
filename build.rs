fn main() {
    println!("cargo:rerun-if-changed=assets/floatplay.rc");
    println!("cargo:rerun-if-changed=assets/icon.ico");
    embed_resource::compile("assets/floatplay.rc", embed_resource::NONE)
        .manifest_optional()
        .unwrap();
}
