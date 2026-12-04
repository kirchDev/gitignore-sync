//! Describe the installation, not the file.

use std::path::{Path, PathBuf};

use serde::Serialize;

use super::Outcome;
use crate::gitignore::{newer_markers, parse, read_stacks, reconcile, render};
use crate::io::{gitignore_path, read_gitignore};
use crate::templates::{current_template, stack_order};
use crate::ui::{self, bold, cyan, dim, green, yellow};

/// The crate name a work tree's `Cargo.toml` carries.
const CRATE_NAME: &str = "gitignore-sync";
const BIN_NAME: &str = "gitignore-sync";

/// `linked` = built from a git work tree of this crate; `release` = a binary
/// with no such work tree around it.
#[derive(Serialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum BuildKind {
    Linked,
    Release,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Build {
    kind: BuildKind,
    package_root: Option<String>,
    reason: String,
}

#[derive(Serialize)]
struct Binary {
    invoked: Option<String>,
    resolved: Option<String>,
}

#[derive(Serialize)]
struct Templates {
    stacks: usize,
    patterns: usize,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Repository {
    file: String,
    exists: bool,
    has_region: bool,
    stacks: Vec<String>,
    /// `in sync`, `drifted`, `newer version`, `no region`, `no file`, or the
    /// parse error.
    status: String,
}

#[derive(Serialize)]
struct Info {
    version: &'static str,
    build: Build,
    binary: Binary,
    runtime: String,
    templates: Templates,
    repository: Repository,
}

fn resolve_binary() -> Binary {
    let invoked = std::env::args_os()
        .next()
        .map(|a| a.to_string_lossy().into_owned());
    let resolved = std::env::current_exe()
        .and_then(|p| p.canonicalize())
        .ok()
        .map(|p| p.to_string_lossy().into_owned());
    Binary { invoked, resolved }
}

/// The nearest directory above the binary whose `Cargo.toml` names this crate.
fn find_crate_root(start: &Path) -> Option<PathBuf> {
    start.ancestors().find_map(|dir| {
        let manifest = std::fs::read_to_string(dir.join("Cargo.toml")).ok()?;
        manifest
            .lines()
            .any(|l| l.replace(' ', "") == format!("name=\"{CRATE_NAME}\""))
            .then(|| dir.to_path_buf())
    })
}

fn detect_build(resolved: Option<&str>) -> Build {
    let crate_root = resolved.and_then(|r| find_crate_root(Path::new(r).parent()?));
    let Some(root) = crate_root else {
        return Build {
            kind: BuildKind::Release,
            package_root: None,
            reason: "standalone binary, no work tree of this crate above it".into(),
        };
    };
    let in_git_tree = root.ancestors().any(|d| d.join(".git").exists());
    Build {
        kind: if in_git_tree {
            BuildKind::Linked
        } else {
            BuildKind::Release
        },
        package_root: Some(root.to_string_lossy().into_owned()),
        reason: if in_git_tree {
            format!("built from a git work tree of {CRATE_NAME}")
        } else {
            format!("built from a {CRATE_NAME} crate with no git work tree")
        },
    }
}

/// A file that cannot be read fails the command, as it did in TypeScript; a
/// file that reads but does not parse is still worth describing.
fn inspect_repository(dir: &str) -> std::io::Result<Repository> {
    let file = gitignore_path(dir);
    let exists = Path::new(&file).exists();
    let mut repo = Repository {
        file,
        exists,
        has_region: false,
        stacks: Vec::new(),
        status: String::new(),
    };
    if !exists {
        repo.status = "no file".into();
        return Ok(repo);
    }
    let text = read_gitignore(dir)?;
    match parse(&text) {
        Err(e) => repo.status = e.to_string(),
        Ok(doc) if !doc.has_region => repo.status = "no region".into(),
        Ok(doc) => {
            let result = reconcile(&doc);
            repo.has_region = true;
            repo.stacks = read_stacks(&doc);
            // What `check` fails on, `info` must not call in sync.
            repo.status = if !newer_markers(&text).is_empty() {
                "newer version"
            } else if render(&result.document) == text {
                "in sync"
            } else {
                "drifted"
            }
            .into();
        }
    }
    Ok(repo)
}

fn row(label: &str, value: &str) -> String {
    format!("  {} {value}\n", dim(&format!("{label:<9}")))
}

fn render_pretty(info: &Info) -> String {
    let label = match info.build.kind {
        BuildKind::Linked => "linked / dev build",
        BuildKind::Release => "installed release",
    };
    let mut out = format!(
        "{} {} {}\n",
        bold(BIN_NAME),
        cyan(&format!("v{}", info.version)),
        dim(&format!("({label})"))
    );
    out += &row("build", &dim(&info.build.reason));
    if let Some(root) = &info.build.package_root {
        out += &row("crate", root);
    }
    out += &row(
        "binary",
        info.binary
            .resolved
            .as_deref()
            .map_or_else(|| dim("unknown"), str::to_owned)
            .as_str(),
    );
    if let Some(invoked) = &info.binary.invoked
        && Some(invoked) != info.binary.resolved.as_ref()
    {
        out += &row("", &dim(&format!("via {invoked}")));
    }
    out += &row("runtime", &info.runtime);

    out += &format!("\n{}\n", bold("templates"));
    out += &row(
        "ships",
        &format!(
            "{} stacks, {} patterns",
            info.templates.stacks, info.templates.patterns
        ),
    );

    out += &format!("\n{}\n", bold("repository"));
    out += &row("file", &info.repository.file);
    let status = &info.repository.status;
    let status = match status.as_str() {
        "in sync" => green(status),
        "drifted" | "newer version" => yellow(status),
        _ => dim(status),
    };
    out += &row("status", &status);
    if !info.repository.stacks.is_empty() {
        out += &row(
            "stacks",
            &ui::join_with(&info.repository.stacks, cyan, ", "),
        );
    }
    out
}

/// Describe this installation: version, how it was built, and the repo it sees.
pub fn run(dir: &str, json: bool) -> Outcome {
    let binary = resolve_binary();
    let order = stack_order();
    let info = Info {
        version: crate::VERSION,
        build: detect_build(binary.resolved.as_deref()),
        binary,
        runtime: format!(
            "native ({}-{})",
            std::env::consts::ARCH,
            std::env::consts::OS
        ),
        templates: Templates {
            stacks: order.len(),
            patterns: order
                .iter()
                .filter_map(|s| current_template(s))
                .map(|t| t.lines.len())
                .sum(),
        },
        repository: inspect_repository(dir)?,
    };
    if json {
        ui::print(&(serde_json::to_string_pretty(&info)? + "\n"));
    } else {
        ui::print(&render_pretty(&info));
    }
    Ok(0)
}
