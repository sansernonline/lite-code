fn main() {
    // DLLs this program names are loaded from System32 only, not from its own folder (D169).
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg=/DEPENDENTLOADFLAG:0x800");
    }
    tauri_build::build()
}
