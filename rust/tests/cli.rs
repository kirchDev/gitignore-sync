//! The binary end to end, on a scratch repo: only what the pure suites cannot
//! show — which commands refuse to write, and with which exit code.

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use gitignore_sync::templates::current_template;

fn bin(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_gitignore-sync"))
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .env("GITIGNORE_SYNC_NO_UPDATE_CHECK", "1")
        .output()
        .expect("runs the binary")
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

/// A `.gitignore` whose `agents` block a newer binary rendered.
fn newer_repo() -> (tempfile::TempDir, String) {
    let next = current_template("agents").unwrap().version + 1;
    let text = format!(
        "# region gitignore-sync\n# stacks: core, agents\n# ─────────────────────────────────────────\n\n# region core@v1\n.DS_Store\n# endregion\n\n# region agents@v{next}\n.claude/settings.local.json\n.claude/worktrees/\n.codex/config.toml\n.opencode/auth.json\n# endregion\n\n# endregion\n"
    );
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join(".gitignore"), &text).unwrap();
    (dir, text)
}

#[test]
fn writing_commands_refuse_a_file_a_newer_binary_rendered() {
    let runs: &[&[&str]] = &[
        &["sync"],
        &["sync", "--dry-run"],
        &["add", "node"],
        &["remove", "agents"],
        &["edit"],
        &["init", "--force", "--yes"],
    ];
    for args in runs {
        let (dir, text) = newer_repo();
        let out = bin(dir.path(), args);
        assert_eq!(out.status.code(), Some(1), "{args:?}: {}", stderr(&out));
        let err = stderr(&out);
        assert!(err.contains("@v"), "{args:?} names the version: {err}");
        assert!(err.contains("Nothing was written."), "{args:?}: {err}");
        assert!(
            err.contains("gitignore-sync self-update"),
            "{args:?}: {err}"
        );
        let after = fs::read_to_string(dir.path().join(".gitignore")).unwrap();
        assert_eq!(after, text, "{args:?} left the file alone");
    }
}

#[test]
fn check_fails_on_a_file_a_newer_binary_rendered() {
    let (dir, _) = newer_repo();
    for args in [&["check"][..], &["check", "--recursive"][..]] {
        let out = bin(dir.path(), args);
        assert_eq!(out.status.code(), Some(1), "{args:?}");
        let err = stderr(&out);
        assert!(err.contains("newer than this gitignore-sync"), "{err}");
        assert!(!err.contains("out of sync"), "not reported as drift: {err}");
    }
}

#[test]
fn check_still_passes_a_file_in_sync() {
    let dir = tempfile::tempdir().unwrap();
    let init = bin(dir.path(), &["init", "--stacks=core,agents"]);
    assert_eq!(init.status.code(), Some(0), "{}", stderr(&init));
    let out = bin(dir.path(), &["check"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
}
