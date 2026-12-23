//! bumpthis bumps Cargo.toml and package.json together. If one is ever
//! edited by hand, `--version`, the crate and the npm package would disagree.

use std::path::Path;
use std::process::Command;

#[test]
fn piped_version_is_the_bare_number_even_with_color_forced() {
    let expected = format!("{}\n", gitignore_sync::VERSION);
    for flag in ["--version", "-v", "-V"] {
        let out = Command::new(env!("CARGO_BIN_EXE_gitignore-sync"))
            .arg(flag)
            .env_remove("NO_COLOR")
            .env("TERM", "xterm-256color")
            .env("COLORTERM", "truecolor")
            .env("FORCE_COLOR", "1")
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{flag}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(out.stdout, expected.as_bytes(), "{flag}");
        assert!(out.stderr.is_empty(), "{flag}: {:?}", out.stderr);
    }
}

#[cfg(target_os = "linux")]
#[test]
fn terminal_version_respects_no_color_and_dumb_terminals() {
    let script = Path::new("/usr/bin/script");
    if !script.exists() {
        return;
    }
    let version = gitignore_sync::VERSION;
    let plain = format!("{version}\r\n");
    let branded = format!(
        "\x1b[1m\x1b[38;5;75m#\x1b[39mgitignore-sync\x1b[38;5;75m:\x1b[39m\x1b[0m {version}\r\n"
    );
    for (term, no_color, expected) in [
        ("dumb", "", &plain),
        ("xterm-256color", "0", &plain),
        ("xterm-256color", "", &branded),
    ] {
        let out = Command::new(script)
            .args(["-qec", "exec \"$VERSION_BIN\" --version", "/dev/null"])
            .env_clear()
            .env("SHELL", "/bin/sh")
            .env("VERSION_BIN", env!("CARGO_BIN_EXE_gitignore-sync"))
            .env("TERM", term)
            .env("NO_COLOR", no_color)
            .env("FORCE_COLOR", "1")
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(
            out.stdout,
            expected.as_bytes(),
            "TERM={term} NO_COLOR={no_color}"
        );
    }
}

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

/// The README's install commands name a release tag. bumpthis rewrites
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

/// The installation page takes the install script from `main`, which installs
/// the latest release, and pins the action to this version. bumpthis
/// rewrites the pin, because the page is in its `version-files`.
#[test]
fn the_installation_page_installs_this_version() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let read = |rel: &str| std::fs::read_to_string(root.join(rel)).expect(rel);
    let path = "docs/1.getting-started/1.installation.md";
    let page = read(path);
    let version = gitignore_sync::VERSION;
    assert!(
        page.contains(
            "curl -fsSL https://raw.githubusercontent.com/kirchDev/gitignore-sync/main/install.sh | sh\n"
        ),
        "{path} has another install command"
    );
    assert!(
        page.contains(&format!(
            "kirchDev/gitignore-sync@v{version}\n  with:\n    version: '{version}'"
        )),
        "{path} pins another version of the action"
    );
    assert!(
        read("bumpthis.toml").contains(&format!("path = \"{path}\"\nupdater = \"generic\"")),
        "bumpthis does not update {path}"
    );
}

/// What the README tells people to run must be what exists: the verify-first
/// block is exactly the command this version prints, install.sh is in the
/// tree the raw URL takes it from, the release attaches it with its
/// signature, and the note on the first native release names the version
/// the action refuses below.
#[test]
fn the_readme_documents_what_this_release_ships() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let read = |rel: &str| std::fs::read_to_string(root.join(rel)).expect(rel);
    let readme = read("README.md");
    let verify = gitignore_sync::install::verified_install(
        gitignore_sync::VERSION,
        None,
        gitignore_sync::install::OWN_DIR,
    );
    assert!(
        readme.contains(&format!("```bash\n{verify}\n```")),
        "README.md's verify-first block is not the command self-update prints:\n{verify}"
    );
    assert!(
        root.join("install.sh").is_file(),
        "the raw URL needs install.sh"
    );
    let workflow = read(".github/workflows/release.yml");
    assert!(
        workflow.contains("for f in gitignore-sync-*.tar.gz install.sh SHA256SUMS; do"),
        "the release no longer signs install.sh"
    );
    let first = read("action.yml")
        .lines()
        .find_map(|l| l.trim().strip_prefix("FIRST_BINARY_RELEASE="))
        .expect("action.yml names its first binary release")
        .to_owned();
    assert!(
        readme.contains(&format!("ship from v{first} on")),
        "README.md names another first native release than action.yml (v{first})"
    );
}
