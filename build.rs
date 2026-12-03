fn main() {
    #[cfg(windows)]
    if std::env::var_os("CARGO_CFG_TARGET_OS").is_some_and(|os| os == "windows") {
        println!("cargo:rerun-if-changed=packaging/windows.rc");
        println!("cargo:rerun-if-changed=assets/brand/favicon.ico");
        embed_resource::compile_for("packaging/windows.rc", ["discobox"], embed_resource::NONE)
            .manifest_required()
            .expect("embed the Discobox executable icon");
    }
}
