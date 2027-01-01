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

fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// Far past the newest `agents` version, not just one step: the guard is a
/// comparison, not an off-by-one.
fn far_agents() -> u64 {
    current_template("agents").unwrap().version + 8
}

/// What `init --stacks=core,agents` writes.
fn current_text() -> String {
    let dir = tempfile::tempdir().unwrap();
    let init = bin(dir.path(), &["init", "--stacks=core,agents"]);
    assert_eq!(init.status.code(), Some(0), "{}", stderr(&init));
    fs::read_to_string(dir.path().join(".gitignore")).unwrap()
}

/// A `.gitignore` whose `agents` block a newer binary rendered.
fn newer_repo() -> (tempfile::TempDir, String) {
    let next = far_agents();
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
        &["init", "--yes"],
        &["init", "--stacks=core"],
    ];
    for args in runs {
        let (dir, text) = newer_repo();
        let out = bin(dir.path(), args);
        assert_eq!(out.status.code(), Some(1), "{args:?}: {}", stderr(&out));
        let err = stderr(&out);
        let marker = format!("agents@v{}", far_agents());
        assert!(err.contains(&marker), "{args:?} names {marker}: {err}");
        assert!(
            !err.contains("already carries a managed region"),
            "{args:?} gives no advice that ends in the same refusal: {err}"
        );
        assert!(err.contains("Nothing was written."), "{args:?}: {err}");
        assert!(
            err.contains("gitignore-sync self-update"),
            "{args:?}: {err}"
        );
        assert_eq!(stdout(&out), "", "{args:?} prints no preview");
        let after = fs::read_to_string(dir.path().join(".gitignore")).unwrap();
        assert_eq!(after, text, "{args:?} left the file alone");
    }
}

#[test]
fn a_users_own_versioned_region_is_not_a_newer_block() {
    let dir = tempfile::tempdir().unwrap();
    let own = "# region node@v99\nlocal-rule\n# endregion\n";
    fs::write(dir.path().join(".gitignore"), own).unwrap();
    let init = bin(dir.path(), &["init", "--stacks=core"]);
    assert_eq!(init.status.code(), Some(0), "{}", stderr(&init));
    let text = fs::read_to_string(dir.path().join(".gitignore")).unwrap();
    assert!(text.ends_with(&format!("\n\n{own}")), "{text}");
    for args in [&["sync"][..], &["check"], &["add", "agents"]] {
        let out = bin(dir.path(), args);
        assert_eq!(out.status.code(), Some(0), "{args:?}: {}", stderr(&out));
    }
}

#[test]
fn a_newer_block_in_a_second_region_is_refused_too() {
    let dir = tempfile::tempdir().unwrap();
    let first = current_text();
    let second = first.replace(
        &format!("agents@v{}", current_template("agents").unwrap().version),
        &format!("agents@v{}", far_agents()),
    );
    let text = format!(
        "{first}
{second}"
    );
    fs::write(dir.path().join(".gitignore"), &text).unwrap();
    for args in [&["sync"][..], &["check"][..]] {
        let out = bin(dir.path(), args);
        assert_eq!(out.status.code(), Some(1), "{args:?}: {}", stderr(&out));
    }
    let after = fs::read_to_string(dir.path().join(".gitignore")).unwrap();
    assert_eq!(after, text);
}

#[test]
fn check_recursive_fails_on_a_newer_child_below_a_current_root() {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join(".gitignore"), current_text()).unwrap();
    let child = root.path().join("apps").join("web");
    fs::create_dir_all(&child).unwrap();
    let (newer, text) = newer_repo();
    fs::write(child.join(".gitignore"), text).unwrap();
    drop(newer);

    let out = bin(root.path(), &["check", "--recursive"]);
    assert_eq!(out.status.code(), Some(1), "{}", stderr(&out));
    assert!(
        stderr(&out).contains("apps/web/.gitignore"),
        "{}",
        stderr(&out)
    );
    assert!(
        stdout(&out).contains(".gitignore is in sync."),
        "root passes"
    );
}

#[test]
fn a_write_is_refused_when_the_file_changed_after_it_was_read() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(".gitignore");
    let before = current_text();
    let d = dir.path().to_str().unwrap();
    let file = path.to_str().unwrap();

    // A newer version landed while the prompt was open.
    let (_, newer) = newer_repo();
    fs::write(&path, &newer).unwrap();
    let code = gitignore_sync::commands::write_checked(d, file, &before, "x\n").unwrap();
    assert_eq!(code, 1);
    assert_eq!(fs::read_to_string(&path).unwrap(), newer);

    // Any other change, too.
    fs::write(&path, format!("{before}local\n")).unwrap();
    let code = gitignore_sync::commands::write_checked(d, file, &before, "x\n").unwrap();
    assert_eq!(code, 1);

    // Unchanged: written.
    fs::write(&path, &before).unwrap();
    let code = gitignore_sync::commands::write_checked(d, file, &before, "x\n").unwrap();
    assert_eq!(code, 0);
    assert_eq!(fs::read_to_string(&path).unwrap(), "x\n");
}

#[test]
fn info_does_not_call_a_newer_file_in_sync() {
    let (dir, _) = newer_repo();
    let out = bin(dir.path(), &["info", "--json"]);
    assert_eq!(out.status.code(), Some(0));
    let info: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(info["repository"]["status"], "newer version");
}

#[test]
fn audit_counts_a_newer_block_s_unknown_line_as_left_over() {
    let (dir, _) = newer_repo();
    let out = bin(dir.path(), &["audit", "--json", "."]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let report: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        report["files"][0]["leftovers"],
        serde_json::json!([".opencode/auth.json"])
    );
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

#[test]
fn sync_keeps_a_block_declared_after_a_line_separator() {
    let dir = tempfile::tempdir().unwrap();
    let text = "# region gitignore-sync\n# stacks: \u{2028}custom\n# ─────────────────────────────────────────\n\n# region custom@v1\nonly-here\n# endregion\n\n# endregion\n";
    fs::write(dir.path().join(".gitignore"), text).unwrap();
    let out = bin(dir.path(), &["sync"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert_eq!(
        fs::read_to_string(dir.path().join(".gitignore")).unwrap(),
        text
    );
}

#[test]
fn check_recursive_fails_on_a_drifted_cr_only_child() {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join(".gitignore"), current_text()).unwrap();
    fs::create_dir_all(root.path().join("app")).unwrap();
    fs::write(
        root.path().join("app").join(".gitignore"),
        "# region gitignore-sync\r# stacks: core\r# endregion\r",
    )
    .unwrap();
    let out = bin(root.path(), &["check", "--recursive"]);
    assert_eq!(out.status.code(), Some(1), "{}", stdout(&out));
}

#[test]
fn a_failing_check_stays_failed_when_stderr_is_closed() {
    let dir = tempfile::tempdir().unwrap();
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    let status = Command::new(env!("CARGO_BIN_EXE_gitignore-sync"))
        .arg("check")
        .current_dir(dir.path())
        .stdout(std::process::Stdio::null())
        .stderr(writer)
        .status()
        .unwrap();
    assert_eq!(status.code(), Some(1));
}

#[test]
fn a_closed_stdout_pipe_ends_quietly_with_the_command_s_own_code() {
    let dir = tempfile::tempdir().unwrap();
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    let out = Command::new(env!("CARGO_BIN_EXE_gitignore-sync"))
        .arg("list")
        .current_dir(dir.path())
        .stdout(writer)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(stderr(&out), "");
}

#[cfg(target_os = "linux")]
#[test]
fn a_full_disk_under_stdout_fails_the_command() {
    let dir = tempfile::tempdir().unwrap();
    for args in [&["info", "--json"][..], &["list"][..]] {
        let out = Command::new(env!("CARGO_BIN_EXE_gitignore-sync"))
            .args(args)
            .current_dir(dir.path())
            .stdout(fs::File::create("/dev/full").unwrap())
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(1), "{args:?}");
        assert!(
            stderr(&out).contains("could not write to stdout"),
            "{args:?}"
        );
    }
}

#[test]
fn dash_v_prints_the_bare_version() {
    let dir = tempfile::tempdir().unwrap();
    let out = bin(dir.path(), &["-v"]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(stdout(&out), format!("{}\n", gitignore_sync::VERSION));
}

#[cfg(unix)]
#[test]
fn a_directory_argument_that_is_not_utf8_is_refused_without_a_panic() {
    use std::os::unix::ffi::OsStrExt;
    let dir = tempfile::tempdir().unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_gitignore-sync"))
        .arg("list")
        .arg(std::ffi::OsStr::from_bytes(b"\xff"))
        .current_dir(dir.path())
        .output()
        .unwrap();
    let err = stderr(&out);
    assert_eq!(out.status.code(), Some(1), "{err}");
    assert!(err.contains("\\xFF is not valid UTF-8"), "{err}");
    assert!(!err.contains("panicked"), "{err}");
}

#[cfg(unix)]
#[test]
fn a_stack_name_that_is_not_utf8_is_still_read_as_node_did() {
    use std::os::unix::ffi::OsStrExt;
    let dir = tempfile::tempdir().unwrap();
    let init = bin(dir.path(), &["init", "--stacks=core"]);
    assert_eq!(init.status.code(), Some(0), "{}", stderr(&init));
    let out = Command::new(env!("CARGO_BIN_EXE_gitignore-sync"))
        .arg("add")
        .arg(std::ffi::OsStr::from_bytes(b"\xff"))
        .current_dir(dir.path())
        .env("NO_COLOR", "1")
        .output()
        .unwrap();
    let err = stderr(&out);
    assert_eq!(out.status.code(), Some(1), "{err}");
    assert!(err.contains('\u{FFFD}'), "{err}");
    assert!(!err.contains("panicked"), "{err}");
}

#[test]
fn info_fails_when_the_gitignore_cannot_be_read() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join(".gitignore")).unwrap();
    let out = bin(dir.path(), &["info", "--json"]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(stdout(&out), "");
    assert!(stderr(&out).contains(".gitignore"), "{}", stderr(&out));
}

#[test]
fn a_failed_write_names_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let out = bin(dir.path(), &["init", "missing-dir", "--stacks=core"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        stderr(&out).contains("missing-dir/.gitignore"),
        "{}",
        stderr(&out)
    );
}

fn info_build_kind(binary: &Path) -> String {
    // A freshly copied executable can be "text file busy" for a moment while
    // a parallel test forks with the copy's write handle still inherited.
    let mut attempts = 0;
    let out = loop {
        match Command::new(binary)
            .args(["info", "--json"])
            .env("GITIGNORE_SYNC_NO_UPDATE_CHECK", "1")
            .output()
        {
            Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy && attempts < 50 => {
                attempts += 1;
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            other => break other.unwrap(),
        }
    };
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let info: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    info["build"]["kind"].as_str().unwrap().to_owned()
}

fn copy_binary(to: &Path) -> std::path::PathBuf {
    fs::create_dir_all(to).unwrap();
    let target = to.join("gitignore-sync");
    fs::copy(env!("CARGO_BIN_EXE_gitignore-sync"), &target).unwrap();
    target
}

#[test]
fn info_tells_a_single_executable_from_a_vendored_copy_and_a_dev_build() {
    let root = tempfile::tempdir().unwrap();

    let loose = copy_binary(&root.path().join("loose"));
    assert_eq!(info_build_kind(&loose), "standalone");

    // Installed into a consumer's checkout: the consumer's .git is not ours.
    let consumer = root.path().join("consumer");
    fs::create_dir_all(consumer.join(".git")).unwrap();
    let vendored = consumer.join("vendor").join("gitignore-sync");
    fs::create_dir_all(&vendored).unwrap();
    fs::write(
        vendored.join("Cargo.toml"),
        "[package]\nname = \"gitignore-sync\"\n",
    )
    .unwrap();
    let copy = copy_binary(&vendored.join("target"));
    assert_eq!(info_build_kind(&copy), "release");

    // Another package that only names a binary gitignore-sync.
    let other = root.path().join("other");
    fs::create_dir_all(other.join(".git")).unwrap();
    fs::write(
        other.join("Cargo.toml"),
        "[package]\nname = \"other\"\n\n[[bin]]\nname = \"gitignore-sync\"\n",
    )
    .unwrap();
    let foreign = copy_binary(&other.join("target"));
    assert_eq!(info_build_kind(&foreign), "standalone");

    // Our own work tree.
    fs::create_dir_all(vendored.join(".git")).unwrap();
    assert_eq!(info_build_kind(&copy), "linked");
}

#[test]
fn a_second_run_waits_for_the_first_and_then_sees_its_change() {
    let dir = tempfile::tempdir().unwrap();
    let init = bin(dir.path(), &["init", "--stacks=core"]);
    assert_eq!(init.status.code(), Some(0), "{}", stderr(&init));
    // Stand in for a first run holding the directory from read to rename.
    let held = fs::File::open(dir.path()).unwrap();
    held.lock().unwrap();
    let second = Command::new(env!("CARGO_BIN_EXE_gitignore-sync"))
        .args(["add", "agents"])
        .current_dir(dir.path())
        .env("NO_COLOR", "1")
        .env("GITIGNORE_SYNC_NO_UPDATE_CHECK", "1")
        .stderr(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    std::thread::sleep(std::time::Duration::from_millis(500));
    let path = dir.path().join(".gitignore");
    let first = fs::read_to_string(&path).unwrap() + "\nwritten-by-the-first-run\n";
    fs::write(&path, &first).unwrap();
    held.unlock().unwrap();
    let out = second.wait_with_output().unwrap();
    assert_eq!(out.status.code(), Some(1), "{}", stdout(&out));
    assert!(
        stderr(&out).contains("changed while this command ran"),
        "{}",
        stderr(&out)
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), first);
}

#[test]
fn a_write_replaces_the_file_whole_and_keeps_its_mode_and_link() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let real = dir.path().join("shared.gitignore");
    fs::write(&real, "").unwrap();
    fs::set_permissions(&real, fs::Permissions::from_mode(0o600)).unwrap();
    std::os::unix::fs::symlink("shared.gitignore", dir.path().join(".gitignore")).unwrap();
    let init = bin(dir.path(), &["init", "--stacks=core"]);
    assert_eq!(init.status.code(), Some(0), "{}", stderr(&init));
    assert!(
        fs::symlink_metadata(dir.path().join(".gitignore"))
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert!(
        fs::read_to_string(&real)
            .unwrap()
            .contains("# region core@v1")
    );
    assert_eq!(
        fs::metadata(&real).unwrap().permissions().mode() & 0o777,
        0o600
    );
    let left: Vec<_> = fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|n| n.ends_with(".tmp"))
        .collect();
    assert!(left.is_empty(), "{left:?}");
}

/// Every report with `--json` also comes as `--format yaml`: the same
/// structure, so read back it is the same value. Strings that YAML would
/// misread bare — a stack named `yes`, a directory named `123` or `on` —
/// come back as strings.
#[test]
fn yaml_reports_read_back_as_their_json() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["123", "on", "no: way", "# not a comment", "ü"] {
        let sub = dir.path().join(name);
        fs::create_dir_all(&sub).unwrap();
        fs::write(sub.join(".gitignore"), "yes\nnull\n~\n.DS_Store\n").unwrap();
    }
    fs::write(
        dir.path().join(".gitignore"),
        "# region gitignore-sync\n# stacks: core\n# ─────────────────────────────────────────\n\n# region core@v1\n.DS_Store\n# endregion\n\n# endregion\n\nyes\n",
    )
    .unwrap();
    for args in [
        &["info"][..],
        &["audit", "--recursive", "."][..],
        &["audit", "123", "on", "no: way", "# not a comment", "ü"][..],
    ] {
        let json = bin(dir.path(), &[args, &["--json"]].concat());
        let yaml = bin(dir.path(), &[args, &["--format", "yaml"]].concat());
        let format_json = bin(dir.path(), &[args, &["--format", "json"]].concat());
        assert_eq!(json.status.code(), yaml.status.code(), "{args:?}");
        assert_eq!(json.stdout, format_json.stdout, "{args:?}");
        let json: serde_json::Value = serde_json::from_slice(&json.stdout).unwrap();
        let yaml_text = stdout(&yaml);
        let yaml: serde_json::Value = serde_saphyr::from_str(&yaml_text).unwrap();
        assert_eq!(yaml, json, "{args:?}\n{yaml_text}");
    }
}

#[test]
fn json_and_format_yaml_together_are_a_usage_error() {
    let dir = tempfile::tempdir().unwrap();
    for command in [&["info"][..], &["audit"][..], &["self-update"][..]] {
        let out = bin(
            dir.path(),
            &[command, &["--json", "--format", "yaml"]].concat(),
        );
        assert_eq!(out.status.code(), Some(2), "{command:?}");
        assert!(
            stderr(&out).contains("Conflicting output selections"),
            "{}",
            stderr(&out)
        );
        assert!(out.stdout.is_empty());
        let out = bin(dir.path(), &[command, &["--format", "toml"]].concat());
        assert_eq!(out.status.code(), Some(2), "{command:?}");
    }
}

/// A read-only `.gitignore` refuses the write, as a direct write did, even
/// though the directory would let a rename replace it.
#[test]
fn a_read_only_gitignore_is_not_replaced() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(".gitignore");
    fs::write(&path, "mine\n").unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o444)).unwrap();
    // Root writes through any mode bit: nothing to prove there.
    if fs::OpenOptions::new().write(true).open(&path).is_ok() {
        return;
    }
    let out = bin(dir.path(), &["init", "--stacks=core"]);
    assert_eq!(out.status.code(), Some(1), "{}", stdout(&out));
    assert!(stderr(&out).contains("could not write"), "{}", stderr(&out));
    assert_eq!(fs::read_to_string(&path).unwrap(), "mine\n");
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
}

/// Linux follows 40 links on one path, and so does the write: the 40th
/// leads to the file, a 41st is refused. macOS stops at 32.
#[cfg(target_os = "linux")]
#[test]
fn a_chain_of_forty_links_is_followed_like_the_kernel_does() {
    for (links, ok) in [(40, true), (41, false)] {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("real"), "").unwrap();
        // .gitignore -> l1 -> l2 -> ... -> real: `links` links in all.
        let name = |i: usize| match i {
            0 => ".gitignore".to_owned(),
            i if i == links => "real".to_owned(),
            i => format!("l{i}"),
        };
        for i in 0..links {
            std::os::unix::fs::symlink(name(i + 1), dir.path().join(name(i))).unwrap();
        }
        // The kernel sometimes refuses even a chain it allows: a lookup it has
        // to start over can count its links twice. A limit of our own that is
        // too low would refuse every time.
        let out = (0..20)
            .map(|_| bin(dir.path(), &["init", "--stacks=core"]))
            .find(|out| !ok || !stderr(out).contains("Too many levels of symbolic links"))
            .expect("40 links are followed at least once in 20 runs");
        assert_eq!(out.status.success(), ok, "{links}: {}", stderr(&out));
        let written = fs::read_to_string(dir.path().join("real")).unwrap();
        assert_eq!(written.contains("# region core@v1"), ok, "{links}");
    }
}

/// A `.gitignore` linked to a file that does not exist yet gets that file,
/// and keeps its link — as a direct write through the link did.
#[cfg(unix)]
#[test]
fn a_dangling_link_gets_its_file() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("shared")).unwrap();
    std::os::unix::fs::symlink("shared/gitignore", dir.path().join(".gitignore")).unwrap();
    let out = bin(dir.path(), &["init", "--stacks=core"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert!(
        fs::read_to_string(dir.path().join("shared/gitignore"))
            .unwrap()
            .contains("# region core@v1")
    );
    assert!(
        fs::symlink_metadata(dir.path().join(".gitignore"))
            .unwrap()
            .file_type()
            .is_symlink()
    );
}

#[test]
fn list_names_the_lines_an_earlier_block_covers_and_where_a_stack_came_from() {
    let dir = tempfile::tempdir().unwrap();
    let init = bin(dir.path(), &["init", "--stacks=core,cpp,fortran"]);
    assert_eq!(init.status.code(), Some(0), "{}", stderr(&init));
    let out = bin(dir.path(), &["list"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let text = format!("{}{}", stdout(&out), stderr(&out));
    assert!(text.contains("lines covered by cpp: *.d, *.slo"), "{text}");
    assert!(
        text.contains("github/gitignore Fortran.gitignore@"),
        "{text}"
    );
    assert!(text.contains("language"), "{text}");
}

#[test]
fn a_second_sync_leaves_an_empty_covered_block_alone() {
    let dir = tempfile::tempdir().unwrap();
    let init = bin(dir.path(), &["init", "--stacks=core,cpp,fortran"]);
    assert_eq!(init.status.code(), Some(0), "{}", stderr(&init));
    let text = fs::read_to_string(dir.path().join(".gitignore")).unwrap();
    assert!(
        text.contains("# region fortran@v1\n# endregion\n"),
        "{text}"
    );
    let check = bin(dir.path(), &["check"]);
    assert_eq!(check.status.code(), Some(0), "{}", stderr(&check));
}

/// What `audit` leaves over in a repo whose `.gitignore` is `text`.
fn audit_leftovers(text: &str) -> serde_json::Value {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join(".gitignore"), text).unwrap();
    let out = bin(dir.path(), &["audit", "--json", "."]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let report: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    report["files"][0]["leftovers"].clone()
}

#[test]
fn audit_measures_an_imported_block_s_lines_like_hand_written_ones() {
    let dir = tempfile::tempdir().unwrap();
    let init = bin(dir.path(), &["init", "--stacks=tex"]);
    assert_eq!(init.status.code(), Some(0), "{}", stderr(&init));
    let managed = fs::read_to_string(dir.path().join(".gitignore")).unwrap();
    let plain: String = current_template("tex")
        .unwrap()
        .lines
        .iter()
        .map(|l| format!("{l}\n"))
        .collect();
    let leftovers = audit_leftovers(&managed);
    assert!(leftovers.as_array().unwrap().len() > 100, "{leftovers}");
    assert_eq!(leftovers, audit_leftovers(&plain));
}

#[test]
fn check_reports_equivalent_spellings_two_blocks_render_and_still_passes() {
    let dir = tempfile::tempdir().unwrap();
    let init = bin(dir.path(), &["init", "--stacks=node,bun"]);
    assert_eq!(init.status.code(), Some(0), "{}", stderr(&init));
    let text = fs::read_to_string(dir.path().join(".gitignore")).unwrap();
    assert!(text.contains("\nnode_modules\n") && text.contains("\nnode_modules/\n"));
    let check = bin(dir.path(), &["check"]);
    assert_eq!(check.status.code(), Some(0), "{}", stderr(&check));
    let err = stderr(&check);
    assert!(
        err.contains("node_modules / node_modules/ mean different things to git"),
        "{err}"
    );
}

/// A repo that commits the skills config and declares `agents` only.
fn skills_repo(declared: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join(".tituskirch-skills.json"), "{}\n").unwrap();
    let init = bin(dir.path(), &["init", &format!("--stacks={declared}")]);
    assert_eq!(init.status.code(), Some(0), "{}", stderr(&init));
    dir
}

const HINT: &str = "gitignore-sync add tituskirch-skills";

#[test]
fn check_and_sync_name_the_stack_a_newer_version_hands_a_line_to() {
    let dir = skills_repo("core,agents");
    let check = bin(dir.path(), &["check"]);
    assert_eq!(check.status.code(), Some(0), "{}", stderr(&check));
    assert!(stderr(&check).contains(HINT), "{}", stderr(&check));
    // In the directory it is about, the command needs no `--dir`.
    assert!(!stderr(&check).contains("--dir"), "{}", stderr(&check));
    let before = fs::read_to_string(dir.path().join(".gitignore")).unwrap();
    let sync = bin(dir.path(), &["sync"]);
    assert_eq!(sync.status.code(), Some(0), "{}", stderr(&sync));
    assert!(stderr(&sync).contains(HINT), "{}", stderr(&sync));
    // Named, never written.
    let after = fs::read_to_string(dir.path().join(".gitignore")).unwrap();
    assert_eq!(before, after);
    assert!(!after.contains("tituskirch-skills"));
}

#[test]
fn the_hint_needs_the_committed_config_and_an_undeclared_stack() {
    let dir = skills_repo("core,agents,tituskirch-skills");
    let check = bin(dir.path(), &["check"]);
    assert!(!stderr(&check).contains(HINT), "{}", stderr(&check));

    let dir = tempfile::tempdir().unwrap();
    let init = bin(dir.path(), &["init", "--stacks=core,agents"]);
    assert_eq!(init.status.code(), Some(0), "{}", stderr(&init));
    let check = bin(dir.path(), &["check"]);
    assert!(!stderr(&check).contains(HINT), "{}", stderr(&check));
}

/// Runs the `Add it:` command a run printed, from `cwd`, the way a shell
/// would, with this build standing in for `gitignore-sync`.
fn follow_hint(cwd: &Path, out: &Output) -> Output {
    let text = stderr(out);
    let command = text
        .lines()
        .find_map(|l| l.trim().strip_prefix("Add it: "))
        .unwrap_or_else(|| panic!("no hint in: {text}"));
    let args = command.strip_prefix("gitignore-sync ").unwrap();
    Command::new("sh")
        .arg("-c")
        .arg(format!("\"$0\" {args}"))
        .arg(env!("CARGO_BIN_EXE_gitignore-sync"))
        .current_dir(cwd)
        .env("NO_COLOR", "1")
        .env("GITIGNORE_SYNC_NO_UPDATE_CHECK", "1")
        .output()
        .expect("runs the hint")
}

/// The words of the `Add it:` command a run printed, as a shell splits and
/// unquotes them.
fn hint_words(out: &Output) -> Vec<String> {
    let text = stderr(out);
    let command = text
        .lines()
        .find_map(|l| l.trim().strip_prefix("Add it: "))
        .unwrap_or_else(|| panic!("no hint in: {text}"));
    let words = Command::new("sh")
        .arg("-c")
        .arg(format!("printf '%s\\n' {command}"))
        .output()
        .expect("splits the hint");
    String::from_utf8(words.stdout)
        .unwrap()
        .lines()
        .map(str::to_owned)
        .collect()
}

fn header(dir: &Path) -> String {
    let text = fs::read_to_string(dir.join(".gitignore")).unwrap();
    text.lines()
        .find(|l| l.starts_with("# stacks:"))
        .unwrap()
        .to_owned()
}

#[test]
fn the_hint_s_command_adds_the_stack_where_the_hint_was_found() {
    for args in [
        &["check", "--recursive"][..],
        &["check", "pkg with space"],
        &["sync", "pkg with space"],
    ] {
        let root = tempfile::tempdir().unwrap();
        let init = bin(root.path(), &["init", "--stacks=core"]);
        assert_eq!(init.status.code(), Some(0), "{}", stderr(&init));
        let child = root.path().join("pkg with space");
        fs::create_dir_all(&child).unwrap();
        fs::write(child.join(".tituskirch-skills.json"), "{}\n").unwrap();
        let init = bin(&child, &["init", "--stacks=core,agents"]);
        assert_eq!(init.status.code(), Some(0), "{}", stderr(&init));

        let run = bin(root.path(), args);
        assert_eq!(run.status.code(), Some(0), "{args:?}: {}", stderr(&run));
        let added = follow_hint(root.path(), &run);
        assert_eq!(added.status.code(), Some(0), "{args:?}: {}", stderr(&added));
        assert!(header(&child).contains("tituskirch-skills"), "{args:?}");
        assert!(
            !header(root.path()).contains("tituskirch-skills"),
            "{args:?}"
        );
    }
}

/// The directory a command resolved — `..` lexically, as it reads and
/// writes, then symlinks — printed absolute in the `=` form, so neither a
/// link nor a leading `-` sends the suggestion elsewhere.
#[test]
fn the_hint_names_the_directory_the_command_resolved() {
    for (target, child) in [("pkg/link/..", "pkg"), ("-pkg", "-pkg")] {
        for command in ["check", "sync"] {
            let root = tempfile::tempdir().unwrap();
            let init = bin(root.path(), &["init", "--stacks=core"]);
            assert_eq!(init.status.code(), Some(0), "{}", stderr(&init));
            let dir = root.path().join(child);
            fs::create_dir_all(&dir).unwrap();
            fs::create_dir_all(root.path().join("sibling")).unwrap();
            std::os::unix::fs::symlink("../sibling", dir.join("link")).unwrap();
            fs::write(dir.join(".tituskirch-skills.json"), "{}\n").unwrap();
            let init = bin(&dir, &["init", "--stacks=core,agents"]);
            assert_eq!(init.status.code(), Some(0), "{}", stderr(&init));

            let run = bin(root.path(), &[command, "--", target]);
            let case = format!("{command} -- {target}");
            assert_eq!(run.status.code(), Some(0), "{case}: {}", stderr(&run));
            let canonical = fs::canonicalize(&dir).unwrap();
            let flag = format!("--dir={}", canonical.display());
            assert!(hint_words(&run).contains(&flag), "{case}: {}", stderr(&run));
            let added = follow_hint(root.path(), &run);
            assert_eq!(added.status.code(), Some(0), "{case}: {}", stderr(&added));
            assert!(header(&dir).contains("tituskirch-skills"), "{case}");
            assert!(!header(root.path()).contains("tituskirch-skills"), "{case}");
        }
    }
}

/// A path that is not valid UTF-8 cannot be printed without changing it, and
/// a changed path can name another directory: the hint names the stack and
/// prints no command. macOS file systems refuse such a name outright.
#[cfg(target_os = "linux")]
#[test]
fn the_hint_prints_no_command_for_a_path_that_is_not_utf8() {
    use std::os::unix::ffi::OsStrExt;
    for command in ["check", "sync"] {
        let root = tempfile::tempdir().unwrap();
        let raw = root.path().join(std::ffi::OsStr::from_bytes(b"pkg-\xff"));
        std::os::unix::fs::symlink(&raw, root.path().join("raw-alias")).unwrap();
        // The directory has no UTF-8 spelling; its `.gitignore` ends up in
        // one that has, or nothing would read it.
        fs::create_dir_all(&raw).unwrap();
        fs::create_dir_all(root.path().join("store")).unwrap();
        std::os::unix::fs::symlink("../store/gitignore", raw.join(".gitignore")).unwrap();
        // The lossy spelling of the raw name, as a directory of its own.
        let lossy = root.path().join("pkg-\u{FFFD}");
        for (dir, arg) in [(&raw, "raw-alias"), (&lossy, "pkg-\u{FFFD}")] {
            fs::create_dir_all(dir).unwrap();
            fs::write(dir.join(".tituskirch-skills.json"), "{}\n").unwrap();
            let init = bin(root.path(), &["init", "--stacks=core,agents", arg]);
            assert_eq!(init.status.code(), Some(0), "{}", stderr(&init));
        }

        let run = bin(root.path(), &[command, "raw-alias"]);
        let err = stderr(&run);
        assert_eq!(run.status.code(), Some(0), "{command}: {err}");
        assert!(err.contains("tituskirch-skills does"), "{command}: {err}");
        assert!(err.contains("not valid UTF-8"), "{command}: {err}");
        assert!(!err.contains("Add it:"), "{command}: {err}");
        assert!(!err.contains("--dir"), "{command}: {err}");
        assert!(!err.contains('\u{FFFD}'), "{command}: {err}");
        assert!(!header(&raw).contains("tituskirch-skills"), "{command}");
        assert!(!header(&lossy).contains("tituskirch-skills"), "{command}");
    }
}

#[test]
fn check_recursive_names_the_stack_for_a_child_repo_too() {
    let root = skills_repo("core");
    let child = root.path().join("pkg");
    fs::create_dir_all(&child).unwrap();
    fs::write(child.join(".tituskirch-skills.json"), "{}\n").unwrap();
    let init = bin(&child, &["init", "--stacks=core,agents"]);
    assert_eq!(init.status.code(), Some(0), "{}", stderr(&init));
    let check = bin(root.path(), &["check", "--recursive"]);
    assert_eq!(check.status.code(), Some(0), "{}", stderr(&check));
    assert!(stderr(&check).contains(HINT), "{}", stderr(&check));
}

/// A raw directory `pkg-\xff` and its lossy spelling `pkg-\u{FFFD}` side by
/// side under `root`, each holding the same managed `.gitignore` (`core`).
/// The raw one is written directly: the binary refuses to go there.
#[cfg(target_os = "linux")]
fn raw_and_lossy(root: &Path) -> (std::path::PathBuf, std::path::PathBuf) {
    use std::os::unix::ffi::OsStrExt;
    let raw = root.join(std::ffi::OsStr::from_bytes(b"pkg-\xff"));
    let lossy = root.join("pkg-\u{FFFD}");
    fs::create_dir_all(&lossy).unwrap();
    let init = bin(&lossy, &["init", "--stacks=core"]);
    assert_eq!(init.status.code(), Some(0), "{}", stderr(&init));
    fs::create_dir_all(&raw).unwrap();
    fs::copy(lossy.join(".gitignore"), raw.join(".gitignore")).unwrap();
    (raw, lossy)
}

#[cfg(target_os = "linux")]
#[test]
fn a_working_directory_that_is_not_utf8_is_refused() {
    let root = tempfile::tempdir().unwrap();
    let (raw, lossy) = raw_and_lossy(root.path());
    let core = fs::read(lossy.join(".gitignore")).unwrap();
    for args in [
        &["add", "tituskirch-skills"][..],
        &["remove", "core"],
        &["sync"],
        &["check"],
        &["check", "--recursive"],
        &["list"],
        &["info"],
        &["init", "--stacks=core,agents", "--force"],
        &["audit"],
    ] {
        let run = bin(&raw, args);
        let err = stderr(&run);
        assert_ne!(run.status.code(), Some(0), "{args:?}: {err}");
        assert!(err.contains("pkg-\\xFF"), "{args:?}: {err}");
        assert!(err.contains("not valid UTF-8"), "{args:?}: {err}");
        assert!(!stdout(&run).contains('\u{FFFD}'), "{args:?}");
        assert_eq!(fs::read(raw.join(".gitignore")).unwrap(), core, "{args:?}");
        assert_eq!(
            fs::read(lossy.join(".gitignore")).unwrap(),
            core,
            "{args:?}"
        );
    }
}

#[cfg(target_os = "linux")]
#[test]
fn a_directory_argument_that_is_not_utf8_is_refused() {
    use std::os::unix::ffi::OsStrExt;
    let root = tempfile::tempdir().unwrap();
    let lossy = root.path().join("pkg-\u{FFFD}");
    fs::create_dir_all(&lossy).unwrap();
    let init = bin(&lossy, &["init", "--stacks=core"]);
    assert_eq!(init.status.code(), Some(0), "{}", stderr(&init));
    let before = fs::read(lossy.join(".gitignore")).unwrap();
    let raw = std::ffi::OsStr::from_bytes(b"pkg-\xff");
    let raw_dir = root.path().join(raw);
    fs::create_dir_all(&raw_dir).unwrap();
    let flag = {
        let mut f = std::ffi::OsString::from("--dir=");
        f.push(raw);
        f
    };
    for args in [
        vec!["add".into(), "tituskirch-skills".into(), flag.clone()],
        vec![
            "add".into(),
            "tituskirch-skills".into(),
            "--dir".into(),
            raw.into(),
        ],
        vec!["sync".into(), raw.into()],
        vec!["check".into(), raw.into()],
        vec!["init".into(), "--stacks=core".into(), raw.into()],
        vec!["audit".into(), ".".into(), raw.into()],
    ] {
        let run: Output = Command::new(env!("CARGO_BIN_EXE_gitignore-sync"))
            .args(&args)
            .current_dir(root.path())
            .env("NO_COLOR", "1")
            .env("GITIGNORE_SYNC_NO_UPDATE_CHECK", "1")
            .output()
            .unwrap();
        let err = stderr(&run);
        assert_eq!(run.status.code(), Some(1), "{args:?}: {err}");
        assert!(
            err.contains("pkg-\\xFF is not valid UTF-8"),
            "{args:?}: {err}"
        );
        assert_eq!(
            fs::read(lossy.join(".gitignore")).unwrap(),
            before,
            "{args:?}"
        );
        assert!(!raw_dir.join(".gitignore").exists(), "{args:?}");
    }
}

#[cfg(target_os = "linux")]
#[test]
fn check_recursive_fails_on_a_managed_file_below_a_name_that_is_not_utf8() {
    let root = tempfile::tempdir().unwrap();
    let init = bin(root.path(), &["init", "--stacks=core"]);
    assert_eq!(init.status.code(), Some(0), "{}", stderr(&init));
    raw_and_lossy(root.path());
    let check = bin(root.path(), &["check", "--recursive"]);
    let err = stderr(&check);
    let out = format!("{}{err}", stdout(&check));
    assert_eq!(check.status.code(), Some(1), "{out}");
    assert!(
        err.contains("pkg-\\xFF/.gitignore is not valid UTF-8"),
        "{out}"
    );
    assert_eq!(
        out.matches("pkg-\u{FFFD}/.gitignore is in sync").count(),
        1,
        "{out}"
    );
    assert!(out.contains(".gitignore is in sync"), "{out}");
}

#[cfg(target_os = "linux")]
#[test]
fn an_unmanaged_name_that_is_not_utf8_leaves_check_recursive_alone() {
    use std::os::unix::ffi::OsStrExt;
    let root = tempfile::tempdir().unwrap();
    let init = bin(root.path(), &["init", "--stacks=core"]);
    assert_eq!(init.status.code(), Some(0), "{}", stderr(&init));
    let raw = root.path().join(std::ffi::OsStr::from_bytes(b"pkg-\xff"));
    fs::create_dir_all(&raw).unwrap();
    fs::write(raw.join(".gitignore"), "*.log\n").unwrap();
    let check = bin(root.path(), &["check", "--recursive"]);
    assert_eq!(check.status.code(), Some(0), "{}", stderr(&check));
}

#[cfg(target_os = "linux")]
#[test]
fn audit_recursive_leaves_out_a_name_that_is_not_utf8_and_says_so() {
    use std::os::unix::ffi::OsStrExt;
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join(".gitignore"), "*.tmp\n").unwrap();
    let raw = root.path().join(std::ffi::OsStr::from_bytes(b"pkg-\xff"));
    let lossy = root.path().join("pkg-\u{FFFD}");
    fs::create_dir_all(&raw).unwrap();
    fs::create_dir_all(&lossy).unwrap();
    fs::write(raw.join(".gitignore"), "raw-only\n").unwrap();
    fs::write(lossy.join(".gitignore"), "lossy-only\n").unwrap();
    let audit = bin(root.path(), &["audit", "--recursive", "--json"]);
    let err = stderr(&audit);
    assert_eq!(audit.status.code(), Some(0), "{err}");
    assert!(
        err.contains("pkg-\\xFF/.gitignore is not valid UTF-8"),
        "{err}"
    );
    let report: serde_json::Value = serde_json::from_slice(&audit.stdout).unwrap();
    let leftovers: Vec<&str> = report["leftovers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l["pattern"].as_str().unwrap())
        .collect();
    assert!(!leftovers.contains(&"raw-only"), "{leftovers:?}");
    assert_eq!(
        report["leftovers"]
            .as_array()
            .unwrap()
            .iter()
            .find(|l| l["pattern"] == "lossy-only")
            .map(|l| l["files"].as_array().unwrap().len()),
        Some(1),
        "{report}"
    );
    assert_eq!(report["files"].as_array().unwrap().len(), 2, "{report}");
}

/// `repo/link/..` names `repo` lexically, wherever `link` points.
#[cfg(target_os = "linux")]
#[test]
fn a_recursive_run_walks_the_root_it_resolved_not_the_link_s_parent() {
    use std::os::unix::ffi::OsStrExt;
    let top = tempfile::tempdir().unwrap();
    let repo = top.path().join("repo");
    let other = top.path().join("other");
    fs::create_dir_all(other.join("child")).unwrap();
    for dir in [&repo, &other] {
        fs::create_dir_all(dir).unwrap();
        let init = bin(dir, &["init", "--stacks=core"]);
        assert_eq!(init.status.code(), Some(0), "{}", stderr(&init));
    }
    std::os::unix::fs::symlink("../other/child", repo.join("link")).unwrap();
    let raw = repo.join(std::ffi::OsStr::from_bytes(b"pkg-\xff"));
    fs::create_dir_all(&raw).unwrap();
    fs::copy(repo.join(".gitignore"), raw.join(".gitignore")).unwrap();

    let check = bin(top.path(), &["check", "-r", "repo/link/.."]);
    let err = stderr(&check);
    assert_eq!(check.status.code(), Some(1), "{err}");
    assert!(
        err.contains("pkg-\\xFF/.gitignore is not valid UTF-8"),
        "{err}"
    );
    let audit = bin(top.path(), &["audit", "-r", "--json", "repo/link/.."]);
    let err = stderr(&audit);
    assert!(
        err.contains("pkg-\\xFF/.gitignore is not valid UTF-8"),
        "{err}"
    );
}

#[cfg(target_os = "linux")]
#[test]
fn a_gitignore_link_to_a_name_that_is_not_utf8_is_neither_created_nor_replaced() {
    use std::os::unix::ffi::OsStrExt;
    let top = tempfile::tempdir().unwrap();
    let repo = top.path().join("repo");
    fs::create_dir_all(&repo).unwrap();
    let raw = top.path().join(std::ffi::OsStr::from_bytes(b"pkg-\xff"));
    fs::create_dir_all(&raw).unwrap();
    let mut target = std::ffi::OsString::from("../");
    target.push(std::ffi::OsStr::from_bytes(b"pkg-\xff"));
    target.push("/target");
    std::os::unix::fs::symlink(&target, repo.join(".gitignore")).unwrap();

    let init = bin(&repo, &["init", "--stacks=core"]);
    let err = stderr(&init);
    assert_eq!(init.status.code(), Some(1), "{err}");
    assert!(err.contains("pkg-\\xFF/target is not valid UTF-8"), "{err}");
    assert!(!raw.join("target").exists());

    // Through a second link, onto a file that is there.
    std::os::unix::fs::symlink(&target, repo.join("hop")).unwrap();
    fs::remove_file(repo.join(".gitignore")).unwrap();
    std::os::unix::fs::symlink("hop", repo.join(".gitignore")).unwrap();
    let other = top.path().join("other");
    fs::create_dir_all(&other).unwrap();
    let init = bin(&other, &["init", "--stacks=core"]);
    assert_eq!(init.status.code(), Some(0), "{}", stderr(&init));
    fs::copy(other.join(".gitignore"), raw.join("target")).unwrap();
    let before = fs::read(raw.join("target")).unwrap();
    for args in [&["add", "tituskirch-skills"][..], &["sync"]] {
        let run = bin(&repo, args);
        let err = stderr(&run);
        assert_eq!(run.status.code(), Some(1), "{args:?}: {err}");
        assert!(
            err.contains("pkg-\\xFF/target is not valid UTF-8"),
            "{args:?}: {err}"
        );
        assert_eq!(fs::read(raw.join("target")).unwrap(), before, "{args:?}");
    }
}

#[cfg(target_os = "linux")]
#[test]
fn check_recursive_reports_every_file_past_one_that_does_not_parse() {
    let root = tempfile::tempdir().unwrap();
    raw_and_lossy(root.path());
    let valid = root.path().join("z-valid");
    fs::create_dir_all(&valid).unwrap();
    let init = bin(&valid, &["init", "--stacks=core"]);
    assert_eq!(init.status.code(), Some(0), "{}", stderr(&init));
    fs::write(
        root.path().join(".gitignore"),
        "# region gitignore-sync\n# stacks: core\n",
    )
    .unwrap();
    let check = bin(root.path(), &["check", "--recursive"]);
    let out = format!("{}{}", stdout(&check), stderr(&check));
    assert_eq!(check.status.code(), Some(1), "{out}");
    assert!(out.contains("unterminated"), "{out}");
    assert!(
        out.contains("pkg-\\xFF/.gitignore is not valid UTF-8"),
        "{out}"
    );
    assert!(out.contains("z-valid/.gitignore is in sync"), "{out}");
}

/// `.gitignore -> bridge/target`, `bridge -> pkg-\xff`: the hop the kernel
/// takes inside the link's own target is checked too.
#[cfg(target_os = "linux")]
#[test]
fn a_directory_link_inside_the_gitignore_link_s_target_is_refused() {
    use std::os::unix::ffi::OsStrExt;
    let top = tempfile::tempdir().unwrap();
    let repo = top.path().join("repo");
    fs::create_dir_all(&repo).unwrap();
    let raw = top.path().join(std::ffi::OsStr::from_bytes(b"pkg-\xff"));
    fs::create_dir_all(&raw).unwrap();
    std::os::unix::fs::symlink(&raw, repo.join("bridge")).unwrap();
    std::os::unix::fs::symlink("bridge/target", repo.join(".gitignore")).unwrap();

    let init = bin(&repo, &["init", "--stacks=core"]);
    let err = stderr(&init);
    assert_eq!(init.status.code(), Some(1), "{err}");
    assert!(err.contains("pkg-\\xFF/target is not valid UTF-8"), "{err}");
    assert!(!raw.join("target").exists());

    let other = top.path().join("other");
    fs::create_dir_all(&other).unwrap();
    let init = bin(&other, &["init", "--stacks=core"]);
    assert_eq!(init.status.code(), Some(0), "{}", stderr(&init));
    fs::copy(other.join(".gitignore"), raw.join("target")).unwrap();
    let before = fs::read(raw.join("target")).unwrap();
    for args in [&["check"][..], &["add", "node"], &["info", "--json"]] {
        let run = bin(&repo, args);
        let err = stderr(&run);
        assert_eq!(run.status.code(), Some(1), "{args:?}: {err}");
        assert!(
            err.contains("pkg-\\xFF/target is not valid UTF-8"),
            "{args:?}: {err}"
        );
        assert_eq!(fs::read(raw.join("target")).unwrap(), before, "{args:?}");
    }
}

/// Deeper than the canonical path can be spelled: a plain `.gitignore` is
/// read as before, a linked one is refused with a reason.
#[cfg(target_os = "linux")]
#[test]
fn a_canonical_path_too_long_to_form_refuses_only_a_linked_gitignore() {
    let top = tempfile::tempdir().unwrap();
    let mut deep = top.path().to_path_buf();
    while deep.as_os_str().len() < 4010 {
        let room = 4010 - deep.as_os_str().len() - 1;
        deep.push("d".repeat(room.clamp(1, 200)));
    }
    fs::create_dir_all(&deep).unwrap();
    let init = bin(&deep, &["init", "--stacks=core"]);
    assert_eq!(init.status.code(), Some(0), "{}", stderr(&init));
    let check = bin(&deep, &["check"]);
    assert_eq!(check.status.code(), Some(0), "{}", stderr(&check));

    // Relative to `deep`: the absolute name of the target is too long for
    // the test as well.
    let name = "t".repeat(120);
    let sh = |script: &str| {
        let out = Command::new("sh")
            .args(["-c", script, "sh", &name])
            .current_dir(&deep)
            .output()
            .unwrap();
        assert!(out.status.success(), "{}", stderr(&out));
        out.stdout
    };
    sh(r#"mv .gitignore "$1" && ln -s "$1" .gitignore"#);
    let before = sh(r#"cat "$1""#);
    for args in [&["check"][..], &["add", "node"]] {
        let run = bin(&deep, args);
        let err = stderr(&run);
        assert_eq!(run.status.code(), Some(1), "{args:?}: {err}");
        assert!(err.contains("cannot resolve the link"), "{args:?}: {err}");
        assert_eq!(sh(r#"cat "$1""#), before, "{args:?}");
    }
}

#[cfg(target_os = "linux")]
#[test]
fn info_refuses_a_dangling_link_to_a_name_that_is_not_utf8() {
    use std::os::unix::ffi::OsStrExt;
    let top = tempfile::tempdir().unwrap();
    let repo = top.path().join("repo");
    fs::create_dir_all(&repo).unwrap();
    let raw = top.path().join(std::ffi::OsStr::from_bytes(b"pkg-\xff"));
    fs::create_dir_all(&raw).unwrap();
    let mut target = std::ffi::OsString::from("../");
    target.push(std::ffi::OsStr::from_bytes(b"pkg-\xff"));
    target.push("/target");
    std::os::unix::fs::symlink(&target, repo.join(".gitignore")).unwrap();
    let info = bin(&repo, &["info", "--json"]);
    let err = stderr(&info);
    assert_eq!(info.status.code(), Some(1), "{err}");
    assert!(err.contains("pkg-\\xFF/target is not valid UTF-8"), "{err}");
}

/// `alias -> pkg-\xff`: every file found through the alias has a canonical
/// target with no spelling, whichever command finds it.
#[cfg(target_os = "linux")]
#[test]
fn a_file_found_through_an_alias_to_a_name_that_is_not_utf8_is_refused() {
    use std::os::unix::ffi::OsStrExt;
    let top = tempfile::tempdir().unwrap();
    let valid = top.path().join("valid");
    fs::create_dir_all(&valid).unwrap();
    let init = bin(&valid, &["init", "--stacks=core"]);
    assert_eq!(init.status.code(), Some(0), "{}", stderr(&init));
    let raw = top.path().join(std::ffi::OsStr::from_bytes(b"pkg-\xff"));
    fs::create_dir_all(&raw).unwrap();
    let mut text = fs::read_to_string(valid.join(".gitignore")).unwrap();
    text.push_str("raw-only\n");
    fs::write(raw.join(".gitignore"), &text).unwrap();
    std::os::unix::fs::symlink(&raw, top.path().join("alias")).unwrap();
    let refused = "pkg-\\xFF/.gitignore is not valid UTF-8";

    for args in [&["check", "alias"][..], &["check", "-r", "alias"]] {
        let run = bin(top.path(), args);
        let err = stderr(&run);
        assert_eq!(run.status.code(), Some(1), "{args:?}: {err}");
        assert!(err.contains(refused), "{args:?}: {err}");
        assert!(!stdout(&run).contains("in sync"), "{args:?}");
    }

    let audit = bin(top.path(), &["audit", "--json", "alias"]);
    let err = stderr(&audit);
    assert!(err.contains(refused), "{err}");
    assert!(!stdout(&audit).contains("raw-only"), "{}", stdout(&audit));

    let audit = bin(top.path(), &["audit", "-r", "--json", "valid", "alias"]);
    let err = stderr(&audit);
    assert_eq!(audit.status.code(), Some(0), "{err}");
    assert!(err.contains(refused), "{err}");
    let report: serde_json::Value = serde_json::from_slice(&audit.stdout).unwrap();
    assert_eq!(report["files"].as_array().unwrap().len(), 1, "{report}");
    assert!(!report.to_string().contains("raw-only"), "{report}");
}

/// A file found further down a raw name keeps its whole canonical path in
/// the refusal, every raw component escaped.
#[cfg(target_os = "linux")]
#[test]
fn a_nested_find_below_an_alias_is_refused_by_its_full_canonical_path() {
    use std::os::unix::ffi::OsStrExt;
    let top = tempfile::tempdir().unwrap();
    let valid = top.path().join("valid");
    fs::create_dir_all(&valid).unwrap();
    let init = bin(&valid, &["init", "--stacks=core"]);
    assert_eq!(init.status.code(), Some(0), "{}", stderr(&init));
    let raw = top.path().join(std::ffi::OsStr::from_bytes(b"pkg-\xff"));
    let child = raw.join(std::ffi::OsStr::from_bytes(b"child-\xfe"));
    fs::create_dir_all(&child).unwrap();
    fs::copy(valid.join(".gitignore"), child.join(".gitignore")).unwrap();
    std::os::unix::fs::symlink(&raw, top.path().join("alias")).unwrap();
    let refused = "pkg-\\xFF/child-\\xFE/.gitignore is not valid UTF-8";

    let check = bin(top.path(), &["check", "-r", "alias"]);
    let err = stderr(&check);
    assert_eq!(check.status.code(), Some(1), "{err}");
    assert!(err.contains(refused), "{err}");

    let audit = bin(top.path(), &["audit", "-r", "--json", "valid", "alias"]);
    let err = stderr(&audit);
    assert_eq!(audit.status.code(), Some(0), "{err}");
    assert!(err.contains(refused), "{err}");
}

/// A refused file is read only to see whether it is managed: what it
/// ignores never decides which directories below it a walk visits.
#[cfg(target_os = "linux")]
#[test]
fn a_refused_file_does_not_hide_a_managed_one_below_it() {
    use std::os::unix::ffi::OsStrExt;
    let top = tempfile::tempdir().unwrap();
    let valid = top.path().join("valid");
    fs::create_dir_all(&valid).unwrap();
    let init = bin(&valid, &["init", "--stacks=core"]);
    assert_eq!(init.status.code(), Some(0), "{}", stderr(&init));
    let raw = top.path().join(std::ffi::OsStr::from_bytes(b"pkg-\xff"));
    let team = raw.join("team");
    fs::create_dir_all(&team).unwrap();
    fs::write(raw.join(".gitignore"), "team/\n").unwrap();
    fs::copy(valid.join(".gitignore"), team.join(".gitignore")).unwrap();
    std::os::unix::fs::symlink(&raw, top.path().join("alias")).unwrap();
    let refused = "pkg-\\xFF/team/.gitignore is not valid UTF-8";

    for dir in ["alias", "."] {
        let check = bin(top.path(), &["check", "-r", dir]);
        let err = stderr(&check);
        assert_ne!(check.status.code(), Some(0), "{dir}: {err}");
        assert!(err.contains(refused), "{dir}: {err}");
    }
}

#[test]
fn names_a_hint_and_writes_it_only_when_it_is_asked_for() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("pubspec.yaml"), "name: app\n").unwrap();
    fs::write(dir.path().join("pom.xml"), "<project/>\n").unwrap();
    let init = bin(dir.path(), &["init", "--yes"]);
    assert_eq!(init.status.code(), Some(0), "{}", stderr(&init));
    assert!(
        stdout(&init).contains("Possible: dart"),
        "{}",
        stdout(&init)
    );
    let written = fs::read_to_string(dir.path().join(".gitignore")).unwrap();
    assert!(written.contains("# stacks: core, maven\n"), "{written}");

    let sync = bin(dir.path(), &["sync", "--detect"]);
    assert_eq!(sync.status.code(), Some(0), "{}", stderr(&sync));
    let text = stdout(&sync);
    assert!(text.contains("Possible: dart"), "{text}");
    assert!(text.contains("`gitignore-sync add dart`"), "{text}");
    let after = fs::read_to_string(dir.path().join(".gitignore")).unwrap();
    assert_eq!(after, written);
    let suggested = text.lines().find(|l| l.contains("Detection suggests"));
    assert!(!suggested.is_some_and(|l| l.contains("dart")), "{text}");

    // From elsewhere, the printed command names the repository it is about.
    let elsewhere = tempfile::tempdir().unwrap();
    let path = fs::canonicalize(dir.path()).unwrap();
    let sync = bin(
        elsewhere.path(),
        &["sync", "--detect", path.to_str().unwrap()],
    );
    let text = stdout(&sync);
    let command = text.split("gitignore-sync add dart --dir=").nth(1);
    assert!(
        command.is_some_and(|dir| dir.contains(path.to_str().unwrap())),
        "{text}"
    );

    let add = bin(dir.path(), &["add", "dart"]);
    assert_eq!(add.status.code(), Some(0), "{}", stderr(&add));
    let sync = bin(dir.path(), &["sync", "--detect"]);
    assert!(!stdout(&sync).contains("Possible"), "{}", stdout(&sync));
}

#[test]
fn legacy_reports_are_the_default_until_the_next_minor_release() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join(".gitignore"), "node_modules/\n").unwrap();
    for command in ["audit", "info"] {
        let old = bin(dir.path(), &[command, "--json"]);
        let legacy = bin(dir.path(), &["--output-schema=legacy", command, "--json"]);
        assert!(legacy.status.success(), "{}", stderr(&legacy));
        assert_eq!(old.stdout, legacy.stdout);
        let v1 = bin(
            dir.path(),
            &["--format=json", command, "--output-schema", "v1"],
        );
        assert!(v1.status.success(), "{}", stderr(&v1));
        let report: serde_json::Value = serde_json::from_slice(&v1.stdout).unwrap();
        assert_eq!(report["command"], command);
        assert_eq!(report["schemaVersion"], 1);
        assert_eq!(
            report["data"],
            serde_json::from_slice::<serde_json::Value>(&old.stdout).unwrap()
        );
    }
}

#[test]
fn machine_checks_are_read_only_and_distinguish_findings_from_errors() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(".gitignore");
    assert_eq!(bin(dir.path(), &["init", "--json"]).status.code(), Some(2));
    assert!(!path.exists());
    assert!(bin(dir.path(), &["init", "--stacks=core"]).status.success());
    let original = fs::read_to_string(&path).unwrap();
    for (text, state, code) in [
        (original.clone(), "clean", 0),
        (original.replace(".DS_Store\n", ""), "drift", 1),
        ("local.txt\n".into(), "unmanaged", 1),
    ] {
        fs::write(&path, &text).unwrap();
        let out = bin(dir.path(), &["check", "--json", "--no-input"]);
        assert_eq!(out.status.code(), Some(code), "{}", stderr(&out));
        let doc: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(doc["ok"], true);
        assert_eq!(doc["data"]["files"][0]["status"], state);
        assert_eq!(fs::read_to_string(&path).unwrap(), text);
    }
    fs::remove_file(&path).unwrap();
    fs::create_dir(&path).unwrap();
    let out = bin(dir.path(), &["check", "--json"]);
    assert_eq!(out.status.code(), Some(2));
    let err: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(err["ok"], false);
    assert!(err["error"]["code"].is_string());
}

#[test]
fn mcp_exposes_only_read_only_tools_and_runs_the_binary() {
    use serde_json::{Value, json};
    use std::io::{BufRead, BufReader, Write};
    use std::process::Stdio;
    let dir = tempfile::tempdir().unwrap();
    assert!(bin(dir.path(), &["init", "--stacks=core"]).status.success());
    let path = dir.path().join(".gitignore");
    let before = fs::read(&path).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_gitignore-sync"))
        .current_dir(dir.path())
        .arg("mcp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    let mut output = BufReader::new(child.stdout.take().unwrap());
    let mut request = |id: u8, method: &str, params: Value| {
        writeln!(
            input,
            "{}",
            json!({"jsonrpc":"2.0","id":id,"method":method,"params":params})
        )
        .unwrap();
        let mut line = String::new();
        output.read_line(&mut line).unwrap();
        let reply: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(reply["id"], id);
        reply["result"].clone()
    };
    request(1, "initialize", json!({"protocolVersion":"2025-11-25"}));
    let list = request(2, "tools/list", json!({}));
    let tools = list["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 2);
    for (id, name, key) in [
        (3, "check_gitignore", "inSync"),
        (4, "list_stacks", "available"),
    ] {
        assert!(
            tools
                .iter()
                .any(|t| t["name"] == name && t["annotations"]["readOnlyHint"] == true)
        );
        let reply = request(
            id,
            "tools/call",
            json!({"name":name,"arguments":{"dir":"."}}),
        );
        let doc = &reply["structuredContent"];
        assert_eq!(doc["ok"], true, "{reply:.300}");
        assert!(!doc["data"][key].is_null());
    }
    drop(input);
    assert!(child.wait().unwrap().success());
    assert_eq!(before, fs::read(&path).unwrap());
}

#[test]
fn recursive_json_checks_match_the_human_gate_and_skip_unmanaged_files() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    fs::write(path.join(".gitignore"), "mine\n").unwrap();
    for managed in [false, true] {
        if managed {
            fs::create_dir(path.join("nested")).unwrap();
            assert!(
                bin(path, &["init", "nested", "--stacks=core"])
                    .status
                    .success()
            );
        }
        let human = bin(path, &["check", "-r"]);
        let json = bin(path, &["check", "-r", "--json"]);
        assert_eq!(json.status.code(), human.status.code());
        let doc: serde_json::Value = serde_json::from_slice(&json.stdout).unwrap();
        assert_eq!(doc["data"]["inSync"], managed);
        assert_eq!(
            doc["data"]["files"].as_array().unwrap().len(),
            usize::from(managed)
        );
    }
    let unsupported = bin(path, &["check", "--json", "--output-schema=legacy"]);
    assert_eq!(unsupported.status.code(), Some(2));
    assert!(unsupported.stdout.is_empty());
}
