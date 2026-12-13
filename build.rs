use image::codecs::ico::{IcoEncoder, IcoFrame};
use image::imageops::FilterType;
use std::{env, fs, path::PathBuf};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo:rerun-if-changed=assets/elsewhere.png");
    let target = env::var("CARGO_CFG_TARGET_OS")?;
    if target == "linux" && env::var("HOST")? == env::var("TARGET")? {
        linux_keyboard_libraries()?;
    }
    if target != "windows" {
        return Ok(());
    }

    // Explorer and the task switcher choose different sizes at different DPI.
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let icon = image::open("assets/elsewhere.png")?;
    let mut frames = Vec::new();
    for size in [16, 20, 24, 32, 40, 48, 64, 128, 256] {
        let pixels = icon
            .resize_exact(size, size, FilterType::Lanczos3)
            .to_rgba8();
        frames.push(IcoFrame::as_png(
            &pixels,
            size,
            size,
            image::ExtendedColorType::Rgba8,
        )?);
    }
    let ico = out.join("elsewhere.ico");
    IcoEncoder::new(fs::File::create(&ico)?).encode_images(&frames)?;
    let rc = out.join("elsewhere.rc");
    fs::write(
        &rc,
        format!("1 ICON \"{}\"\n", ico.to_string_lossy().replace('\\', "/")),
    )?;
    embed_resource::compile(rc, embed_resource::NONE)
        .manifest_optional()
        .expect("compile Elsewhere icon resources");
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
