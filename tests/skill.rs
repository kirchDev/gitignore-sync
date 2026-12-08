//! The agent skill people install from this repository tells an agent which
//! commands to run and which words to react to. Both must exist in the binary.

use std::path::Path;
use std::process::Command;

fn read(rel: &str) -> String {
    std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(rel)).expect(rel)
}

fn help(command: &str) -> Option<String> {
    let out = Command::new(env!("CARGO_BIN_EXE_gitignore-sync"))
        .args([command, "--help"])
        .output()
        .expect("runs the binary");
    out.status
        .success()
        .then(|| String::from_utf8(out.stdout).expect("help is UTF-8"))
}

/// The skills CLI installs a skill under its `name`, and the specification
/// wants that to be the folder's name.
#[test]
fn the_skill_is_named_like_its_folder() {
    assert!(read("skills/gitignore-sync/SKILL.md").starts_with("---\nname: gitignore-sync\n"));
}

#[test]
fn every_command_the_skill_names_exists_with_its_options() {
    let skill = read("skills/gitignore-sync/SKILL.md");
    let body = skill.splitn(3, "---\n").nth(2).expect("has frontmatter");
    let mut seen = 0;
    for line in body.lines() {
        for rest in line.split("gitignore-sync ").skip(1) {
            // Inside a code span the command ends at the backtick; in a code
            // block it ends at the comment or the line.
            let call = rest.split(['`', '#']).next().unwrap();
            let mut words = call.split_whitespace();
            let Some(command) = words.next() else {
                continue;
            };
            if !command.chars().all(|c| c.is_ascii_lowercase() || c == '-') {
                continue;
            }
            let is_call = line.starts_with("gitignore-sync ")
                || line.contains(&format!("`gitignore-sync {command}"));
            if !is_call {
                continue;
            }
            let help = help(command).unwrap_or_else(|| panic!("no such command: {line}"));
            for option in words.filter(|word| word.starts_with("--")) {
                let name = option.split('=').next().unwrap();
                assert!(help.contains(name), "`{command}` has no {name}: {line}");
            }
            seen += 1;
        }
    }
    assert!(seen >= 10, "found only {seen} commands in the skill");
}

/// The statuses and warnings the skill reacts to, as the sources spell them.
#[test]
fn the_skill_quotes_what_the_tool_says() {
    let skill = read("skills/gitignore-sync/SKILL.md");
    let info = read("src/commands/info.rs");
    for status in [
        "no file",
        "no region",
        "in sync",
        "drifted",
        "newer version",
    ] {
        assert!(skill.contains(&format!("| `{status}`")), "{status}");
        assert!(info.contains(&format!("\"{status}\"")), "{status}");
    }
    let report = read("src/commands/report.rs");
    for warning in [
        "ignores the whole directory, which disables",
        "mean different things to git",
    ] {
        assert!(skill.contains(warning), "{warning}");
        assert!(report.contains(warning), "{warning}");
    }
}
