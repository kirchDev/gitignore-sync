//! Measure one or more repos against every stack curated in this binary —
//! the imported ones would cover what a new curated stack is measured for.
//!
//! The point is not to rewrite anything — it is to answer "what would still
//! be left over if this repo declared everything?", because that remainder
//! decides whether a stack is missing or the lines are genuine project rules.

use std::collections::HashMap;
use std::path::Path;

use serde::Serialize;

use super::Outcome;
use crate::discover::{Found, FoundKind, Options, find_gitignores};
use crate::gitignore::markers::{DIVIDER, dedup, stacks_line};
use crate::gitignore::{Document, parse, reconcile};
use crate::io::{not_utf8, read_text};
use crate::js::{basename, dirname, locale_compare, normalize, trim};
use crate::templates::{curated_stacks, current_template};
use crate::ui::{self, bold, dim};

#[derive(Serialize)]
struct Row {
    name: String,
    kind: FoundKind,
    file: String,
    /// Patterns in the file before reconciling: no blanks, no comments.
    before: usize,
    /// Patterns still in the free zone after every stack was applied.
    after: usize,
    leftovers: Vec<String>,
}

#[derive(Serialize)]
struct Totals {
    before: usize,
    after: usize,
    covered: usize,
    /// A JSON number shaped like JavaScript's: `100`, not `100.0`.
    percent: serde_json::Number,
}

#[derive(Serialize)]
struct Leftover {
    pattern: String,
    files: Vec<String>,
}

#[derive(Serialize)]
struct Skipped {
    label: String,
    kind: FoundKind,
}

#[derive(Serialize)]
struct Report {
    files: Vec<Row>,
    totals: Totals,
    /// Every leftover pattern with the files that carry it, most common first.
    leftovers: Vec<Leftover>,
    /// Stubs left unmeasured, and why.
    skipped: Vec<Skipped>,
}

fn is_pattern(line: &str) -> bool {
    let t = trim(line);
    !t.is_empty() && !t.starts_with('#')
}

fn audit_file(found: &Found, label: String) -> Result<Row, super::Failure> {
    let text = read_text(&found.file)?;
    let before = text.split('\n').filter(|l| is_pattern(l)).count();
    let mut doc = parse(&text)?;
    // A measurement, never written: a newer binary's block is read as this
    // binary's current version, so a line its template does not ship counts
    // as left over instead of as covered.
    for section in &mut doc.sections {
        if let Some(current) = current_template(&section.stack)
            && section.version > current.version
        {
            section.version = current.version;
        }
    }
    // The header is swapped for the curated stacks, which would drop an
    // imported block unread: its lines are input like hand-written ones.
    let curated = curated_stacks();
    let (kept, imported): (Vec<_>, Vec<_>) = std::mem::take(&mut doc.sections)
        .into_iter()
        .partition(|s| curated.contains(&s.stack.as_str()) || current_template(&s.stack).is_none());
    doc.sections = kept;
    doc.free_zone
        .extend(imported.into_iter().flat_map(|s| s.lines));
    let result = reconcile(&Document {
        header: vec![stacks_line(&curated), DIVIDER.to_owned()],
        has_region: true,
        ..doc
    });
    let leftovers: Vec<String> = result
        .document
        .free_zone
        .iter()
        .filter(|l| is_pattern(l))
        .map(|l| trim(l).to_owned())
        .collect();
    Ok(Row {
        name: label,
        kind: found.kind,
        file: found.file.clone(),
        before,
        after: leftovers.len(),
        leftovers,
    })
}

/// `Math.round(x * 1000) / 10`, printed the way `JSON.stringify` prints it.
fn percent(before: usize, after: usize) -> serde_json::Number {
    if before == 0 {
        return 100.into();
    }
    let value = (((before - after) as f64 / before as f64) * 1000.0).round() / 10.0;
    if value.fract() == 0.0 {
        (value as i64).into()
    } else {
        serde_json::Number::from_f64(value).unwrap_or_else(|| 0.into())
    }
}

pub struct Args<'a> {
    pub dirs: &'a [String],
    pub min_files: &'a str,
    pub recursive: bool,
    pub include_stubs: bool,
    /// A machine-readable report instead of the table.
    pub format: Option<super::Format>,
}

pub fn run(args: Args<'_>) -> Outcome {
    let dirs: Vec<String> = dedup(args.dirs)
        .into_iter()
        .filter(|d| !d.is_empty())
        .filter(|d| {
            // The directory discovery walks: `link/..` resolved lexically.
            let ok = Path::new(&normalize(d)).is_dir();
            if !ok {
                ui::warn(&format!("Not a directory, skipped: {d}"));
            }
            ok
        })
        .collect();
    if dirs.is_empty() {
        if matches!(args.format, Some(super::Format::V1(_))) {
            return Err("Nothing to audit.".into());
        }
        ui::error("Nothing to audit.");
        return Ok(1);
    }

    let mut targets: Vec<(Found, String)> = Vec::new();
    let mut skipped: Vec<Skipped> = Vec::new();
    for dir in &dirs {
        let hits = find_gitignores(
            dir,
            &Options {
                recursive: args.recursive,
                ..Options::default()
            },
        );
        if hits.is_empty() {
            ui::warn(&format!("No .gitignore, skipped: {dir}"));
            continue;
        }
        for found in hits {
            if found.unspellable {
                ui::warn(&format!("{} Left out.", not_utf8(&found.file)));
                continue;
            }
            // One directory reads as its own name; a recursive sweep needs
            // the path, or two `apps/*/.gitignore` rows are indistinguishable.
            let label = if found.relative == ".gitignore" {
                basename(dir).to_owned()
            } else {
                format!("{}/{}", basename(dir), dirname(&found.relative))
            };
            // A stub exists to hold an empty directory or is generated by a
            // framework; measuring it would suggest changing a file nobody owns.
            if !args.include_stubs && matches!(found.kind, FoundKind::Keeper | FoundKind::Framework)
            {
                skipped.push(Skipped {
                    label,
                    kind: found.kind,
                });
                continue;
            }
            targets.push((found, label));
        }
    }
    if targets.is_empty() {
        if matches!(args.format, Some(super::Format::V1(_))) {
            return Err("Nothing to audit.".into());
        }
        ui::error("Nothing to audit.");
        return Ok(1);
    }

    let mut files = targets
        .into_iter()
        .map(|(found, label)| audit_file(&found, label))
        .collect::<Result<Vec<_>, _>>()?;
    files.sort_by_key(|f| std::cmp::Reverse(f.before));
    let before: usize = files.iter().map(|f| f.before).sum();
    let after: usize = files.iter().map(|f| f.after).sum();

    let mut carriers: Vec<(String, Vec<String>)> = Vec::new();
    let mut index: HashMap<String, usize> = HashMap::new();
    for row in &files {
        for line in &row.leftovers {
            match index.get(line) {
                Some(&i) => carriers[i].1.push(row.name.clone()),
                None => {
                    index.insert(line.clone(), carriers.len());
                    carriers.push((line.clone(), vec![row.name.clone()]));
                }
            }
        }
    }
    // `Number(x) || 1`, then at least 1.
    let min_files = args
        .min_files
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|n| *n != 0.0 && !n.is_nan())
        .unwrap_or(1.0)
        .max(1.0);
    let mut leftovers: Vec<Leftover> = carriers
        .into_iter()
        .map(|(pattern, files)| Leftover { pattern, files })
        .filter(|l| l.files.len() as f64 >= min_files)
        .collect();
    leftovers.sort_by(|a, b| {
        b.files
            .len()
            .cmp(&a.files.len())
            .then_with(|| locale_compare(&a.pattern, &b.pattern))
    });

    let report = Report {
        totals: Totals {
            before,
            after,
            covered: before - after,
            percent: percent(before, after),
        },
        files,
        leftovers,
        skipped,
    };

    if let Some(format) = args.format {
        super::emit(&report, format)?;
        return Ok(0);
    }

    let width = report
        .files
        .iter()
        .map(|f| f.name.chars().count())
        .max()
        .unwrap_or(0)
        .max(4);
    ui::log(&format!(
        "  {} {}  {}",
        dim(&format!("{:<width$}", "repo")),
        dim("before"),
        dim("left")
    ));
    for row in &report.files {
        ui::log(&format!(
            "  {:<width$} {:>6}  {:>4}",
            row.name, row.before, row.after
        ));
    }
    let t = &report.totals;
    ui::log(&format!(
        "\n  {} {}",
        bold(&format!("{} patterns → {} left", t.before, t.after)),
        dim(&format!("({}% covered by the curated stacks)", t.percent))
    ));

    if !report.skipped.is_empty() {
        let keepers = report
            .skipped
            .iter()
            .filter(|s| s.kind == FoundKind::Keeper)
            .count();
        let framework = report.skipped.len() - keepers;
        let mut parts = Vec::new();
        if keepers > 0 {
            parts.push(format!("{keepers} directory keeper(s)"));
        }
        if framework > 0 {
            parts.push(format!("{framework} framework stub(s)"));
        }
        ui::log(&format!(
            "\n  {}",
            dim(&format!(
                "skipped {} — generated, and owned by the framework. --include-stubs measures them anyway.",
                parts.join(" and ")
            ))
        ));
    }

    if !report.leftovers.is_empty() {
        ui::log(&format!(
            "\n  {}",
            dim(&format!(
                "leftovers carried by {min_files}+ file(s), most common first"
            ))
        ));
        for l in &report.leftovers {
            let mut names = l
                .files
                .iter()
                .take(4)
                .cloned()
                .collect::<Vec<_>>()
                .join(", ");
            if l.files.len() > 4 {
                names.push_str(", …");
            }
            ui::log(&format!(
                "  {:>3}x  {}  {}",
                l.files.len(),
                l.pattern,
                dim(&names)
            ));
        }
    }
    Ok(0)
}
