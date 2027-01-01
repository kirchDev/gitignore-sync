use super::report::report;
use super::{Outcome, name_handed_over, newer_than_binary, no_region};
use crate::discover::{FoundKind, Options, find_gitignores};
use crate::gitignore::{parse, reconcile, render};
use crate::io::{gitignore_path, not_utf8, read_gitignore, read_text};
use crate::ui::{self, cyan};

fn managed_files(dir: &str) -> Vec<crate::discover::Found> {
    find_gitignores(
        dir,
        &Options {
            recursive: true,
            read_unspellable: true,
            ..Options::default()
        },
    )
    .into_iter()
    .filter(|f| f.kind == FoundKind::Managed)
    .collect()
}

/// Dry run for CI: report drift and duplicates, exit non-zero on deviation.
pub fn run(dir: &str, recursive: bool) -> Outcome {
    // Recursive checks only what is already managed. A file without a region
    // is not drift — a gate that failed on every unmanaged sub-directory
    // would be unusable.
    if recursive {
        let managed = managed_files(dir);
        if managed.is_empty() {
            ui::error(&format!(
                "No managed region under {dir} — run {} first.",
                cyan("gitignore-sync init")
            ));
            return Ok(1);
        }
        let mut drifted = 0;
        for found in &managed {
            if found.unspellable {
                ui::error(&not_utf8(&found.file));
                drifted += 1;
                continue;
            }
            // One file that cannot be read or parsed fails the check, and
            // every other file is still checked.
            let text = match read_text(&found.file) {
                Ok(text) => text,
                Err(e) => {
                    ui::error(&e.to_string());
                    drifted += 1;
                    continue;
                }
            };
            if newer_than_binary(&found.relative, &text) {
                drifted += 1;
                continue;
            }
            let doc = match parse(&text) {
                Ok(doc) => doc,
                Err(e) => {
                    ui::error(&format!("{}: {e}", found.relative));
                    drifted += 1;
                    continue;
                }
            };
            let result = reconcile(&doc);
            report(&result);
            let child = found.file.strip_suffix("/.gitignore").unwrap_or(dir);
            name_handed_over(child, &doc);
            if render(&result.document) == text {
                ui::success(&format!("{} is in sync.", found.relative));
            } else {
                let target = found.file.strip_suffix("/.gitignore").unwrap_or("");
                ui::error(&format!(
                    "{} is out of sync — run {}.",
                    found.relative,
                    cyan(&format!("gitignore-sync sync {target}"))
                ));
                drifted += 1;
            }
        }
        return Ok(i32::from(drifted > 0));
    }

    let file = gitignore_path(dir)?;
    let text = read_gitignore(dir)?;
    let doc = parse(&text)?;
    if !doc.has_region {
        return Ok(no_region(&file));
    }

    if newer_than_binary(&file, &text) {
        return Ok(1);
    }
    let result = reconcile(&doc);
    report(&result);
    name_handed_over(dir, &doc);

    if render(&result.document) != text {
        ui::error(&format!(
            "{file} is out of sync — run {}.",
            cyan("gitignore-sync sync")
        ));
        return Ok(1);
    }
    ui::success(&format!("{file} is in sync."));
    Ok(0)
}

fn status(text: &str) -> Result<&'static str, super::Failure> {
    let doc = parse(text)?;
    Ok(if !doc.has_region {
        "unmanaged"
    } else if !crate::gitignore::newer_markers(text).is_empty() {
        "newer"
    } else if render(&reconcile(&doc).document) != text {
        "drift"
    } else {
        "clean"
    })
}

pub fn machine(dir: &str, recursive: bool) -> Outcome {
    let mut files = Vec::new();
    if recursive {
        for found in managed_files(dir) {
            if found.unspellable {
                return Err(not_utf8(&found.file).into());
            }
            files.push((found.relative, status(&read_text(&found.file)?)?));
        }
    } else {
        files.push((gitignore_path(dir)?, status(&read_gitignore(dir)?)?));
    }
    let clean = !files.is_empty() && files.iter().all(|(_, state)| *state == "clean");
    let files: Vec<_> = files
        .into_iter()
        .map(|(path, status)| serde_json::json!({"path":path,"status":status}))
        .collect();
    super::emit(
        &serde_json::json!({"inSync":clean,"files":files}),
        super::Format::V1("check"),
    )?;
    Ok(i32::from(!clean))
}
