//! release-please bumps Cargo.toml and package.json together. If one is ever
//! edited by hand, `--version`, the crate and the npm package would disagree.

use std::path::Path;

#[test]
fn package_json_and_cargo_toml_carry_the_same_version() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("package.json");
    let text = std::fs::read_to_string(path).expect("reads package.json");
    let pkg: serde_json::Value = serde_json::from_str(&text).expect("parses package.json");
    assert_eq!(
        pkg["version"].as_str(),
        Some(gitignore_sync::VERSION),
        "package.json and Cargo.toml disagree on the version"
    );
}
