fn main() {
    println!("cargo:rerun-if-env-changed=ANSIBOX_ENGINE");
    let path = std::env::var("ANSIBOX_ENGINE").unwrap_or_else(|_| "../ansibox.ps1".into());
    println!("cargo:rustc-env=ANSIBOX_ENGINE={path}");
}
