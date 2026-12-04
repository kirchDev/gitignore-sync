//! `--version` comes from ../package.json, which release-please owns — the
//! same single source the TypeScript build inlines through vite's `define`.

fn main() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../package.json");
    println!("cargo:rerun-if-changed={path}");
    let text = std::fs::read_to_string(path).expect("read ../package.json");
    let pkg: serde_json::Value = serde_json::from_str(&text).expect("parse ../package.json");
    let version = pkg["version"].as_str().expect("package.json has a version");
    println!("cargo:rustc-env=APP_VERSION={version}");
}
