fn main() {
    println!("cargo:rerun-if-changed=app.rc");
    println!("cargo:rerun-if-changed=../app.ico");
    println!("cargo:rerun-if-changed=../app.manifest");
    println!("cargo:rerun-if-changed=../target/release/disk-space-analyzer.exe");

    let target_env = std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if target_env != "msvc" {
        let out_dir = std::env::var("OUT_DIR").unwrap();
        let res_obj = std::path::Path::new(&out_dir).join("setup_res.o");
        let status = std::process::Command::new("windres")
            .args(["app.rc", "-O", "coff", "-o"])
            .arg(&res_obj)
            .status()
            .expect("failed to invoke windres");
        assert!(status.success(), "windres failed");
        println!("cargo:rustc-link-arg-bins={}", res_obj.display());
    }
}
