use std::{env, fs, path::PathBuf};

fn main() -> std::io::Result<()> {
    let linux = env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "linux");
    if linux && env::var("HOST").ok() == env::var("TARGET").ok() {
        linux_keyboard_libraries()?;
    }
    Ok(())
}

// GPUI uses xkbcommon through Rust bindings. On Linux desktops with only the
// versioned runtime libraries, supply the missing linker names in OUT_DIR.
// Leave development packages and cross-compilation sysroots alone.
fn linux_keyboard_libraries() -> std::io::Result<()> {
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let installed = |name: &str| {
        std::process::Command::new("cc")
            .arg(format!("-print-file-name={name}"))
            .output()
            .is_ok_and(|r| {
                r.status.success()
                    && std::path::Path::new(String::from_utf8_lossy(&r.stdout).trim()).is_absolute()
            })
    };
    for lib in ["libxkbcommon.so", "libxkbcommon-x11.so"] {
        if !installed(lib) && installed(&format!("{lib}.0")) {
            fs::write(out.join(lib), format!("INPUT ( {lib}.0 )\n"))?;
            println!("cargo:rustc-link-search=native={}", out.display());
        }
    }
    Ok(())
}
