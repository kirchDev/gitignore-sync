//! `self-update`: find out how this copy was installed and update it the same
//! way — never with sudo, never to an older version without `--force`.
//!
//! A release binary replaces itself: the archive for this platform is
//! downloaded, checked against SHA256SUMS and the release key built into this
//! binary, made to run once, and only then renamed over the old file. cargo
//! and the npm-family managers run their own command; under npm, pnpm, yarn
//! or bun the user is first offered the standalone binary instead.

use std::path::{Path, PathBuf};
use std::process::Command;

use serde::Serialize;

use super::{Outcome, UPDATE_COMMAND, prompt};
use crate::install::{FORMULA, Install, InstallKind, NPM_PACKAGE, Probe, on_path, tilde, writable};
use crate::release::{self, Failure as ReleaseFailure};
use crate::ui::{self, cyan, dim, green};
use crate::version::{Version, is_outdated};

pub struct Options {
    pub check: bool,
    pub print: bool,
    /// A machine-readable report (implies `check`).
    pub format: Option<super::Format>,
    pub yes: bool,
    pub force: bool,
}

const SECURITY: &str = "https://github.com/kirchDev/gitignore-sync/security";

/// A labelled line under the summary: `installed via`, `update with`, `run`.
fn row(label: &str, value: &str) {
    ui::log(&format!("  {}  {value}", dim(&format!("{label:<13}"))));
}

/// A step of the download: `download`, `verify`, `install`, `remove`.
fn step(label: &str, value: &str) {
    ui::log(&format!("  {}  {value}", dim(&format!("{label:<8}"))));
}

/// How `installed via` names an install.
fn installed_via(install: &Install) -> String {
    let path = install.path.as_deref().map(|p| match install.kind {
        InstallKind::DevDependency => relative(p),
        _ => tilde(p),
    });
    match (install.kind, path) {
        (InstallKind::Curl | InstallKind::Cargo | InstallKind::DevDependency, Some(p)) => {
            format!("{} {}", install.kind.label(), dim(&format!("({p})")))
        }
        (kind, _) => kind.label().to_owned(),
    }
}

/// `./node_modules` for a path below the working directory.
fn relative(path: &str) -> String {
    let Ok(cwd) = std::env::current_dir() else {
        return path.to_owned();
    };
    match Path::new(path).strip_prefix(&cwd) {
        Ok(rest) if rest.as_os_str().is_empty() => ".".into(),
        Ok(rest) => format!("./{}", rest.to_string_lossy()),
        Err(_) => tilde(path),
    }
}

#[derive(Serialize)]
struct InstallJson<'a> {
    kind: InstallKind,
    path: Option<&'a str>,
}

#[derive(Serialize)]
struct Report<'a> {
    current: &'static str,
    latest: Option<&'a str>,
    outdated: bool,
    install: InstallJson<'a>,
    command: Option<String>,
    blocker: Option<String>,
    error: Option<String>,
}

/// The report `--json` / `--format` prints.
fn print_json(
    install: &Install,
    latest: Option<&str>,
    error: Option<String>,
    format: super::Format,
) -> Outcome {
    let outdated = latest.is_some_and(|l| is_outdated(crate::VERSION, l));
    let report = Report {
        current: crate::VERSION,
        latest,
        outdated,
        install: InstallJson {
            kind: install.kind,
            path: install.path.as_deref(),
        },
        command: install.command(latest),
        blocker: install.blocker(),
        error,
    };
    super::emit(&report, format)?;
    Ok(i32::from(outdated || report.error.is_some()))
}

pub fn run(options: &Options) -> Outcome {
    let (linked, source_build) = super::info::build_flags();
    let install = Install::detect(&Probe::current(linked, source_build));
    run_for(&install, options)
}

fn run_for(install: &Install, options: &Options) -> Outcome {
    // Offline on purpose: what updates this install is not the release's to
    // say, and `$(gitignore-sync self-update --print)` must not hang.
    if options.print {
        // A build without the release key cannot check what it would print:
        // the command would name a key that is no key.
        if install.kind == InstallKind::Curl && release::release_key().is_err() {
            ui::error(&format!(
                "This build carries no release key, so it has no checked install command to print. Until a signed native release is out, install through npm: {}",
                cyan(&format!("npm i -g {NPM_PACKAGE}"))
            ));
            return Ok(1);
        }
        return Ok(match install.command(None) {
            Some(command) => {
                ui::log(&command);
                0
            }
            None => {
                ui::error(&format!(
                    "There is no update command for this install: {}.",
                    install.blocker().unwrap_or_default()
                ));
                1
            }
        });
    }
    if install.kind == InstallKind::Linked && !options.check && options.format.is_none() {
        ui::warn("This is a dev build linked from a git work tree. Update it with git pull.");
        return Ok(1);
    }

    let latest = match release::latest_version() {
        Ok(latest) => {
            crate::update_check::write(&latest);
            latest
        }
        Err(e) => {
            if let Some(format) = options.format {
                if matches!(format, super::Format::V1(_)) {
                    return Err(e.to_string().into());
                }
                return print_json(install, None, Some(e.to_string()), format);
            }
            ui::error(&format!("Could not look up the latest version: {e}."));
            if let Some(command) = install.command(None) {
                ui::detail("Update it yourself:");
                for line in command.lines() {
                    ui::detail(&cyan(line));
                }
            }
            return Ok(1);
        }
    };
    if let Some(format) = options.format {
        return print_json(install, Some(&latest), None, format);
    }
    let current = crate::VERSION;
    let outdated = is_outdated(current, &latest);

    if install.kind == InstallKind::Npx && !options.check {
        ui::info("npx runs whichever version you ask for. Nothing to update.");
        ui::log(&format!(
            "  Pin one with: {}",
            cyan(&format!("npx {NPM_PACKAGE}@{latest}"))
        ));
        return Ok(0);
    }

    if !outdated && !(options.force && !options.check) {
        let newer = matches!(
            (Version::parse(current), Version::parse(&latest)),
            (Some(a), Some(b)) if a > b
        );
        if newer {
            ui::success(&format!(
                "gitignore-sync {current} is newer than the latest release ({latest}). Nothing to update."
            ));
        } else {
            ui::success(&format!("gitignore-sync {latest} is the latest version."));
        }
        return Ok(0);
    }

    if outdated {
        ui::info(&format!(
            "gitignore-sync {} is available (you have {current})",
            green(&latest)
        ));
    } else {
        ui::info(&format!(
            "Reinstalling gitignore-sync {latest} over {current}, as --force asks"
        ));
    }
    row("installed via", &installed_via(install));

    if options.check {
        if let Some(hint) = install.update_hint(&latest) {
            row("update with", &cyan(&hint));
        }
        return Ok(1);
    }

    if let Some(code) = blocked(install, &latest) {
        return Ok(code);
    }
    match install.kind {
        InstallKind::Curl => replace_in_place(install, &latest, options.yes, options.force),
        InstallKind::Cargo => run_manager(install, &latest, options.yes),
        InstallKind::Homebrew => run_homebrew(install, &latest, options.yes, outdated),
        _ => choose_npm_path(install, &latest, options.yes),
    }
}

/// Report why nothing runs, and what the user can run instead. Never sudo.
fn blocked(install: &Install, latest: &str) -> Option<i32> {
    install.blocker()?;
    let command = install.command(Some(latest));
    match install.kind {
        InstallKind::DevDependency => {
            ui::warn("This copy is pinned by package.json. Bump it there:");
            if let Some(command) = command {
                ui::detail(&cyan(&command));
            }
        }
        InstallKind::Unknown => {
            ui::warn(
                "This install's layout was not recognised, so gitignore-sync does not know what would update it.",
            );
            ui::detail("Reinstall the standalone binary, checked before it runs:");
            for line in
                crate::install::verified_install(latest, Some(latest), crate::install::OWN_DIR)
                    .lines()
            {
                ui::detail(&cyan(line));
            }
        }
        InstallKind::Curl if release::target().is_none() => {
            ui::warn(&format!(
                "There is no release binary for {}-{}.",
                std::env::consts::ARCH,
                std::env::consts::OS
            ));
            ui::detail(&format!(
                "Build it instead: {}",
                cyan("cargo install --locked gitignore-sync")
            ));
        }
        InstallKind::Curl if install.dir.as_deref().is_some_and(crate::install::shared) => {
            ui::warn(&format!(
                "{}.",
                capitalized(&install.blocker().unwrap_or_default())
            ));
            ui::detail("Install into a directory only you can write to, checked before it runs:");
            for line in
                crate::install::verified_install(latest, Some(latest), crate::install::OWN_DIR)
                    .lines()
            {
                ui::detail(&cyan(line));
            }
        }
        _ => {
            let dir = install.dir.as_deref().map_or_else(
                || "The install directory".into(),
                |d| d.to_string_lossy().into_owned(),
            );
            ui::warn(&format!(
                "{dir} is not writable for you, and gitignore-sync never runs sudo."
            ));
            if let Some(command) = command {
                if install.kind == InstallKind::Curl {
                    ui::detail("Install into a directory you own instead, checked before it runs:");
                } else {
                    ui::detail("Update it yourself:");
                }
                for line in command.lines() {
                    ui::detail(&cyan(line));
                }
                if install.kind == InstallKind::Curl {
                    ui::detail(&format!(
                        "Or run the last line with --dir {} and the rights that directory needs.",
                        crate::install::sh_quote(&dir)
                    ));
                }
            }
        }
    }
    Some(1)
}

fn capitalized(sentence: &str) -> String {
    let mut chars = sentence.chars();
    chars
        .next()
        .map(|c| c.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

/// Ask before acting, unless `--yes`. `None` means go ahead; `Some(code)`
/// means stop with it.
fn confirmed(question: &str, yes: bool) -> Result<Option<i32>, super::Failure> {
    if yes {
        return Ok(None);
    }
    if !prompt::can_prompt() {
        ui::error("Nobody is there to confirm the update. Run it with --yes.");
        return Ok(Some(1));
    }
    match prompt::confirm(question)? {
        Some(true) => Ok(None),
        _ => {
            ui::info("Nothing was changed.");
            Ok(Some(0))
        }
    }
}

/// Download, verify and unpack `latest`, reporting each step. `None` after
/// a failure has been reported.
fn download_verified(latest: &str) -> Option<Vec<u8>> {
    let target = release::target()?;
    let fail = |e: &ReleaseFailure| {
        ui::error(&format!(
            "Could not update to {latest}: {e}. Nothing was replaced."
        ));
    };
    let key = match release::release_key() {
        Ok(key) => key,
        Err(e) => {
            fail(&e);
            return None;
        }
    };
    let fetched = match release::fetch(latest, target) {
        Ok(fetched) => fetched,
        Err(e) => {
            fail(&e);
            return None;
        }
    };
    step(
        "download",
        &format!(
            "{}  {}",
            fetched.name,
            dim(&release::megabytes(fetched.archive.len()))
        ),
    );
    match release::verify(
        &fetched.archive,
        &fetched.name,
        &format!("v{latest}"),
        &fetched.sums,
        &fetched.signature,
        &key,
    ) {
        Ok(()) => step(
            "verify",
            &format!(
                "sha256 {}, signature {} {}",
                green("ok"),
                green("ok"),
                dim("(minisign, key built in)")
            ),
        ),
        Err(e) => {
            let what = match e {
                ReleaseFailure::Checksum => format!("sha256 {}", ui::red("MISMATCH")),
                ReleaseFailure::OtherRelease(_) => format!(
                    "sha256 {}, signature {}, release {}",
                    green("ok"),
                    green("ok"),
                    ui::red("MISMATCH")
                ),
                _ => format!("sha256 {}, signature {}", green("ok"), ui::red("MISMATCH")),
            };
            step("verify", &what);
            ui::error(&format!(
                "{}. Nothing was replaced.",
                capitalized(&e.to_string())
            ));
            ui::detail(&format!(
                "If this keeps happening, please report it: {SECURITY}"
            ));
            return None;
        }
    }
    match release::unpack(&fetched.archive) {
        Ok(binary) => Some(binary),
        Err(e) => {
            fail(&e);
            None
        }
    }
}

/// How [`install_binary`] ended.
enum Installed {
    Replaced,
    /// Another run put the very release this one verified there meanwhile:
    /// nothing was replaced.
    Meanwhile,
    /// Reported; nothing was replaced.
    Failed,
}

/// What sits at an install target, told apart without running it.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Found {
    Nothing,
    /// A plain file — not a link — by its SHA-256.
    File([u8; 32]),
    /// Anything else: a link, a directory, a FIFO, a file too large or
    /// unreadable. Never run, never replaced.
    Other,
}

impl Found {
    fn bytes(bytes: &[u8]) -> Self {
        use sha2::Digest;
        Found::File(sha2::Sha256::digest(bytes).into())
    }
}

/// The most a file at an install target may weigh to be told apart: far
/// above any release, room for a debug build.
const FOUND_LIMIT: u64 = 1024 * 1024 * 1024;

/// Look at `path` without running it, following no link and waiting on
/// nothing ([`crate::io::open_plain`]); its bytes are hashed as they are
/// read.
fn found_at(path: &Path) -> Found {
    use sha2::Digest;
    if let Err(e) = std::fs::symlink_metadata(path) {
        return if e.kind() == std::io::ErrorKind::NotFound {
            Found::Nothing
        } else {
            Found::Other
        };
    }
    let Some(file) = crate::io::open_plain(path, false) else {
        return Found::Other;
    };
    if file.metadata().map_or(true, |m| m.len() > FOUND_LIMIT) {
        return Found::Other;
    }
    let mut hasher = sha2::Sha256::new();
    let mut reader = std::io::Read::take(file, FOUND_LIMIT);
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        match std::io::Read::read(&mut reader, &mut buf) {
            Ok(0) => return Found::File(hasher.finalize().into()),
            Ok(n) => hasher.update(&buf[..n]),
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => return Found::Other,
        }
    }
}

/// What the binary at `path` reports as its version, if it runs.
fn version_at(path: &Path) -> Option<String> {
    let output = Command::new(path)
        .arg("--version")
        .env("GITIGNORE_SYNC_NO_UPDATE_CHECK", "1")
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

/// Updates of one install take turns: an advisory lock on its directory,
/// held from the last look at the target to the rename. A file system
/// without locks fails here: two unlocked updates could roll each other
/// back.
fn lock_target(path: &Path) -> std::io::Result<std::fs::File> {
    let dir = path.parent().unwrap_or(Path::new("."));
    let handle = std::fs::File::open(dir)?;
    handle.lock()?;
    Ok(handle)
}

/// Put a verified binary at `path`: staged privately beside it
/// ([`release::stage`]), run once, then renamed over it — under
/// [`lock_target`], and only if `path` still holds what the decision to
/// update was made on (`before`). What is there is told by its bytes, never
/// by running it: the release just verified means another run got there
/// first, and anything else means it changed meanwhile, so nothing is
/// replaced. `force` replaces even the release itself.
fn install_binary(
    path: &Path,
    binary: &[u8],
    latest: &str,
    before: &Found,
    force: bool,
) -> Installed {
    // From here on the checked path, never links in the one given.
    let path = match crate::install::private_dir(path.parent().unwrap_or(Path::new("."))) {
        Ok(dir) => dir.join(path.file_name().unwrap_or_default()),
        Err(open) => {
            ui::error(&format!(
                "{} can be written by other users. Nothing was replaced.",
                open.display()
            ));
            return Installed::Failed;
        }
    };
    let path = path.as_path();
    let _lock = match lock_target(path) {
        Ok(lock) => lock,
        Err(e) => {
            ui::error(&format!(
                "Could not lock {}: {e}. Nothing was replaced.",
                path.parent().unwrap_or(path).display()
            ));
            return Installed::Failed;
        }
    };
    let release = Found::bytes(binary);
    let now = found_at(path);
    if now == release && !force {
        return Installed::Meanwhile;
    }
    if now != *before && now != release {
        ui::error(&format!(
            "{} changed while this update ran, and it is not the release just verified. It was not run, and nothing was replaced.",
            path.display()
        ));
        return Installed::Failed;
    }
    let staged = match release::stage(path, binary) {
        Ok(staged) => staged,
        Err(e) => {
            ui::error(&format!(
                "Could not prepare the update next to {}: {e}. Nothing was replaced.",
                path.display()
            ));
            return Installed::Failed;
        }
    };
    if version_at(staged.path()).as_deref() != Some(latest) {
        ui::error(&format!(
            "The downloaded {latest} does not run on this machine. Nothing was replaced."
        ));
        return Installed::Failed;
    }
    // A Ctrl+C absorbed by a prompt still counts: nothing is replaced.
    if crate::interrupt::interrupted() {
        ui::error("Interrupted. Nothing was replaced.");
        return Installed::Failed;
    }
    if let Err(e) = staged.commit() {
        ui::error(&format!(
            "Could not replace {}: {e}. Nothing was replaced.",
            path.display()
        ));
        return Installed::Failed;
    }
    Installed::Replaced
}

fn replace_in_place(install: &Install, latest: &str, yes: bool, force: bool) -> Outcome {
    let Some(path) = install.binary.clone() else {
        ui::error("Could not tell where this binary lives. Nothing was replaced.");
        return Ok(1);
    };
    // The file this decision is made on, by its bytes: what the update
    // replaces, and nothing that took its place meanwhile.
    let before = found_at(&path);
    if !matches!(before, Found::File(_)) {
        ui::error(&format!(
            "Could not read {} as a plain file. Nothing was replaced.",
            path.display()
        ));
        return Ok(1);
    }
    let question = format!("Replace {} with {latest}?", tilde(&path.to_string_lossy()));
    if let Some(code) = confirmed(&question, yes)? {
        return Ok(code);
    }
    let _armed = crate::interrupt::armed();
    let Some(binary) = download_verified(latest) else {
        return Ok(1);
    };
    match install_binary(&path, &binary, latest, &before, force) {
        Installed::Replaced => {
            ui::success(&format!("Updated to {latest}."));
            Ok(0)
        }
        Installed::Meanwhile => {
            ui::success(&format!(
                "{} was updated to {latest} by another run meanwhile. Nothing was replaced.",
                tilde(&path.to_string_lossy())
            ));
            Ok(0)
        }
        Installed::Failed => Ok(1),
    }
}

/// Let Homebrew update its own keg, then look at what it installed: the tap
/// follows a release by some minutes, and a pinned formula stays where it is.
/// `--force` on a current install reinstalls, which `brew upgrade` would not.
fn run_homebrew(install: &Install, latest: &str, yes: bool, outdated: bool) -> Outcome {
    let verb = if outdated { "upgrade" } else { "reinstall" };
    row(
        "run",
        &cyan(&format!("brew update && brew {verb} {FORMULA}")),
    );
    if let Err(reason) = manager_agrees(install) {
        ui::error(&format!("{}. Nothing was run.", capitalized(&reason)));
        return Ok(1);
    }
    if let Some(code) = confirmed("Run it?", yes)? {
        return Ok(code);
    }
    for args in [&["update"][..], &[verb, FORMULA]] {
        let command = format!("brew {}", args.join(" "));
        // The question has been answered: brew must not ask it again.
        match Command::new("brew")
            .args(args)
            .env("HOMEBREW_NO_ASK", "1")
            .status()
        {
            Ok(status) if status.success() => {}
            Ok(status) => {
                ui::error(&format!("{command} failed ({status})."));
                return Ok(status.code().filter(|c| *c != 0).unwrap_or(1));
            }
            Err(e) => {
                ui::error(&format!("Could not run brew: {e}."));
                return Ok(1);
            }
        }
    }
    // The keg this process runs from may be gone by now; brew knows the link
    // that names the current one.
    let found = Command::new("brew")
        .args(["--prefix", FORMULA])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| PathBuf::from(String::from_utf8_lossy(&o.stdout).trim()))
        .and_then(|prefix| version_at(&prefix.join("bin/gitignore-sync")));
    match found {
        // The tap may have moved on since the lookup.
        Some(found) if found == latest || is_outdated(latest, &found) => {
            ui::success(&format!("Updated to {found}."));
            Ok(0)
        }
        found => {
            ui::error(&format!(
                "brew finished, but its gitignore-sync reports {}, not {latest}.",
                found.as_deref().unwrap_or("no version")
            ));
            ui::detail(&format!(
                "The tap follows a release by some minutes: try again later. A pinned formula stays as it is until {}.",
                cyan("brew unpin gitignore-sync")
            ));
            Ok(1)
        }
    }
}

/// Run the owning manager's command, its output straight to the terminal.
fn run_manager(install: &Install, latest: &str, yes: bool) -> Outcome {
    let Some(argv) = install.argv(Some(latest)) else {
        return Ok(1);
    };
    let command = argv
        .iter()
        .map(|w| crate::install::sh_quote(w))
        .collect::<Vec<_>>()
        .join(" ");
    row("run", &cyan(&command));
    if let Err(reason) = manager_agrees(install) {
        ui::error(&format!("{}. Nothing was run.", capitalized(&reason)));
        return Ok(1);
    }
    if let Some(code) = confirmed("Run it?", yes)? {
        return Ok(code);
    }
    // The manager may rewrite the files this process runs from: nothing but
    // the closing line happens after it.
    match Command::new(&argv[0]).args(&argv[1..]).status() {
        // cargo writes to the same path every time: what it put there must
        // be the version asked for. binstall checks the archive's signature,
        // not which release the signature was made for.
        Ok(status)
            if status.success()
                && install.kind == InstallKind::Cargo
                && install.binary.as_deref().and_then(version_at).as_deref() != Some(latest) =>
        {
            ui::error(&format!(
                "{command} succeeded, but {} does not report {latest}.",
                install
                    .binary
                    .as_deref()
                    .map_or_else(String::new, |b| tilde(&b.to_string_lossy()))
            ));
            Ok(1)
        }
        Ok(status) if status.success() => {
            ui::success(&format!("Updated to {latest}."));
            Ok(0)
        }
        Ok(status) => {
            ui::error(&format!("{command} failed ({status})."));
            Ok(status.code().filter(|c| *c != 0).unwrap_or(1))
        }
        Err(e) => {
            ui::error(&format!("Could not run {}: {e}.", argv[0]));
            Ok(1)
        }
    }
}

/// Under an npm-family manager: offer the standalone binary first. `--yes`
/// and a run with nobody to ask stay with the manager, so a script never
/// switches install paths by surprise.
fn choose_npm_path(install: &Install, latest: &str, yes: bool) -> Outcome {
    let manager = install.kind.package_manager().unwrap_or("npm");
    let Some(command) = install.command(Some(latest)) else {
        return Ok(1);
    };
    if yes {
        return run_manager(install, latest, true);
    }
    if !prompt::can_prompt() {
        ui::error(
            "Nobody is there to choose how to update. Run it with --yes to update with the same manager, or run:",
        );
        ui::detail(&cyan(&command));
        return Ok(1);
    }
    let items = [
        "Switch to the standalone binary (recommended: no Node, updates itself)".to_owned(),
        format!("Update with {manager} ({command})"),
        "Cancel".to_owned(),
    ];
    match prompt::select("How do you want to update?", &items, 0)? {
        Some(0) => switch_to_standalone(install, latest),
        Some(1) => run_manager(install, latest, true),
        _ => {
            ui::info("Nothing was changed.");
            Ok(0)
        }
    }
}

/// Where install.sh puts the binary, and where the switch puts it too.
fn standalone_dir() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("GITIGNORE_SYNC_INSTALL_DIR").filter(|d| !d.is_empty()) {
        return Some(PathBuf::from(dir));
    }
    std::env::var_os("HOME")
        .filter(|h| !h.is_empty())
        .map(|h| PathBuf::from(h).join(".local").join("bin"))
}

/// Whether `dir` is on the PATH, under any spelling that leads to it.
fn on_path_dirs(dir: &Path) -> bool {
    let real = |p: &Path| p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
    let dir = real(dir);
    std::env::var_os("PATH")
        .is_some_and(|path| std::env::split_paths(&path).any(|p| real(&p) == dir))
}

/// Whether `entry` (a `gitignore-sync` or `gis` on the PATH or in the
/// target directory) is this install's own, which goes when its manager
/// removes the package: a link into the wrapper package, or a manager's
/// shim script that execs a file inside it — pnpm writes
/// `exec node "$basedir/…/node_modules/@kirchdev/gitignore-sync/bin/…" "$@"`.
/// A file that only mentions the package, in a comment or anywhere but an
/// `exec` line, is not; nor is any other package in the same
/// `node_modules`.
fn manager_owns(install: &Install, entry: &Path) -> bool {
    let Some(wrapper) = install.wrapper.as_deref() else {
        return false;
    };
    let real = entry.canonicalize().unwrap_or_else(|_| entry.to_path_buf());
    if real.starts_with(wrapper) {
        return true;
    }
    let Some(text) =
        crate::io::read_plain(&real, 64 * 1024).and_then(|b| String::from_utf8(b).ok())
    else {
        return false;
    };
    if !text.starts_with("#!") {
        return false;
    }
    let basedir = real.parent().unwrap_or(Path::new("/"));
    text.lines()
        .filter(|line| line.trim_start().starts_with("exec "))
        // The quoted words of the line: every second piece between quotes.
        .flat_map(|line| line.split('"').skip(1).step_by(2))
        .filter_map(|word| match word.strip_prefix("$basedir/") {
            Some(rest) => Some(basedir.join(rest)),
            None => Path::new(word).is_absolute().then(|| PathBuf::from(word)),
        })
        .filter_map(|path| path.canonicalize().ok())
        .any(|path| path.is_file() && path.starts_with(wrapper))
}

/// Every executable `name` on the PATH but the one in `dir`, in PATH order:
/// a plain file without the execute bit is no command.
fn others_on_path(name: &str, dir: &Path) -> Vec<PathBuf> {
    let Some(path) = std::env::var_os("PATH") else {
        return Vec::new();
    };
    let dir = dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
    std::env::split_paths(&path)
        .filter(|entry| entry.canonicalize().unwrap_or_else(|_| entry.clone()) != dir)
        .map(|entry| entry.join(name))
        .filter(|candidate| executable(candidate))
        .collect()
}

/// A file the shell would run.
fn executable(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
    }
    #[cfg(not(unix))]
    {
        path.is_file()
    }
}

/// Whether the manager on the PATH manages the `node_modules` this copy
/// lives in: `npm root -g`, `pnpm root -g`, `yarn global dir` — or the
/// Cellar, for `brew --cellar`. A manager that answers for another prefix would update or remove another install.
/// bun has no such question; its paths alone placed it.
fn manager_agrees(install: &Install) -> Result<(), String> {
    let (program, args, below): (&str, &[&str], &str) = match install.kind {
        InstallKind::NpmGlobal => ("npm", &["root", "-g"], ""),
        InstallKind::PnpmGlobal => ("pnpm", &["root", "-g"], ""),
        InstallKind::YarnGlobal => ("yarn", &["global", "dir"], "node_modules"),
        InstallKind::Homebrew => ("brew", &["--cellar"], ""),
        _ => return Ok(()),
    };
    let Some(dir) = install.dir.as_deref() else {
        return Err("could not tell where this copy lives".into());
    };
    let answer = Command::new(program)
        .args(args)
        .stderr(std::process::Stdio::null())
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .filter(|a| !a.is_empty())
        .ok_or_else(|| format!("{program} {} did not answer", args.join(" ")))?;
    let root = Path::new(&answer).join(below);
    let same = |a: &Path, b: &Path| match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    };
    if same(&root, dir) {
        Ok(())
    } else {
        Err(format!(
            "the {program} on your PATH manages {}, not {}, where this copy lives",
            root.display(),
            dir.display()
        ))
    }
}

/// A `gitignore-sync` earlier on the PATH than `dir` that is not this
/// install's own: it would still run once the manager's install is gone.
fn shadowed_by(install: &Install, dir: &Path) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    let dir = dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
    for entry in std::env::split_paths(&path) {
        if entry.canonicalize().unwrap_or_else(|_| entry.clone()) == dir {
            return None;
        }
        let candidate = entry.join("gitignore-sync");
        if executable(&candidate) && !manager_owns(install, &candidate) {
            return Some(candidate);
        }
    }
    None
}

/// Everything that would make the switch go wrong, checked before the
/// first change. `Ok` is what sits at the target now — nothing, or a plain
/// file, never run here: whether that file is the release is told by its
/// bytes once they are verified. `Err` carries the reason, worded for a
/// person.
fn plan_switch(install: &Install, dir: &Path) -> Result<Found, String> {
    let manager = install.kind.package_manager().unwrap_or("npm");
    manager_agrees(install)?;
    let path = dir.join("gitignore-sync");
    // The manager's own command directory, or its commands already there:
    // removing the package would take the new binary with it.
    let same_dir = install
        .manager_bin
        .as_deref()
        .is_some_and(|bin| bin.canonicalize().ok() == dir.canonicalize().ok());
    let owned = ["gitignore-sync", "gis"]
        .iter()
        .any(|name| manager_owns(install, &dir.join(name)));
    if same_dir || owned {
        return Err(format!(
            "{} is where {manager} keeps its own gitignore-sync and gis, so removing the {manager} install would take the new binary with it. Set GITIGNORE_SYNC_INSTALL_DIR to another directory on your PATH",
            dir.display()
        ));
    }
    let found = found_at(&path);
    if found == Found::Other {
        return Err(format!(
            "{} is taken by something that is not a plain file",
            path.display()
        ));
    }
    // Another copy earlier on the PATH would still run after the switch.
    if on_path_dirs(dir)
        && let Some(other) = shadowed_by(install, dir)
    {
        return Err(format!(
            "{} comes before {} on your PATH and would still run after the switch",
            other.display(),
            dir.display()
        ));
    }
    Ok(found)
}

/// Put the standalone binary down first, then remove the manager's install:
/// never two installs on the PATH, never a moment without the tool. What
/// could go wrong is checked before the first change ([`plan_switch`]), and
/// the result after the last: the command on the PATH must be the new one.
fn switch_to_standalone(install: &Install, latest: &str) -> Outcome {
    let manager = install.kind.package_manager().unwrap_or("npm");
    let Some(dir) = standalone_dir() else {
        ui::error(
            "Neither GITIGNORE_SYNC_INSTALL_DIR nor HOME is set, so there is nowhere to install to.",
        );
        return Ok(1);
    };
    if std::fs::create_dir_all(&dir).is_err() || !writable(&dir) {
        ui::error(&format!(
            "{} is not writable for you, and gitignore-sync never runs sudo. Nothing was changed.",
            dir.display()
        ));
        return Ok(1);
    }
    // Before anything there is looked at or replaced; from here on the
    // checked path, never links in the one configured.
    let dir = match crate::install::private_dir(&dir) {
        Ok(dir) => dir,
        Err(open) => {
            ui::error(&format!(
                "{} can be written by other users, so gitignore-sync will not install below it. Set GITIGNORE_SYNC_INSTALL_DIR to a directory only you can write to. Nothing was changed.",
                open.display()
            ));
            return Ok(1);
        }
    };
    let before = match plan_switch(install, &dir) {
        Ok(found) => found,
        Err(reason) => {
            ui::error(&format!("{}. Nothing was changed.", capitalized(&reason)));
            return Ok(1);
        }
    };
    let path = dir.join("gitignore-sync");
    let armed = crate::interrupt::armed();
    let Some(binary) = download_verified(latest) else {
        return Ok(1);
    };
    let release = Found::bytes(&binary);
    // A file already there is the release just verified — an earlier switch
    // that could not remove the manager's install — or it is left alone:
    // an older standalone copy, or anything else, is never run to find out.
    if before != Found::Nothing && before != release {
        ui::error(&format!(
            "{} holds something other than gitignore-sync {latest}. It was not run; remove it or set GITIGNORE_SYNC_INSTALL_DIR to another directory. Nothing was changed.",
            path.display()
        ));
        return Ok(1);
    }
    let installed = if before == release {
        Installed::Meanwhile
    } else {
        install_binary(&path, &binary, latest, &Found::Nothing, false)
    };
    // The manager's removal below gets Ctrl+C as it always does.
    drop(armed);
    match installed {
        Installed::Replaced => step("install", &tilde(&path.to_string_lossy())),
        Installed::Meanwhile => step(
            "install",
            &dim(&format!(
                "{} already holds {latest}",
                tilde(&path.to_string_lossy())
            )),
        ),
        Installed::Failed => return Ok(1),
    }

    let alias = dir.join("gis");
    if alias.symlink_metadata().is_err() {
        // Every other gis on the PATH counts, not only the first: one the
        // removal leaves behind would be covered by the new alias.
        let other = others_on_path("gis", &dir)
            .into_iter()
            .find(|other| !manager_owns(install, other));
        match other {
            Some(other) => step(
                "alias",
                &dim(&format!(
                    "skipped: 'gis' is already taken ({})",
                    other.display()
                )),
            ),
            _ =>
            {
                #[cfg(unix)]
                if std::os::unix::fs::symlink("gitignore-sync", &alias).is_ok() {
                    step(
                        "alias",
                        &format!("{} -> gitignore-sync", tilde(&alias.to_string_lossy())),
                    );
                }
            }
        }
    }

    let removal = install.removal().unwrap_or_default();
    let removal_text = removal
        .iter()
        .map(|w| crate::install::sh_quote(w))
        .collect::<Vec<_>>()
        .join(" ");
    if !on_path_dirs(&dir) {
        ui::warn(&format!(
            "{} is not on your PATH, so the {manager} install stays for now.",
            tilde(&dir.to_string_lossy())
        ));
        ui::detail(&format!(
            "Add it, e.g. {}, then run: {}",
            cyan(&format!(
                "export PATH={}:\"$PATH\"",
                crate::install::sh_quote(&dir.to_string_lossy())
            )),
            cyan(&removal_text)
        ));
        return Ok(1);
    }
    step("remove", &cyan(&removal_text));
    let removed = !removal.is_empty()
        && Command::new(&removal[0])
            .args(&removal[1..])
            .stdout(std::process::Stdio::null())
            .status()
            .is_ok_and(|s| s.success());
    if !removed {
        ui::warn(&format!(
            "The standalone binary is installed, but the {manager} install is still there. Remove it yourself: {}",
            cyan(&removal_text)
        ));
        ui::detail(&format!(
            "Or run {} again: it picks up where this run stopped.",
            cyan(UPDATE_COMMAND)
        ));
        return Ok(1);
    }
    // What a new shell will run now: this file, still the verified bytes.
    // Told by its path and its bytes, not by running it.
    let canonical = path.canonicalize().unwrap_or_else(|_| path.clone());
    let reached = on_path("gitignore-sync").and_then(|p| p.canonicalize().ok());
    if reached.as_deref() != Some(canonical.as_path()) || found_at(&canonical) != release {
        ui::error(&format!(
            "The {manager} install is gone, but gitignore-sync on your PATH is {}, not {latest} at {}.",
            reached.map_or_else(|| "missing".into(), |p| p.display().to_string()),
            tilde(&path.to_string_lossy())
        ));
        ui::detail("Install it again, checked before it runs:");
        for line in
            crate::install::verified_install(latest, Some(latest), crate::install::OWN_DIR).lines()
        {
            ui::detail(&cyan(line));
        }
        return Ok(1);
    }
    ui::success(&format!(
        "Switched to the standalone binary, version {latest}."
    ));
    ui::log(&format!(
        "  From now on {} updates it in place.",
        cyan(UPDATE_COMMAND)
    ));
    Ok(0)
}
