use std::{env, fs, path::PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    // Compile the pinned renderer once, without specializing for the build
    // machine's CPU. No compiler, downloads or JS runtime in the application.
    let mut config = wasmtime::Config::new();
    config.target(&env::var("TARGET").unwrap()).unwrap();
    config.consume_fuel(true);
    let engine = wasmtime::Engine::new(&config).unwrap();
    let module = engine
        .precompile_module(leptos_pdf_pdfium_bundle::PDFIUM_WASM)
        .unwrap();
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::write(out.join("pdfium.cwasm"), module).unwrap();
}
