use cargo_lock::Lockfile;

fn main() {
    let lockfile = Lockfile::load("Cargo.lock").unwrap();
    let package = lockfile
        .packages
        .into_iter()
        .find(|package| package.name.as_str() == "rustac")
        .unwrap();
    // When using a local path dependency the source is None; fall back to the version string.
    let precise = package
        .source
        .and_then(|s| s.precise().map(|p| p.to_string()))
        .unwrap_or_else(|| package.version.to_string());
    println!("cargo:rustc-env=RUSTAC_SHA={}", precise);
}
