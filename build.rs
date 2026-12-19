fn main() {
    embed_resource::compile("assets/ahahub.exe.manifest.rc", embed_resource::NONE)
        .manifest_optional()
        .unwrap();

    slint_build::compile("ui/main.slint").expect("Slint compilation failed");
}
