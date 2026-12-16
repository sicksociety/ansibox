use std::{env, fs, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-env-changed=ANSIBOX_ENGINE");
    let path = env::var("ANSIBOX_ENGINE").unwrap_or_else(|_| "../ansibox.ps1".into());
    println!("cargo:rustc-env=ANSIBOX_ENGINE={path}");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_version();
    }
}

fn embed_version() {
    println!("cargo:rerun-if-changed=windows/ansibox.rc");
    println!("cargo:rerun-if-env-changed=RC");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let source = out.join("ansibox.rc");
    let version = env!("CARGO_PKG_VERSION");
    let numbers = format!(
        "{},{},{},0",
        env!("CARGO_PKG_VERSION_MAJOR"),
        env!("CARGO_PKG_VERSION_MINOR"),
        env!("CARGO_PKG_VERSION_PATCH")
    );
    let template = include_str!("windows/ansibox.rc");
    fs::write(
        &source,
        template
            .replace("@NUMBERS@", &numbers)
            .replace("@VERSION@", version),
    )
    .expect("write Windows version resource");

    let msvc = env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc");
    let object = out.join(if msvc { "ansibox.res" } else { "ansibox.o" });
    let mut compiler = Command::new(env::var_os("RC").unwrap_or_else(|| {
        if msvc {
            windows_sdk_rc().into_os_string()
        } else {
            "windres".into()
        }
    }));
    if msvc {
        compiler.args(["/nologo", "/fo"]).arg(&object).arg(&source);
    } else {
        compiler
            .arg(&source)
            .args(["-O", "coff", "-o"])
            .arg(&object);
    }
    let status = compiler
        .status()
        .expect("install the Windows SDK or set RC to the resource compiler");
    assert!(status.success(), "Windows resource compilation failed");
    println!("cargo:rustc-link-arg-bin=ansibox={}", object.display());
}

// The Windows SDK tools are often absent from PATH outside a developer shell.
fn windows_sdk_rc() -> PathBuf {
    let root = PathBuf::from(env::var_os("ProgramFiles(x86)").unwrap_or_default());
    fs::read_dir(root.join("Windows Kits/10/bin"))
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|entry| entry.path().join("x64/rc.exe"))
        .filter(|path| path.is_file())
        .max()
        .unwrap_or_else(|| "rc.exe".into())
}
