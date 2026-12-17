fn main() {
    println!("cargo:rerun-if-changed=app.manifest");
    println!("cargo:rerun-if-changed=app.rc");
    println!("cargo:rerun-if-changed=app.ico");

    let target_env = std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if target_env == "msvc" {
        let manifest = std::path::Path::new("app.manifest")
            .canonicalize()
            .expect("app.manifest must exist");
        println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
        println!(
            "cargo:rustc-link-arg-bins=/MANIFESTINPUT:{}",
            manifest.display()
        );
    } else {
        let out_dir = std::env::var("OUT_DIR").unwrap();
        let res_obj = std::path::Path::new(&out_dir).join("app_manifest.o");
        let status = std::process::Command::new("windres")
            .args(["app.rc", "-O", "coff", "-o"])
            .arg(&res_obj)
            .status()
            .expect("failed to invoke windres");
        assert!(status.success(), "windres failed");
        println!("cargo:rustc-link-arg-bins={}", res_obj.display());
    }
}
