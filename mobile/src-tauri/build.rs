fn main() {
    // The RAR support (unrar) is C++: on iPhone, link Apple's C++ library.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("ios") {
        println!("cargo:rustc-link-lib=c++");
    }
    tauri_build::build()
}
