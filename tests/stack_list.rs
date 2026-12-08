//! The stack list in the docs and the numbers in the README and on the website,
//! written from the registry and the fingerprints. `pnpm docs:stacks` writes them; without it
//! these tests fail once they no longer match what the binary does.

use std::path::{Path, PathBuf};

use gitignore_sync::detect::{Source, source_of};
use gitignore_sync::fingerprints::{Sign, imported};
use gitignore_sync::templates::{FAMILIES, curated_stacks, current_template, family, known_stacks};

const PAGE: &str = "docs/4.reference/3.stacks.md";

fn path(rel: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(rel)
}

fn read(rel: &str) -> String {
    std::fs::read_to_string(path(rel)).unwrap_or_default()
}

/// Compares, or writes when `pnpm docs:stacks` asks for it.
fn settle(rel: &str, expected: &str) {
    if std::env::var_os("UPDATE_STACK_LIST").is_some() {
        std::fs::write(path(rel), expected).unwrap();
    }
    assert!(
        read(rel) == expected,
        "{rel} is out of date: run `pnpm docs:stacks`"
    );
}

/// A Markdown table padded the way oxfmt leaves it.
fn table(head: &[&str], rows: &[Vec<String>]) -> String {
    let width = |column: usize| {
        rows.iter()
            .map(|row| row[column].chars().count())
            .chain([head[column].chars().count(), 4])
            .max()
            .unwrap()
    };
    let widths: Vec<usize> = (0..head.len()).map(width).collect();
    // A column of numbers is aligned to the right.
    let number: Vec<bool> = (0..head.len())
        .map(|c| {
            rows.iter()
                .all(|r| r[c].trim_matches('*').parse::<u32>().is_ok())
        })
        .collect();
    let line = |cells: Vec<String>| {
        let cells: Vec<String> = cells
            .iter()
            .enumerate()
            .map(|(c, cell)| {
                let pad = " ".repeat(widths[c] - cell.chars().count());
                if number[c] {
                    format!("{pad}{cell}")
                } else {
                    format!("{cell}{pad}")
                }
            })
            .collect();
        format!("| {} |\n", cells.join(" | "))
    };
    let rule = |c: usize| {
        let dashes = "-".repeat(widths[c] - 1);
        if number[c] {
            format!("{dashes}:")
        } else {
            format!(":{dashes}")
        }
    };
    let mut out = line(head.iter().map(|h| (*h).to_owned()).collect());
    out += &line((0..head.len()).map(rule).collect());
    for row in rows {
        out += &line(row.clone());
    }
    out
}

/// One sign, as a reader would look for it.
fn sign(sign: &Sign) -> String {
    match *sign {
        Sign::Root(name) | Sign::Name(name) => format!("`{name}`"),
        Sign::RootDir(name) | Sign::Dir(name) => format!("`{name}/`"),
        Sign::Ext(ext) | Sign::RootExt(ext) | Sign::ExactExt(ext) => format!("`*{ext}`"),
        Sign::Bundle(ext) | Sign::RootBundle(ext) => format!("`*{ext}/`"),
        Sign::Config(base) => format!("`{base}*`"),
        Sign::Depends(file, text)
        | Sign::NearDepends(file, text)
        | Sign::Line(file, text)
        | Sign::NearLine(file, text)
        | Sign::Text(file, text)
        | Sign::NearText(file, text) => format!("`{}` in `{file}`", text.trim()),
        Sign::Lacks(file, text) => format!("no `{}` in `{file}`", text.trim()),
        Sign::Editor(name) => format!("`$EDITOR` is `{name}`"),
        Sign::All(signs) => signs
            .iter()
            .map(self::sign)
            .collect::<Vec<_>>()
            .join(" with "),
    }
}

/// What `init` looks for. The curated stacks' wording is the README's.
fn evidence(stack: &str, readme: &str) -> String {
    const SHOWN: usize = 3;
    if curated_stacks().contains(&stack) {
        let row = readme
            .lines()
            .find(|l| l.starts_with(&format!("| `{stack}`")))
            .unwrap_or_else(|| panic!("the README's table of curated stacks lacks {stack}"));
        return row
            .split('|')
            .nth(3)
            .expect("a third column")
            .trim()
            .to_owned();
    }
    let Some((_, signs)) = imported(stack) else {
        return "—".into();
    };
    let mut all: Vec<String> = Vec::new();
    for text in signs.iter().map(sign) {
        if !all.contains(&text) {
            all.push(text);
        }
    }
    let more = if all.len() > SHOWN { ", …" } else { "" };
    all.truncate(SHOWN);
    format!("{}{more}", all.join(", ")).replace('|', "\\|")
}

fn in_family(name: &str) -> Vec<&'static str> {
    let mut stacks: Vec<&str> = known_stacks()
        .into_iter()
        .filter(|s| family(s) == Some(name))
        .collect();
    stacks.sort_unstable();
    stacks
}

fn recognised(stacks: &[&str]) -> usize {
    stacks.iter().filter(|s| source_of(s).is_some()).count()
}

fn title(family: &str) -> String {
    match family {
        "general" => "General".into(),
        "editor and IDE" => "Editors and IDEs".into(),
        _ => format!("{}{}s", family[..1].to_uppercase(), &family[1..]),
    }
}

fn numbers() -> String {
    let mut rows: Vec<Vec<String>> = FAMILIES
        .iter()
        .map(|name| {
            let stacks = in_family(name);
            vec![
                title(name),
                stacks.len().to_string(),
                recognised(&stacks).to_string(),
            ]
        })
        .collect();
    let all = known_stacks();
    rows.push(vec![
        "**Total**".into(),
        format!("**{}**", all.len()),
        format!("**{}**", recognised(&all)),
    ]);
    table(&["Family", "Stacks", "Recognised"], &rows)
}

#[test]
fn the_docs_list_every_stack() {
    let readme = read("README.md");
    let all = known_stacks();
    let count = |source| all.iter().filter(|s| source_of(s) == Some(source)).count();
    let mut page = format!(
        "---
title: Stacks
description: Every stack gitignore-sync ships, by family, with the files it is recognised by and what init does with a match.
icon: lucide:list-checks
---

gitignore-sync ships {} stacks and recognises {} of them by the files in a
repository or by the machine it runs on. {} are curated here, the others come from
[github/gitignore](https://github.com/github/gitignore).

{}
The last column of the tables below says what `init` does when it finds the sign:

",
        all.len(),
        recognised(&all),
        curated_stacks().len(),
        numbers()
    );
    page += &table(
        &["Match", "Stacks", "In a terminal", "With `--yes` or in CI"],
        &[
            ("written", count(Source::Repo), "proposed", "written"),
            (
                "proposed",
                count(Source::Machine),
                "proposed",
                "named, not written",
            ),
            (
                "named",
                count(Source::Hint),
                "named, yours to pick",
                "named, not written",
            ),
            (
                "—",
                all.len() - recognised(&all),
                "declared by hand",
                "declared by hand",
            ),
        ]
        .map(|(a, n, b, c)| vec![a.into(), n.to_string(), b.into(), c.into()]),
    );
    page += "
Why a match is not always written is explained in [Detection](/concepts/detection).
Any stack can be declared with `gitignore-sync add <name>`. The list is generated
from the code, so it describes the version it was published with;
`gitignore-sync list` prints what your copy ships.
";
    for name in FAMILIES {
        let rows: Vec<Vec<String>> = in_family(name)
            .into_iter()
            .map(|stack| {
                let curated = current_template(stack).is_some_and(|t| t.source.is_none());
                vec![
                    format!("`{stack}`"),
                    if curated {
                        "curated"
                    } else {
                        "github/gitignore"
                    }
                    .into(),
                    evidence(stack, &readme),
                    match source_of(stack) {
                        Some(Source::Repo) => "written",
                        Some(Source::Machine) => "proposed",
                        Some(Source::Hint) => "named",
                        None => "—",
                    }
                    .into(),
                ]
            })
            .collect();
        page += &format!(
            "\n## {}\n\n{}",
            title(name),
            table(&["Stack", "From", "Recognised by", "Match"], &rows)
        );
    }
    settle(PAGE, &page);
}

/// `text` with the block between the `name` markers replaced.
fn with_block(text: &str, name: &str, block: &str) -> String {
    let start = format!("<!-- {name}:start (pnpm docs:stacks) -->\n");
    let end = format!("<!-- {name}:end -->\n");
    let (before, rest) = text.split_once(&start).expect("the start marker");
    let (_, after) = rest.split_once(&end).expect("the end marker");
    format!("{before}{start}\n{block}\n{end}{after}")
}

#[test]
fn the_readme_states_the_current_numbers() {
    let all = known_stacks();
    let curated = curated_stacks().len();
    let headline = format!(
        "**{} stacks on board, {} of them recognised by `init`** — from Node, Rust and Laravel to Unity, OpenTofu and TeX. [See them all](docs/4.reference/3.stacks.md).\n",
        all.len(),
        recognised(&all),
    );
    let table = format!(
        "{curated} stacks are curated here, {} come from github/gitignore. The [stack list](docs/4.reference/3.stacks.md) names each one and what it is recognised by.\n\n{}",
        all.len() - curated,
        numbers()
    );
    let readme = with_block(&read("README.md"), "stack-headline", &headline);
    settle("README.md", &with_block(&readme, "stack-numbers", &table));
}

#[test]
fn the_website_states_the_current_numbers() {
    let all = known_stacks();
    // What `init` still offers in the session the landing page plays, where
    // these five were found.
    let found = ["core", "git", "node", "nuxt", "linux"];
    let menu: Vec<String> = FAMILIES
        .iter()
        .map(|name| {
            let left = in_family(name)
                .iter()
                .filter(|s| !found.contains(s))
                .count();
            format!("    \"{name} ({left})\"")
        })
        .collect();
    settle(
        "apps/www/app/stack-numbers.json",
        &format!(
            "{{\n  \"stacks\": {},\n  \"recognised\": {},\n  \"menu\": [\n{}\n  ]\n}}\n",
            all.len(),
            recognised(&all),
            menu.join(",\n")
        ),
    );
}
