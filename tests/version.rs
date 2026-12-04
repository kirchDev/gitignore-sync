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

/// The README's install commands name a release tag. release-please rewrites
/// every version between its `x-release-please-start-version` markers.
#[test]
fn the_readme_installs_this_version() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("README.md");
    let text = std::fs::read_to_string(path).expect("reads README.md");
    let mut blocks = 0;
    for block in text
        .split("<!-- x-release-please-start-version -->")
        .skip(1)
    {
        let block = block.split("<!-- x-release-please-end -->").next().unwrap();
        blocks += 1;
        let tags: Vec<&str> = block
            .split("/v")
            .skip(1)
            .map(|rest| rest.split('/').next().unwrap())
            .collect();
        assert!(!tags.is_empty(), "a release block names no tag:\n{block}");
        for tag in tags {
            assert_eq!(tag, gitignore_sync::VERSION, "README.md installs v{tag}");
        }
    }
    assert_eq!(blocks, 2, "README.md has two install blocks");
}
