//! Builds the website into `dist/`:  cargo xtask build
//!
//! Rust -> WebAssembly -> browser glue -> smaller, older WebAssembly (needs `wasm-opt`), next to the page,
//! styles, fonts and icons from `web/`. The same folder goes to GitHub Pages and into the APK.
//!
//! "Older", because Android 10 came with a browser engine from 2019 and not every phone ever got a newer one.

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
    // The standard library says it was made for newer engines. Without that claim, the glue uses nothing newer either.
    let plain = target.join("omnitill-plain.wasm");
    fs::write(&plain, claim_nothing(&fs::read(target.join("wasm32-unknown-unknown/release/omnitill-app.wasm"))?)?)?;
    wasm_bindgen_cli_support::Bindgen::new().input_path(&plain).out_name("omnitill").web(true)?.omit_default_module_path(false).typescript(false).generate(&dist)?;
    optimise(&dist.join("omnitill_bg.wasm"))?;

    // One line of the glue is too new for that engine, and it would refuse the whole file because of it.
    let glue = fs::read_to_string(dist.join("omnitill.js"))?
        .replace(".exec(toStringOutput)?.[1]", ".exec(toStringOutput) || [])[1]")
        .replace("const className = /", "const className = (/");
    if let Some(line) = glue.lines().find(|l| l.contains("?.") || l.contains("??") || l.contains("||=")) {
        return Err(format!("the glue has syntax that Android 10 does not know: {}", line.trim()).into());
    }
    fs::write(dist.join("omnitill.js"), glue)?;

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

/// Rewrites what engines from 2019 lack into older instructions, and makes the file smaller.
fn optimise(wasm: &Path) -> Res<()> {
    let tool = env::var("WASM_OPT").unwrap_or_else(|_| "wasm-opt".into());
    let newer = ["--enable-bulk-memory", "--enable-nontrapping-float-to-int", "--enable-sign-ext", "--enable-mutable-globals"];
    let lower = ["--llvm-memory-copy-fill-lowering", "--llvm-nontrapping-fptoint-lowering", "--signext-lowering"];
    let run = Command::new(&tool).args(newer).args(lower).arg(wasm).arg("-o").arg(wasm).status();
    match run {
        Ok(s) if s.success() => {}
        Ok(_) => return Err("wasm-opt failed".into()),
        Err(_) => {
            eprintln!("note: wasm-opt is not installed, so the app is larger and does not start on older phones");
            return Ok(());
        }
    }
    // Reading it again with everything newer switched off proves that nothing newer is left.
    let ok = Command::new(tool).args(["-mvp", "--enable-mutable-globals", "-Oz"]).arg(wasm).arg("-o").arg(wasm).status()?;
    if ok.success() { Ok(()) } else { Err("the WebAssembly is too new for Android 10".into()) }
}

/// The same module with an empty list of the features it uses.
fn claim_nothing(wasm: &[u8]) -> Res<Vec<u8>> {
    const NAME: &[u8] = b"target_features";
    let (head, mut rest) = wasm.split_at_checked(8).ok_or("not WebAssembly")?;
    let mut out = head.to_vec();
    while let [id, body @ ..] = rest {
        let (size, body) = number(body)?;
        let (section, next) = body.split_at_checked(size).ok_or("a section is cut off")?;
        let named = *id == 0 && number(section).is_ok_and(|(n, s)| s.get(..n) == Some(NAME));
        if named {
            out.extend([0, NAME.len() as u8 + 2, NAME.len() as u8]);
            out.extend_from_slice(NAME);
            out.push(0);
        } else {
            out.extend_from_slice(&rest[..rest.len() - next.len()]);
        }
        rest = next;
    }
    Ok(out)
}

/// A number the way WebAssembly writes it: seven bits a byte, the lowest first.
fn number(bytes: &[u8]) -> Res<(usize, &[u8])> {
    let mut n = 0;
    for (i, b) in bytes.iter().enumerate().take(5) {
        n |= usize::from(b & 0x7f) << (7 * i);
        if b & 0x80 == 0 {
            return Ok((n, &bytes[i + 1..]));
        }
    }
    Err("a number is cut off".into())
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
