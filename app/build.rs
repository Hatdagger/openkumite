fn main() {
    // Link the Android activity with the static runtime and 16 KiB page alignment.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("android") {
        println!("cargo:rustc-link-lib=c++_static");
        println!("cargo:rustc-link-lib=c++abi");
        println!("cargo:rustc-link-arg=-Wl,-z,max-page-size=16384");
    }
    // Windows: the main thread's stack 8 MB, as on macOS and Linux (MSVC's default is 1 MB, #592)
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg-bins=/STACK:8388608");
    }

    // Windows: the icon in the .exe (openkumite.rc)
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        println!("cargo:rerun-if-changed=../packaging/windows/openkumite.ico");
        if let Err(e) = embed_resource::compile("openkumite.rc", embed_resource::NONE).manifest_optional() {
            println!("cargo:warning=the .exe has no icon: {e}");
        }
    }
}
