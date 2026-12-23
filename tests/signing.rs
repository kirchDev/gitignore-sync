//! The release key lives in four places, because each consumer reads it on
//! its own: minisign.pub (the source), install.sh (runs before any binary
//! exists), Cargo.toml (cargo-binstall) and the binary (`self-update`). A
//! rotated key that misses one of them breaks that path, or worse, keeps
//! trusting the old key there.

use std::path::Path;

fn read(rel: &str) -> String {
    std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(rel))
        .unwrap_or_else(|e| panic!("reads {rel}: {e}"))
}

fn source_key() -> String {
    let text = read("minisign.pub");
    let mut lines = text.lines();
    assert!(
        lines
            .next()
            .is_some_and(|l| l.starts_with("untrusted comment:")),
        "minisign.pub starts with its comment line"
    );
    lines
        .next()
        .expect("minisign.pub has a key line")
        .to_owned()
}

#[test]
fn install_sh_carries_the_release_key() {
    let key = source_key();
    assert!(
        read("install.sh").contains(&format!("\nPUBKEY=\"{key}\"\n")),
        "install.sh's PUBKEY differs from minisign.pub"
    );
}

#[test]
fn cargo_toml_carries_the_release_key_for_binstall() {
    let key = source_key();
    assert!(
        read("Cargo.toml").contains(&format!("\npubkey = \"{key}\"\n")),
        "Cargo.toml's binstall pubkey differs from minisign.pub"
    );
}

#[test]
fn the_binary_carries_the_release_key_for_self_update() {
    let key = source_key();
    let binary = std::fs::read(env!("CARGO_BIN_EXE_gitignore-sync")).unwrap();
    assert!(
        binary
            .windows(key.len())
            .any(|window| window == key.as_bytes()),
        "the binary does not embed minisign.pub's key"
    );
}

#[test]
fn the_release_workflow_signs_the_trusted_comment_self_update_checks() {
    let expected = gitignore_sync::release::trusted_comment("${TAG}", "${f}", "${digest}");
    assert!(
        read(".github/workflows/release.yml").contains(&format!("-t \"{expected}\"")),
        "release.yml signs another trusted comment than src/release.rs checks"
    );
}

#[test]
fn install_sh_checks_the_same_trusted_comment() {
    let expected = gitignore_sync::release::trusted_comment("${tag}", "${archive}", "${actual}");
    assert!(
        read("install.sh").contains(&format!("[ \"$signed\" = \"{expected}\" ]")),
        "install.sh checks another trusted comment than release.yml signs"
    );
}

#[test]
fn the_readme_prints_the_release_key() {
    let key = source_key();
    assert!(
        read("README.md").contains(&format!("minisign -V -P {key} -m install.sh")),
        "README.md's verify-first command differs from minisign.pub"
    );
}

#[test]
fn the_npm_job_packs_only_archives_signed_for_this_release() {
    let workflow = read(".github/workflows/release.yml");
    let expected = gitignore_sync::release::trusted_comment("${TAG}", "${f}", "${have}");
    assert!(
        workflow.contains(&format!("[ \"$signed\" != \"{expected}\" ]")),
        "the npm job checks another trusted comment than the release signs"
    );
    let (_, job) = workflow.split_once("\n  npm:\n").expect("the job");
    let (job, _) = job.split_once("\n  homebrew:\n").expect("the next job");
    assert!(job.contains("name: signed-release"));
    assert!(!job.contains("gh release download"));
}

#[test]
fn the_homebrew_job_names_only_archives_signed_for_this_release() {
    let workflow = read(".github/workflows/release.yml");
    let (_, job) = workflow.split_once("\n  homebrew:\n").expect("the job");
    let check = job.find("verify \"$f\"").expect("checks every archive");
    let write = job.find("sed -i").expect("writes the checksums");
    assert!(check < write, "the formula is written before the check");
    assert!(job.contains("minisign -V -q -p \"$key\""));
    assert!(job.contains("gitignore-sync tag=${TAG} file=$1 sha256="));
}

#[test]
fn a_release_stays_a_draft_until_it_is_signed() {
    let config: toml::Table = toml::from_str(&read("bumpthis.toml")).unwrap();
    assert_eq!(config["draft"].as_bool(), Some(true));
    // `v0` moves in the publish job, not when the draft is created.
    assert!(!config.contains_key("major-tag"));
    let workflow = read(".github/workflows/release.yml");
    // A public release is never built and uploaded again.
    assert!(
        workflow.contains("if [ \"$draft\" = true ]; then\n            echo \"tag-name=$tag\"")
    );
    let publish = workflow
        .find("gh release edit \"$TAG\" --draft=false")
        .unwrap();
    assert!(workflow.find("name: Sign and checksum").unwrap() < publish);
    assert!(publish < workflow.find("  crate:").unwrap());
}
