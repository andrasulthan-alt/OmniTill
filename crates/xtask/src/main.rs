//! Builds the website into `dist/`:  cargo xtask build
//!
//! Rust -> WebAssembly -> browser glue -> smaller WebAssembly (when `wasm-opt` is installed), next to
//! the page, styles, fonts and icons from `web/`. The same folder goes to GitHub Pages and into the APK.

use std::error::Error;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs};

type Res<T> = Result<T, Box<dyn Error>>;

fn main() -> Res<()> {
    match env::args().nth(1).as_deref() {
        Some("build") => build(),
        _ => Err("usage: cargo xtask build".into()),
    }
}

fn build() -> Res<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize()?;
    let dist = root.join("dist");
    let target = env::var_os("CARGO_TARGET_DIR").map_or_else(|| root.join("target"), PathBuf::from);

    let cargo = env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let ok = Command::new(cargo).args(["build", "--release", "--locked", "-p", "omnitill-app", "--target", "wasm32-unknown-unknown"]).current_dir(&root).status()?;
    if !ok.success() {
        return Err("the app did not compile".into());
    }

    if dist.exists() {
        fs::remove_dir_all(&dist)?;
    }
    copy(&root.join("web"), &dist)?;
    wasm_bindgen_cli_support::Bindgen::new()
        .input_path(target.join("wasm32-unknown-unknown/release/omnitill-app.wasm"))
        .out_name("omnitill")
        .web(true)?
        .omit_default_module_path(false)
        .typescript(false)
        .generate(&dist)?;
    optimise(&dist.join("omnitill_bg.wasm"))?;

    // The service worker gets the exact list of files and a version made from their contents,
    // so every change reaches installed apps and nobody has to remember to raise a number.
    let mut files = vec![];
    list(&dist, &dist, &mut files)?;
    files.retain(|f| f != "sw.js" && !f.ends_with(".txt") && !f.ends_with("-maskable.svg") && f != "icons/icon-maskable.svg");
    files.sort();
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for f in &files {
        for b in f.bytes().chain(fs::read(dist.join(f))?) {
            hash = (hash ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
        }
    }
    let sw = fs::read_to_string(dist.join("sw.js"))?;
    let names = files.iter().map(|f| format!("'{f}'")).collect::<Vec<_>>().join(", ");
    fs::write(dist.join("sw.js"), sw.replace("__VERSION__", &format!("{hash:016x}")).replace("/* __FILES__ */", &names))?;

    let total: u64 = files.iter().map(|f| fs::metadata(dist.join(f)).map_or(0, |m| m.len())).sum();
    let wasm = fs::metadata(dist.join("omnitill_bg.wasm"))?.len();
    println!("dist/: {} files, {} KB in all, {} KB of it WebAssembly", files.len() + 1, total / 1024, wasm / 1024);
    Ok(())
}

fn optimise(wasm: &Path) -> Res<()> {
    let tool = env::var("WASM_OPT").unwrap_or_else(|_| "wasm-opt".into());
    let features = ["bulk-memory", "nontrapping-float-to-int", "reference-types", "multivalue", "sign-ext", "mutable-globals"];
    let run = Command::new(tool).arg("-Oz").args(features.map(|f| format!("--enable-{f}"))).arg(wasm).arg("-o").arg(wasm).status();
    match run {
        Ok(s) if s.success() => Ok(()),
        Ok(_) => Err("wasm-opt failed".into()),
        Err(_) => {
            eprintln!("note: wasm-opt is not installed, so the WebAssembly is larger than it could be");
            Ok(())
        }
    }
}

fn copy(from: &Path, to: &Path) -> Res<()> {
    fs::create_dir_all(to)?;
    for e in fs::read_dir(from)? {
        let e = e?;
        let to = to.join(e.file_name());
        if e.file_type()?.is_dir() {
            copy(&e.path(), &to)?
        } else {
            fs::copy(e.path(), to)?;
        }
    }
    Ok(())
}

fn list(root: &Path, dir: &Path, out: &mut Vec<String>) -> Res<()> {
    for e in fs::read_dir(dir)? {
        let p = e?.path();
        if p.is_dir() { list(root, &p, out)? } else { out.push(p.strip_prefix(root)?.to_string_lossy().replace('\\', "/")) }
    }
    Ok(())
}
