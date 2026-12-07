//! Describe the installation, not the file.

use std::path::{Path, PathBuf};

use serde::Serialize;

use super::Outcome;
use crate::gitignore::{newer_markers, parse, read_stacks, reconcile, render};
use crate::install::{Install, InstallKind, Probe};
use crate::io::{gitignore_path, read_gitignore, spelled_target};
use crate::templates::{current_template, stack_order};
use crate::ui::{self, bold, cyan, dim, green, yellow};

/// The crate name a work tree's `Cargo.toml` carries.
const CRATE_NAME: &str = "gitignore-sync";
const BIN_NAME: &str = "gitignore-sync";

/// `linked` = built inside a git work tree of this crate; `release` = built
/// from this crate's sources without one; `standalone` = a single executable
/// with no sources of this crate around it.
#[derive(Serialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum BuildKind {
    Linked,
    Release,
    Standalone,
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

/// What the last lookup found, read from the cache only: `info` never goes
/// online.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Update {
    latest: String,
    outdated: bool,
    checked_at: u64,
    /// What to run, when outdated and there is something to run.
    command: Option<String>,
}

#[derive(Serialize)]
struct InstallInfo {
    kind: InstallKind,
    path: Option<String>,
}

#[derive(Serialize)]
struct Info {
    version: &'static str,
    build: Build,
    install: InstallInfo,
    binary: Binary,
    runtime: String,
    templates: Templates,
    /// `null` until a lookup has been cached.
    update: Option<Update>,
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

/// `package.name` of a Cargo.toml, read by a TOML parser: any valid
/// spelling counts (`'single'` quotes, an inline table, a dotted key), and a
/// `name` under `[[bin]]` or another table is not the package's.
fn package_name(manifest: &str) -> Option<String> {
    #[derive(serde::Deserialize)]
    struct Manifest {
        package: Option<Package>,
    }
    #[derive(serde::Deserialize)]
    struct Package {
        name: Option<String>,
    }
    toml::from_str::<Manifest>(manifest).ok()?.package?.name
}

/// The most a Cargo.toml read outside the repository may weigh.
const MANIFEST_LIMIT: u64 = 1024 * 1024;

/// Ancestors of the binary are anyone's: what is read there must be a small
/// plain file, read without waiting ([`crate::io::read_plain`]).
fn read_small(path: &Path, limit: u64) -> Option<String> {
    String::from_utf8(crate::io::read_plain(path, limit)?).ok()
}

/// The nearest directory above the binary whose `Cargo.toml` is this crate.
fn find_crate_root(start: &Path) -> Option<PathBuf> {
    start.ancestors().find_map(|dir| {
        let manifest = read_small(&dir.join("Cargo.toml"), MANIFEST_LIMIT)?;
        (package_name(&manifest).as_deref() == Some(CRATE_NAME)).then(|| dir.to_path_buf())
    })
}

/// The cargo target directory `binary` was built into, if any: an ancestor
/// carrying cargo's `CACHEDIR.TAG`. `cargo install` copies its binary out of
/// one, so an installed binary never sits in one.
fn cargo_target_dir(binary: &Path) -> Option<&Path> {
    binary.ancestors().skip(1).find(|dir| {
        read_small(&dir.join("CACHEDIR.TAG"), 4096)
            .is_some_and(|tag| tag.starts_with("Signature: 8a477f597d28d172789f06886806bc55"))
    })
}

fn detect_build(resolved: Option<&str>) -> Build {
    let crate_root = resolved.and_then(|r| find_crate_root(Path::new(r).parent()?));
    // A target directory outside the sources (CARGO_TARGET_DIR) has no crate
    // above it; the sources it was built from are where cargo said.
    let crate_root = crate_root.or_else(|| {
        let target = cargo_target_dir(Path::new(resolved?))?;
        let sources = Path::new(env!("CARGO_MANIFEST_DIR"));
        let manifest = read_small(&sources.join("Cargo.toml"), MANIFEST_LIMIT);
        let root = manifest
            .and_then(|m| (package_name(&m).as_deref() == Some(CRATE_NAME)).then_some(sources))
            // The sources are gone: still a build, never an install to
            // replace from a release.
            .unwrap_or(target);
        Some(root.to_path_buf())
    });
    let Some(root) = crate_root else {
        return Build {
            kind: BuildKind::Standalone,
            package_root: None,
            reason: "single executable, no sources of this crate around it".into(),
        };
    };
    // The crate's own work tree, not some repository that happens to contain
    // a copy of it (a vendored install under a consumer's checkout).
    let own_git = root.join(".git").exists();
    Build {
        kind: if own_git {
            BuildKind::Linked
        } else {
            BuildKind::Release
        },
        package_root: Some(root.to_string_lossy().into_owned()),
        reason: if own_git {
            format!("built from a git work tree of {CRATE_NAME}")
        } else {
            format!("built from a {CRATE_NAME} crate with no git work tree")
        },
    }
}

/// `(linked, built from sources without git)` for this process, which
/// install detection needs to tell a dev build from an installed one.
pub fn build_flags() -> (bool, bool) {
    let build = detect_build(resolve_binary().resolved.as_deref());
    (
        build.kind == BuildKind::Linked,
        build.kind == BuildKind::Release,
    )
}

fn inspect_repository(dir: &str) -> std::io::Result<Repository> {
    let file = gitignore_path(dir)?;
    // Before "no file": a dangling link may name a path nothing may create.
    spelled_target(&file)
        .map_err(|e| std::io::Error::new(e.kind(), format!("could not read {file}: {e}")))?;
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
    format!("  {} {value}\n", dim(&format!("{label:<10}")))
}

fn render_pretty(info: &Info) -> String {
    let label = match info.build.kind {
        BuildKind::Linked => "linked / dev build",
        BuildKind::Release => "installed release",
        BuildKind::Standalone => "single executable",
    };
    let mut out = format!(
        "{} {} {}\n",
        bold(BIN_NAME),
        cyan(&format!("v{}", info.version)),
        dim(&format!("({label})"))
    );
    out += &row("installed", info.install.kind.label());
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
    out += &row(
        "update",
        &match &info.update {
            None => dim("not checked yet"),
            Some(u) if u.outdated => match &u.command {
                Some(command) => format!("{} available, {}", yellow(&u.latest), cyan(command)),
                None => format!("{} available", yellow(&u.latest)),
            },
            Some(u) => dim(&format!("none, {} is the latest known", u.latest)),
        },
    );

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
pub fn run(dir: &str, format: Option<super::Format>) -> Outcome {
    let binary = resolve_binary();
    let order = stack_order();
    let build = detect_build(binary.resolved.as_deref());
    let install = Install::detect(&Probe::current(
        build.kind == BuildKind::Linked,
        build.kind == BuildKind::Release,
    ));
    let update = crate::update_check::read().map(|cache| {
        let outdated = crate::version::is_outdated(crate::VERSION, &cache.latest);
        Update {
            command: outdated
                .then(|| install.update_hint(&cache.latest))
                .flatten(),
            latest: cache.latest,
            outdated,
            checked_at: cache.checked_at,
        }
    });
    let info = Info {
        version: crate::VERSION,
        build,
        install: InstallInfo {
            kind: install.kind,
            path: install.path.clone(),
        },
        binary,
        update,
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
    if let Some(format) = format {
        super::emit(&info, format)?;
    } else {
        ui::print(&render_pretty(&info));
    }
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::package_name;

    #[test]
    fn reads_the_package_name_from_the_package_table_only() {
        assert_eq!(
            package_name("[package]\nname = \"gitignore-sync\" # x\n").as_deref(),
            Some("gitignore-sync")
        );
        assert_eq!(
            package_name("[package]\nname = \"other\"\n[[bin]]\nname = \"gitignore-sync\"\n"),
            Some("other".into())
        );
        assert_eq!(
            package_name("[[bin]]\nname = \"gitignore-sync\"\n[package]\nversion = \"1\"\n"),
            None
        );
        for valid in [
            "[package]\nname = 'gitignore-sync'\n",
            "package = { name = \"gitignore-sync\" }\n",
            "package.name = \"gitignore-sync\"\n",
            "[package]\n  name   =   \"\"\"gitignore-sync\"\"\"\n",
        ] {
            assert_eq!(
                package_name(valid).as_deref(),
                Some("gitignore-sync"),
                "{valid}"
            );
        }
        assert_eq!(package_name("not = [toml"), None);
    }
}
