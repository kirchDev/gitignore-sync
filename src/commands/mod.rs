//! Thin commands over the pure core. Each returns the process exit code.

pub mod audit;
pub mod check;
pub mod edit;
pub mod info;
pub mod init;
pub mod list;
pub mod prompt;
pub mod report;
pub mod self_update;
pub mod stacks;
pub mod sync;

use std::fmt::Display;

/// What a command can fail with beyond its own reported exit code.
#[derive(Debug)]
pub struct Failure(pub String);

impl<E: Display> From<E> for Failure {
    fn from(e: E) -> Self {
        Self(e.to_string())
    }
}

pub type Outcome = Result<i32, Failure>;

/// A machine-readable report format: `--format json|yaml`, with `--json`
/// short for `--format json`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    V1(&'static str),
    Json,
    Yaml,
}

/// `value` as `format`, ending in one newline. Both come from the same serde
/// structure, so they carry the same keys in the same order; YAML quotes
/// every string another reader could take for something else (`yes`, `no`,
/// `on`, `~`, `123`, `: x`, `# x`, the empty string).
pub fn render<T: serde::Serialize>(value: &T, format: Format) -> Result<String, Failure> {
    let text = match format {
        Format::V1(name) => {
            return Ok(String::from_utf8(
                zunder::output::envelope(name, Ok(value)).map_err(|e| Failure(e.message))?,
            )?);
        }
        Format::Json => serde_json::to_string_pretty(value)?,
        Format::Yaml => serde_saphyr::to_string(value)?,
    };
    Ok(format!("{}\n", text.trim_end_matches('\n')))
}

pub fn emit<T: serde::Serialize>(value: &T, format: Format) -> Result<(), Failure> {
    crate::ui::print(&render(value, format)?);
    Ok(())
}

/// The message every command that needs a region gives when there is none.
pub(crate) fn no_region(file: &str) -> i32 {
    crate::ui::error(&format!(
        "{file} has no managed region — run {} first.",
        crate::ui::cyan("gitignore-sync init")
    ));
    1
}

/// Name each stack a declared stack's newer version handed a line to, where
/// the repository commits that stack's marker and the header does not
/// declare it. Advisory only: it writes nothing and fails nothing
/// (ADR-0016).
pub(crate) fn name_handed_over(dir: &str, doc: &crate::gitignore::Document) {
    let declared = crate::gitignore::read_stacks(doc);
    let mut named: Vec<&str> = Vec::new();
    let marked: Vec<(&str, u64)> = doc
        .sections
        .iter()
        .map(|s| (s.stack.as_str(), s.version))
        .collect();
    for handover in crate::templates::handovers(&declared, &marked) {
        if named.contains(&handover.to) {
            continue;
        }
        let Some(marker) = crate::detect::committed_marker(dir, handover.to) else {
            continue;
        };
        named.push(handover.to);
        crate::ui::warn(&format!(
            "{} no longer ignores {}; {} does, and this repo has {} but does not declare it.",
            crate::ui::cyan(handover.from),
            crate::ui::yellow(handover.line),
            crate::ui::cyan(handover.to),
            marker
        ));
        match add_command(dir, &[handover.to]) {
            Some(add) => crate::ui::detail(&format!("Add it: {}", crate::ui::cyan(&add))),
            None => crate::ui::detail(&format!(
                "Declare {} in that directory; its path is not valid UTF-8, so no command printed here could name it.",
                crate::ui::cyan(handover.to)
            )),
        }
    }
}

/// The command that declares `stacks` in `dir`, as it can be pasted. `None`
/// where no spelling of the directory would name it.
pub(crate) fn add_command(dir: &str, stacks: &[&str]) -> Option<String> {
    let add = format!("gitignore-sync add {}", stacks.join(" "));
    match target(dir) {
        Target::Here => Some(add),
        Target::There(path) => Some(format!("{add} --dir={}", crate::install::sh_quote(&path))),
        Target::Unprintable => None,
    }
}

/// `Add with …` for a line that names `stacks`; empty where no command can.
pub(crate) fn add_with(dir: &str, stacks: &[String]) -> String {
    let stacks: Vec<&str> = stacks.iter().map(String::as_str).collect();
    add_command(dir, &stacks).map_or_else(String::new, |add| format!("Add with `{add}`."))
}

/// Where a command given `dir` acts, as a printed command must name it.
enum Target {
    /// The working directory: no `--dir` needed.
    Here,
    /// Elsewhere, absolute.
    There(String),
    /// Elsewhere, but not valid UTF-8: any spelling of it would name
    /// another path.
    Unprintable,
}

/// `..` first resolved lexically, as the command's reads and writes do, then
/// symlinks, so a printed `--dir` lands where the command acted.
fn target(dir: &str) -> Target {
    let cwd = std::env::current_dir().unwrap_or_default();
    let mut lexical = std::path::PathBuf::new();
    for part in cwd.join(dir).components() {
        match part {
            std::path::Component::ParentDir => {
                lexical.pop();
            }
            std::path::Component::CurDir => {}
            part => lexical.push(part),
        }
    }
    let target = std::fs::canonicalize(&lexical).unwrap_or(lexical);
    if std::fs::canonicalize(&cwd).is_ok_and(|here| here == target) {
        return Target::Here;
    }
    target
        .into_os_string()
        .into_string()
        .map_or(Target::Unprintable, Target::There)
}

/// The command that updates this binary, for messages that ask for it.
pub const UPDATE_COMMAND: &str = "gitignore-sync self-update";

/// Refuse to rewrite a file a newer binary rendered: re-rendering it would
/// quietly downgrade its blocks. Returns the exit code when it refused.
pub(crate) fn refuse_newer(file: &str, text: &str) -> Option<i32> {
    let newer = crate::gitignore::newer_markers(text);
    if newer.is_empty() {
        return None;
    }
    for n in &newer {
        crate::ui::error(&format!(
            "{file} names {}, but this gitignore-sync ({}) only knows {} up to v{}.",
            crate::ui::cyan(&n.marker),
            crate::VERSION,
            n.stack,
            n.known
        ));
    }
    crate::ui::detail("It was written by a newer version. Nothing was written.");
    crate::ui::detail(&format!(
        "Update first: {}",
        crate::ui::cyan(UPDATE_COMMAND)
    ));
    Some(1)
}

/// `check`'s side of [`refuse_newer`]: the gate fails rather than report a
/// drift that is really this binary being too old.
pub(crate) fn newer_than_binary(file: &str, text: &str) -> bool {
    let newer = crate::gitignore::newer_markers(text);
    if newer.is_empty() {
        return false;
    }
    for n in &newer {
        crate::ui::error(&format!(
            "{file} names {}, newer than this gitignore-sync ({}) knows.",
            crate::ui::cyan(&n.marker),
            crate::VERSION
        ));
    }
    crate::ui::detail(&format!(
        "Update gitignore-sync before checking: {}",
        crate::ui::cyan(UPDATE_COMMAND)
    ));
    true
}

/// Write `output` over the `.gitignore` that read as `before` — unless the
/// file changed in between. A prompt can stay open for minutes, and whatever
/// landed meanwhile (a newer version's blocks, a teammate's pull) would
/// otherwise be overwritten from the stale read, and so would a second
/// gitignore-sync run that wrote in between.
pub fn write_checked(dir: &str, file: &str, before: &str, output: &str) -> Outcome {
    // Held from the last read to the rename, then released on return.
    let _lock = crate::io::lock_dir(dir)?;
    let now = crate::io::read_gitignore(dir)?;
    if let Some(code) = refuse_newer(file, &now) {
        return Ok(code);
    }
    if now != before {
        crate::ui::error(&format!(
            "{file} changed while this command ran. Nothing was written — run it again."
        ));
        return Ok(1);
    }
    crate::io::write_gitignore(dir, output)?;
    crate::ui::success(&format!("Wrote {file}"));
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Strings a YAML reader would take for a boolean, a null, a number, a
    /// date, a comment, a mapping, an anchor or a block, if left bare.
    const TRICKY: &[&str] = &[
        "yes",
        "no",
        "on",
        "off",
        "y",
        "n",
        "Y",
        "N",
        "true",
        "False",
        "~",
        "null",
        "NULL",
        "",
        " ",
        "123",
        "-1",
        "1.0",
        "1e3",
        "0x1F",
        "0o7",
        ".inf",
        "-.inf",
        ".nan",
        "2026-12-04",
        "12:30",
        ": x",
        "a: b",
        "a:b",
        "# c",
        "a #b",
        "- x",
        "-",
        "? x",
        "*a",
        "&a",
        "!t",
        "%p",
        "@at",
        "`bt",
        "|",
        ">",
        "> f",
        "{a}",
        "[a]",
        "'q'",
        "\"d\"",
        "<<",
        "=",
        " lead",
        "trail ",
        "line\nbreak",
        "tab\there",
        "ü ✓ 日本 🦀",
        "\u{feff}bom",
        "\\back",
    ];

    #[derive(serde::Serialize)]
    #[serde(rename_all = "camelCase")]
    struct Sample<'a> {
        strings: &'a [&'a str],
        keyed: std::collections::BTreeMap<&'a str, &'a str>,
        none: Option<&'a str>,
        number: u64,
        fraction: f64,
        flag: bool,
        empty: Vec<String>,
        nested: Nested,
    }

    #[derive(serde::Serialize)]
    struct Nested {
        path: &'static str,
    }

    /// YAML read back is exactly what JSON says, key order included.
    #[test]
    fn yaml_reads_back_as_the_json_says() {
        let sample = Sample {
            strings: TRICKY,
            keyed: TRICKY.iter().map(|s| (*s, *s)).collect(),
            none: None,
            number: 18_446_744_073_709_551_615,
            fraction: 12.5,
            flag: true,
            empty: Vec::new(),
            nested: Nested {
                path: "/home/o'neil/my bin",
            },
        };
        let json: serde_json::Value =
            serde_json::from_str(&render(&sample, Format::Json).unwrap()).unwrap();
        let yaml = render(&sample, Format::Yaml).unwrap();
        let back: serde_json::Value = serde_saphyr::from_str(&yaml).unwrap();
        assert_eq!(back, json, "{yaml}");
        // serde_json's map sorts keys, so the order is read off the text:
        // the top level, as each format writes it.
        let json_text = render(&sample, Format::Json).unwrap();
        let json_keys: Vec<&str> = json_text
            .lines()
            .filter_map(|l| l.strip_prefix("  \"")?.split_once("\":").map(|(k, _)| k))
            .collect();
        let yaml_keys: Vec<&str> = yaml
            .lines()
            .filter(|l| !l.starts_with([' ', '-']))
            .filter_map(|l| l.split_once(':').map(|(k, _)| k.trim_matches('"')))
            .collect();
        assert_eq!(yaml_keys, json_keys);
        assert_eq!(
            json_keys,
            [
                "strings", "keyed", "none", "number", "fraction", "flag", "empty", "nested"
            ]
        );
        assert!(yaml.ends_with('\n') && !yaml.ends_with("\n\n"));
    }
}
