//! How this binary got onto the machine, and what updates it.
//!
//! Whoever installed gitignore-sync owns updating it: the release binary
//! updates itself, cargo, brew and the npm-family managers run their own command, a
//! project's devDependency belongs to its package.json and an npx run to its
//! invocation. Classification reads the shape of the paths a run actually
//! has — the binary itself, and the npm shim that started it — and anything
//! it does not recognise lands on `unknown`, which runs nothing.

use std::path::{Path, PathBuf};

use serde::Serialize;

pub const NPM_PACKAGE: &str = "@kirchdev/gitignore-sync";
pub const CRATE: &str = "gitignore-sync";
/// The full name, so that `brew` never picks another tap's formula.
pub const FORMULA: &str = "kirchdev/tap/gitignore-sync";
const RELEASES: &str = "https://github.com/kirchDev/gitignore-sync/releases/download";

/// `s` as one POSIX `sh` word: as is when it is plainly safe, otherwise in
/// single quotes with every `'` closed, escaped and reopened.
pub fn sh_quote(s: &str) -> String {
    let plain = !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_@%+=:,./-".contains(&b));
    if plain {
        s.to_owned()
    } else {
        format!("'{}'", s.replace('\'', r"'\''"))
    }
}

/// Install a release binary into `dir` (already a shell word) the way that
/// never runs an unchecked script. `source`'s install.sh and its signature
/// are downloaded whole into a private directory made for them and removed
/// afterwards, in a subshell that stops at the first failure — a `mktemp`
/// that fails included — and never writes into the user's own directory.
/// minisign checks them against the release
/// key, and the signed comment must name `source`'s tag and install.sh.
/// Only then does the script run — for `version`, or the latest release,
/// which it resolves itself, when that is not known offline.
pub fn verified_install(source: &str, version: Option<&str>, dir: &str) -> String {
    let base = format!("{RELEASES}/v{source}");
    let pin = version.map_or_else(String::new, |v| format!(" --version {v}"));
    format!(
        "(set -e; d=\"$(mktemp -d)\"; trap 'rm -rf -- \"${{d:?}}\"' EXIT; cd \"${{d:?}}\"\n  curl -fsSLO {base}/install.sh\n  curl -fsSLO {base}/install.sh.sig\n  minisign -V -P {} -m install.sh -x install.sh.sig | grep -Fq 'tag=v{source} file=install.sh '\n  sh install.sh --dir {dir}{pin})",
        sh_quote(crate::release::release_key_text())
    )
}

/// A directory the user owns, as a shell word that expands there.
pub const OWN_DIR: &str = "\"$HOME/.local/bin\"";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum InstallKind {
    /// The release binary, installed by install.sh or by hand.
    Curl,
    Cargo,
    Homebrew,
    NpmGlobal,
    PnpmGlobal,
    YarnGlobal,
    BunGlobal,
    /// A project's dependency, pinned by its package.json.
    DevDependency,
    /// A one-off npx / dlx / bunx copy.
    Npx,
    /// Built inside a git work tree of this crate.
    Linked,
    Unknown,
}

impl InstallKind {
    /// How `info` and `self-update` name it.
    pub fn label(self) -> &'static str {
        match self {
            Self::Curl => "curl",
            Self::Cargo => "cargo",
            Self::Homebrew => "homebrew",
            Self::NpmGlobal => "npm, global",
            Self::PnpmGlobal => "pnpm, global",
            Self::YarnGlobal => "yarn, global",
            Self::BunGlobal => "bun, global",
            Self::DevDependency => "devDependency",
            Self::Npx => "npx",
            Self::Linked => "linked / dev build",
            Self::Unknown => "unknown",
        }
    }

    /// The package manager behind an npm-family global install.
    pub fn package_manager(self) -> Option<&'static str> {
        match self {
            Self::NpmGlobal => Some("npm"),
            Self::PnpmGlobal => Some("pnpm"),
            Self::YarnGlobal => Some("yarn"),
            Self::BunGlobal => Some("bun"),
            _ => None,
        }
    }
}

/// Everything classification reads, gathered once so tests can fake it.
#[derive(Debug, Clone, Default)]
pub struct Probe {
    /// The executed binary, symlinks resolved, as text for classifying.
    pub binary: Option<String>,
    /// The same path as the OS spells it, which an update writes to: text
    /// conversion is lossy for a path that is not UTF-8.
    pub binary_path: Option<PathBuf>,
    /// The npm shim that started it (`GITIGNORE_SYNC_NPM_BIN`), as invoked.
    pub shim: Option<String>,
    /// The npm wrapper package's directory, when `shim` is a file inside
    /// it (`…/node_modules/@kirchdev/gitignore-sync`), links resolved.
    pub wrapper: Option<PathBuf>,
    /// `shim` names no wrapper of this package, or the binary is no
    /// platform package's: two origins that disagree.
    pub shim_conflict: bool,
    /// The `lib` above the binary's `node_modules` is a project (it holds a
    /// package.json), not npm's global `{prefix}/lib`.
    pub lib_project: bool,
    /// `npm_config_user_agent`, set by whichever manager ran the shim.
    pub user_agent: Option<String>,
    pub home: Option<String>,
    pub cargo_home: Option<String>,
    pub pnpm_home: Option<String>,
    pub bun_install: Option<String>,
    pub npm_prefix: Option<String>,
    /// Built inside a git work tree of this crate.
    pub linked: bool,
    /// Built from this crate's sources outside a git work tree.
    pub source_build: bool,
}

impl Probe {
    /// This process. `linked` and `source_build` come from `info`'s build
    /// detection, which looks for this crate's sources around the binary.
    pub fn current(linked: bool, source_build: bool) -> Self {
        let var = |name: &str| std::env::var(name).ok().filter(|v| !v.is_empty());
        let binary_path = std::env::current_exe().and_then(|p| p.canonicalize()).ok();
        let shim = var("GITIGNORE_SYNC_NPM_BIN");
        let wrapper = shim.as_deref().and_then(|s| wrapper_package(Path::new(s)));
        let platform = binary_path.as_deref().is_some_and(in_platform_package);
        let lib_project = binary_path.as_deref().is_some_and(|b| {
            b.ancestors()
                .find(|a| a.file_name().is_some_and(|n| n == "node_modules"))
                .and_then(Path::parent)
                .is_some_and(|lib| lib.ends_with("lib") && lib.join("package.json").exists())
        });
        Self {
            shim_conflict: shim.is_some() && (wrapper.is_none() || !platform),
            wrapper,
            lib_project,
            binary: binary_path
                .as_deref()
                .map(|p| p.to_string_lossy().into_owned()),
            binary_path,
            shim,
            user_agent: var("npm_config_user_agent"),
            home: var("HOME"),
            cargo_home: var("CARGO_HOME"),
            pnpm_home: var("PNPM_HOME"),
            bun_install: var("BUN_INSTALL"),
            npm_prefix: var("npm_config_prefix"),
            linked,
            source_build,
        }
    }
}

/// The wrapper package's directory, if `shim` is an existing file inside
/// `…/node_modules/@kirchdev/gitignore-sync/`, links resolved.
fn wrapper_package(shim: &Path) -> Option<PathBuf> {
    let real = shim.canonicalize().ok().filter(|p| p.is_file())?;
    real.ancestors()
        .find(|a| a.ends_with(Path::new("node_modules").join(NPM_PACKAGE)))
        .map(Path::to_path_buf)
}

/// Whether `binary` sits in one of the platform packages,
/// `…/node_modules/@kirchdev/gitignore-sync-<platform>/`.
fn in_platform_package(binary: &Path) -> bool {
    let (scope, name) = NPM_PACKAGE.split_once('/').unwrap_or(("", NPM_PACKAGE));
    binary.ancestors().any(|a| {
        a.file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.starts_with(&format!("{name}-")))
            && a.parent().is_some_and(|p| {
                p.file_name().is_some_and(|n| n == scope)
                    && p.parent()
                        .is_some_and(|nm| nm.file_name().is_some_and(|n| n == "node_modules"))
            })
    })
}

fn has_segment(path: &str, segment: &str) -> bool {
    format!("{path}/").contains(&format!("/{segment}/"))
}

fn under(path: &str, prefix: Option<&str>) -> bool {
    let Some(prefix) = prefix else { return false };
    let base = crate::js::normalize(prefix);
    let base = base.trim_end_matches('/');
    !base.is_empty() && (path == base || path.starts_with(&format!("{base}/")))
}

/// `/global/5/` up to pnpm 10, `/global/v11/` since pnpm 11.
fn pnpm_global(path: &str) -> bool {
    path.split('/')
        .collect::<Vec<_>>()
        .windows(2)
        .any(|w| w[0] == "global" && is_generation(w[1]))
}

/// pnpm's virtual store, `…/store/v11/links/…`: a project's dependency
/// resolves in there too, so it proves only that pnpm put it there.
fn pnpm_store(path: &str) -> bool {
    path.split('/')
        .collect::<Vec<_>>()
        .windows(3)
        .any(|w| w[0] == "store" && is_generation(w[1]) && w[2] == "links")
}

fn is_generation(s: &str) -> bool {
    let digits = s.strip_prefix('v').unwrap_or(s);
    !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())
}

/// A copy unpacked for one `npx` / `pnpm dlx` / `bunx` run.
fn ephemeral(path: &str) -> bool {
    has_segment(path, "_npx") || has_segment(path, "dlx") || path.contains("/install/cache/")
}

/// Homebrew's Cellar, if `binary` is a keg's command in it:
/// `<Cellar>/gitignore-sync/<version>/bin/gitignore-sync`, whatever the prefix.
fn cellar(binary: &Path) -> Option<&Path> {
    let rack = binary.ancestors().nth(3)?;
    (binary.ends_with("bin/gitignore-sync") && rack.ends_with("Cellar/gitignore-sync"))
        .then(|| rack.parent())
        .flatten()
}

/// Which install this is, from the paths alone.
pub fn classify(probe: &Probe) -> InstallKind {
    if probe.linked {
        return InstallKind::Linked;
    }
    if probe.source_build || probe.shim_conflict {
        return InstallKind::Unknown;
    }
    let Some(binary) = probe.binary.as_deref() else {
        return InstallKind::Unknown;
    };
    let paths: Vec<&str> = probe.shim.as_deref().into_iter().chain([binary]).collect();

    // Ephemeral first: an npx copy sits inside a manager's home, so every
    // check below would also match it.
    if paths.iter().any(|p| ephemeral(p)) {
        return InstallKind::Npx;
    }
    if probe.shim.is_some() || has_segment(binary, "node_modules") {
        if paths
            .iter()
            .any(|p| under(p, probe.bun_install.as_deref()) || p.contains("/.bun/install/global/"))
        {
            return InstallKind::BunGlobal;
        }
        // Only the shim may place pnpm by $PNPM_HOME: since pnpm 11 the store
        // below it is shared with every project on the machine.
        if probe
            .shim
            .as_deref()
            .is_some_and(|s| under(s, probe.pnpm_home.as_deref()))
            || paths.iter().any(|p| pnpm_global(p))
        {
            return InstallKind::PnpmGlobal;
        }
        if paths
            .iter()
            .any(|p| has_segment(p, "yarn") && has_segment(p, "global"))
        {
            return InstallKind::YarnGlobal;
        }
        if (binary.contains("/lib/node_modules/") && !probe.lib_project)
            || paths.iter().any(|p| under(p, probe.npm_prefix.as_deref()))
        {
            return InstallKind::NpmGlobal;
        }
        if pnpm_store(binary) {
            return InstallKind::Unknown;
        }
        if has_segment(binary, "node_modules") {
            return InstallKind::DevDependency;
        }
        return InstallKind::Unknown;
    }
    if cellar(Path::new(binary)).is_some() {
        return InstallKind::Homebrew;
    }
    let cargo_bin = probe
        .cargo_home
        .clone()
        .or_else(|| probe.home.as_ref().map(|h| format!("{h}/.cargo")))
        .map(|c| format!("{}/bin", c.trim_end_matches('/')));
    if under(binary, cargo_bin.as_deref()) {
        return InstallKind::Cargo;
    }
    InstallKind::Curl
}

/// Whether this user may create files in `dir` — what replacing a binary
/// there, or a manager rewriting its tree, needs. Asked of the kernel with
/// `access`, which knows root, ACLs and a read-only mount, and creates
/// nothing: deciding whether to show a notice must leave no trace in an
/// install directory. The update itself still fails cleanly if the answer
/// was wrong.
pub fn writable(dir: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        let Ok(path) = std::ffi::CString::new(dir.as_os_str().as_bytes()) else {
            return false;
        };
        // SAFETY: a valid NUL-terminated path; access only reads it.
        unsafe { libc::access(path.as_ptr(), libc::W_OK | libc::X_OK) == 0 }
    }
    #[cfg(not(unix))]
    {
        std::fs::metadata(dir).is_ok_and(|m| !m.permissions().readonly())
    }
}

/// The directory — `dir` itself or one of its ancestors — through which
/// someone other than this user could swap what `dir` holds, if there is
/// one: a binary there could be replaced before or after it runs.
pub fn exposed(dir: &Path) -> Option<PathBuf> {
    private_dir(dir).err()
}

/// `dir` as the path that was checked: links resolved, every directory on
/// it writable by no one but this user and root. Whatever is then staged,
/// compared or renamed goes through this path, never through the one
/// given, whose links someone else might redirect. `Err` names the
/// directory others could write through.
///
/// A directory is exposed when another user (root aside) owns it, when
/// everyone may write it, or when its group may and that group is not
/// shown to be this user's alone ([`group_is_mine`]). An ancestor with the
/// sticky bit is exempt, as others may not rename what is not theirs; `dir`
/// itself is not, since others could still add entries beside the binary.
/// The part of `dir` not created yet will be created by this user.
pub fn private_dir(dir: &Path) -> Result<PathBuf, PathBuf> {
    let dir = canonical_so_far(dir);
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        // SAFETY: geteuid has no preconditions and cannot fail.
        let me = unsafe { libc::geteuid() };
        let mut mine: Vec<(u32, bool)> = Vec::new();
        for (depth, path) in dir.ancestors().enumerate() {
            let Ok(m) = std::fs::symlink_metadata(path) else {
                continue;
            };
            let mode = m.mode();
            let owned = m.uid() == me || m.uid() == 0;
            let group_open = mode & 0o020 != 0 && {
                let gid = m.gid();
                let known = mine.iter().find(|(g, _)| *g == gid).map(|(_, b)| *b);
                let private = known.unwrap_or_else(|| {
                    let private = group_is_mine(gid, me);
                    mine.push((gid, private));
                    private
                });
                !private
            };
            let open = mode & 0o002 != 0 || group_open;
            let sticky = depth > 0 && mode & 0o1000 != 0;
            if !owned || (open && !sticky) {
                return Err(path.to_path_buf());
            }
        }
    }
    Ok(dir)
}

/// `dir` with its links resolved as far as it exists, the rest appended.
fn canonical_so_far(dir: &Path) -> PathBuf {
    let mut missing = Vec::new();
    let mut at = dir.to_path_buf();
    loop {
        if let Ok(real) = std::fs::canonicalize(&at) {
            return missing.iter().rev().fold(real, |p, name| p.join(name));
        }
        match (at.parent(), at.file_name()) {
            (Some(parent), Some(name)) => {
                missing.push(name.to_owned());
                at = parent.to_path_buf();
            }
            _ => return dir.to_path_buf(),
        }
    }
}

/// Whether group `gid` is shown to hold no one but this user: it exists,
/// lists no other member, and is no other account's primary group. What
/// the account databases cannot show counts as shared.
#[cfg(unix)]
fn group_is_mine(gid: libc::gid_t, me: libc::uid_t) -> bool {
    use std::ffi::CStr;
    let mut pwd_buf = vec![0 as libc::c_char; 16 * 1024];
    // SAFETY: zeroed is a valid passwd to be filled in.
    let mut pwd: libc::passwd = unsafe { std::mem::zeroed() };
    let mut found = std::ptr::null_mut();
    // SAFETY: the buffer outlives every use of the pointers written into
    // pwd; found is null or points at pwd.
    let rc = unsafe {
        libc::getpwuid_r(
            me,
            &mut pwd,
            pwd_buf.as_mut_ptr(),
            pwd_buf.len(),
            &mut found,
        )
    };
    if rc != 0 || found.is_null() {
        return false;
    }
    // SAFETY: getpwuid_r succeeded, so pw_name is a valid C string.
    let my_name = unsafe { CStr::from_ptr(pwd.pw_name) }.to_owned();
    let mut grp_buf = vec![0 as libc::c_char; 64 * 1024];
    // SAFETY: zeroed is a valid group to be filled in.
    let mut grp: libc::group = unsafe { std::mem::zeroed() };
    let mut found = std::ptr::null_mut();
    // SAFETY: as above, for the group entry.
    let rc = unsafe {
        libc::getgrgid_r(
            gid,
            &mut grp,
            grp_buf.as_mut_ptr(),
            grp_buf.len(),
            &mut found,
        )
    };
    if rc != 0 || found.is_null() {
        return false;
    }
    let mut member = grp.gr_mem;
    // SAFETY: gr_mem is a null-terminated array of C strings in grp_buf.
    unsafe {
        while !member.is_null() && !(*member).is_null() {
            if CStr::from_ptr(*member) != my_name.as_c_str() {
                return false;
            }
            member = member.add(1);
        }
    }
    // The passwd enumeration is one cursor per process: two threads inside
    // it at once (parallel tests, at least) close each other's stream, which
    // musl answers with a segfault. The lock makes each walk the only one.
    static PASSWD_WALK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _walk = PASSWD_WALK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    // SAFETY: the lock keeps every other walk of this process out from
    // setpwent to endpwent, and each entry is read before the next call.
    unsafe {
        libc::setpwent();
        let mut alone = true;
        loop {
            let entry = libc::getpwent();
            if entry.is_null() {
                break;
            }
            if (*entry).pw_gid == gid && (*entry).pw_uid != me {
                alone = false;
                break;
            }
        }
        libc::endpwent();
        alone
    }
}

/// Whether [`exposed`] finds a directory others could write through.
pub fn shared(dir: &Path) -> bool {
    exposed(dir).is_some()
}

#[derive(Debug, Clone, Serialize)]
pub struct Install {
    pub kind: InstallKind,
    /// The binary for a release or cargo install; the npm wrapper the
    /// manager started for an npm-family one. For showing.
    pub path: Option<String>,
    /// The running binary, exactly as the OS names it: what replacing a
    /// release binary renames over.
    #[serde(skip)]
    pub binary: Option<PathBuf>,
    /// The directory an update rewrites: the binary's for a release or cargo
    /// install, the `node_modules` the package sits in otherwise.
    #[serde(skip)]
    pub dir: Option<PathBuf>,
    /// Whether this user may write `dir`.
    #[serde(skip)]
    pub writable: bool,
    /// The manager that ran a devDependency's shim, from its user agent.
    #[serde(skip)]
    pub project_manager: &'static str,
    /// The npm wrapper package's directory, links resolved: what is this
    /// install's own, and goes when its manager removes it.
    #[serde(skip)]
    pub wrapper: Option<PathBuf>,
    /// Where a global manager puts the package's commands (`gitignore-sync`,
    /// `gis`), when that is known from the paths alone.
    #[serde(skip)]
    pub manager_bin: Option<PathBuf>,
}

/// The `node_modules` directory closest to the package, read from the npm
/// wrapper's path first: pnpm's binary may resolve into its shared store.
fn node_modules(probe: &Probe) -> Option<PathBuf> {
    [probe.shim.as_deref(), probe.binary.as_deref()]
        .into_iter()
        .flatten()
        .find_map(|p| {
            Path::new(p)
                .ancestors()
                .find(|a| a.file_name().is_some_and(|n| n == "node_modules"))
                .map(Path::to_path_buf)
        })
}

impl Install {
    pub fn detect(probe: &Probe) -> Self {
        let kind = classify(probe);
        let binary = probe
            .binary_path
            .as_deref()
            .or(probe.binary.as_deref().map(Path::new));
        let dir: Option<PathBuf> = match kind {
            InstallKind::Curl | InstallKind::Cargo => {
                binary.and_then(Path::parent).map(Path::to_path_buf)
            }
            InstallKind::Homebrew => binary.and_then(cellar).map(Path::to_path_buf),
            InstallKind::NpmGlobal
            | InstallKind::PnpmGlobal
            | InstallKind::YarnGlobal
            | InstallKind::BunGlobal
            | InstallKind::DevDependency => node_modules(probe),
            _ => None,
        };
        let writable = dir.as_deref().is_some_and(writable);
        let project_manager = match probe.user_agent.as_deref() {
            Some(ua) if ua.starts_with("pnpm/") => "pnpm",
            Some(ua) if ua.starts_with("yarn/") => "yarn",
            Some(ua) if ua.starts_with("bun/") => "bun",
            _ => "npm",
        };
        let path = match kind {
            InstallKind::DevDependency => dir.as_ref().map(|d| d.to_string_lossy().into_owned()),
            k if k.package_manager().is_some() => probe.shim.clone().or(probe.binary.clone()),
            _ => probe.binary.clone(),
        };
        let home_bin = |var: Option<&str>, fallback: &str| {
            var.map(PathBuf::from)
                .or_else(|| probe.home.as_ref().map(|h| Path::new(h).join(fallback)))
                .map(|p| p.join("bin"))
        };
        let manager_bin = match kind {
            // `{prefix}/lib/node_modules` → `{prefix}/bin`.
            InstallKind::NpmGlobal => dir
                .as_deref()
                .and_then(Path::parent)
                .filter(|lib| lib.ends_with("lib"))
                .and_then(Path::parent)
                .map(|prefix| prefix.join("bin"))
                .or_else(|| probe.npm_prefix.as_ref().map(|p| Path::new(p).join("bin"))),
            InstallKind::PnpmGlobal => probe.pnpm_home.as_ref().map(PathBuf::from),
            InstallKind::BunGlobal => home_bin(probe.bun_install.as_deref(), ".bun"),
            _ => None,
        };
        Self {
            kind,
            path,
            binary: binary.map(Path::to_path_buf),
            dir,
            writable,
            project_manager,
            wrapper: probe.wrapper.clone(),
            manager_bin,
        }
    }

    /// The command a package manager runs to update this install to
    /// `version` (`None`: the latest), as an argument vector — run directly,
    /// never through a shell. `None` for an install no manager owns.
    pub fn argv(&self, version: Option<&str>) -> Option<Vec<String>> {
        let at = format!("{NPM_PACKAGE}@{}", version.unwrap_or("latest"));
        let words: Vec<&str> = match self.kind {
            InstallKind::Cargo => {
                let pinned = version.map_or_else(|| CRATE.to_owned(), |v| format!("{CRATE}@{v}"));
                return Some(if binstall_available() {
                    // --only-signed: an archive without a signature that the
                    // crate's own key verifies is refused, never installed.
                    vec![
                        "cargo".into(),
                        "binstall".into(),
                        "--no-confirm".into(),
                        "--only-signed".into(),
                        pinned,
                    ]
                } else {
                    vec!["cargo".into(), "install".into(), "--locked".into(), pinned]
                });
            }
            // A formula has one version, the tap's.
            InstallKind::Homebrew => {
                return Some(vec!["brew".into(), "upgrade".into(), FORMULA.into()]);
            }
            InstallKind::NpmGlobal => vec!["npm", "install", "-g"],
            InstallKind::PnpmGlobal => vec!["pnpm", "add", "-g"],
            InstallKind::YarnGlobal => vec!["yarn", "global", "add"],
            InstallKind::BunGlobal => vec!["bun", "add", "-g"],
            InstallKind::DevDependency => match self.project_manager {
                "pnpm" => vec!["pnpm", "add", "-D"],
                "yarn" => vec!["yarn", "add", "-D"],
                "bun" => vec!["bun", "add", "-d"],
                _ => vec!["npm", "install", "-D"],
            },
            _ => return None,
        };
        Some(words.into_iter().map(str::to_owned).chain([at]).collect())
    }

    /// The command that updates this install, as a user would type it,
    /// every dynamic word quoted for `sh`. For a release binary that is the
    /// checked install.sh ([`verified_install`]), which this tool only ever
    /// prints: into its own directory when that is writable, otherwise into
    /// one the user owns. Never with sudo. Several lines for that one.
    pub fn command(&self, version: Option<&str>) -> Option<String> {
        if self.kind == InstallKind::Homebrew {
            // `brew upgrade` alone may go by a copy of the tap that is a day old.
            return Some(format!("brew update && brew upgrade {FORMULA}"));
        }
        if self.kind != InstallKind::Curl {
            return self
                .argv(version)
                .map(|a| a.iter().map(|w| sh_quote(w)).collect::<Vec<_>>().join(" "));
        }
        let dir = match &self.dir {
            Some(dir) if self.writable => sh_quote(&dir.to_string_lossy()),
            _ => OWN_DIR.to_owned(),
        };
        // Offline, the latest version is unknown: the script this version
        // shipped with, whose signature this binary can check, resolves it.
        Some(match version {
            Some(v) => verified_install(v, Some(v), &dir),
            None => verified_install(crate::VERSION, None, &dir),
        })
    }

    /// What ends an npm-family global install, for the switch to the
    /// standalone binary.
    pub fn removal(&self) -> Option<Vec<String>> {
        let words: &[&str] = match self.kind {
            InstallKind::NpmGlobal => &["npm", "uninstall", "-g"],
            InstallKind::PnpmGlobal => &["pnpm", "remove", "-g"],
            InstallKind::YarnGlobal => &["yarn", "global", "remove"],
            InstallKind::BunGlobal => &["bun", "remove", "-g"],
            _ => return None,
        };
        Some(
            words
                .iter()
                .copied()
                .chain([NPM_PACKAGE])
                .map(str::to_owned)
                .collect(),
        )
    }

    /// Why `self-update` cannot update this install itself, or `None`.
    pub fn blocker(&self) -> Option<String> {
        Some(match self.kind {
            InstallKind::Linked => {
                "this is a dev build linked from a git work tree; update it with git pull".into()
            }
            InstallKind::Npx => {
                "npx runs whichever version you ask for; there is nothing to update".into()
            }
            InstallKind::DevDependency => {
                "this copy is pinned by package.json; bump it there".into()
            }
            InstallKind::Unknown => {
                "the install layout was not recognised, so no update is safe to run".into()
            }
            InstallKind::Curl if crate::release::target().is_none() => {
                "there is no release binary for this platform".into()
            }
            InstallKind::Curl if let Some(open) = self.dir.as_deref().and_then(exposed) => {
                format!(
                    "{} can be written by other users, so gitignore-sync will not replace a binary below it",
                    open.display()
                )
            }
            _ if !self.writable => format!(
                "{} is not writable for you, and gitignore-sync never runs sudo",
                self.dir.as_deref().map_or_else(
                    || "the install directory".into(),
                    |d| d.to_string_lossy().into_owned()
                )
            ),
            _ => return None,
        })
    }

    /// What to tell a user who should update to `version`:
    /// `gitignore-sync self-update` where that can act, the owner's own
    /// command where it cannot, nothing where there is nothing to run.
    pub fn update_hint(&self, version: &str) -> Option<String> {
        if self.blocker().is_none() {
            return Some(crate::commands::UPDATE_COMMAND.into());
        }
        match self.kind {
            InstallKind::Npx | InstallKind::Linked | InstallKind::Unknown => None,
            _ => self.command(Some(version)),
        }
    }
}

/// `cargo binstall` is a separate binary, `cargo-binstall`, on the PATH.
pub fn binstall_available() -> bool {
    on_path("cargo-binstall").is_some()
}

/// The first `name` on the PATH, if any.
pub fn on_path(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|dir| dir.join(name))
        .find(|candidate| candidate.is_file())
}

/// `~/…` for a path under $HOME, the path itself otherwise.
pub fn tilde(path: &str) -> String {
    match std::env::var("HOME") {
        Ok(home) if !home.is_empty() && path.starts_with(&format!("{home}/")) => {
            format!("~{}", &path[home.len()..])
        }
        _ => path.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A group no account database knows holds no one shown to be this
    /// user alone, so a directory it may write is exposed.
    #[test]
    #[cfg(unix)]
    fn a_group_writable_directory_needs_a_group_shown_to_be_private() {
        use std::os::unix::fs::PermissionsExt;
        // SAFETY: geteuid has no preconditions and cannot fail.
        let me = unsafe { libc::geteuid() };
        assert!(!group_is_mine(4_242_424, me));
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("bin");
        std::fs::create_dir(&dir).unwrap();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o770)).unwrap();
        if std::os::unix::fs::chown(&dir, None, Some(4_242_424)).is_err() {
            return; // Only root may hand a directory to another group.
        }
        assert_eq!(private_dir(&dir), Err(dir.canonicalize().unwrap()));
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o750)).unwrap();
        assert!(private_dir(&dir).is_ok());
    }

    /// The checked path is the resolved one, missing parts appended: links
    /// in the path given play no part in anything done afterwards.
    #[test]
    #[cfg(unix)]
    fn the_checked_path_resolves_links() {
        let tmp = tempfile::tempdir().unwrap();
        let real = tmp.path().join("real");
        std::fs::create_dir(&real).unwrap();
        let link = tmp.path().join("link");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        assert_eq!(
            private_dir(&link.join("not/yet")),
            Ok(real.canonicalize().unwrap().join("not/yet"))
        );
    }

    fn probe(binary: &str, shim: Option<&str>) -> Probe {
        Probe {
            binary: Some(binary.into()),
            shim: shim.map(str::to_owned),
            home: Some("/home/me".into()),
            pnpm_home: Some("/home/me/.local/share/pnpm".into()),
            ..Probe::default()
        }
    }

    const PLATFORM: &str = "@kirchdev/gitignore-sync-linux-x64/bin/gitignore-sync";
    const WRAPPER: &str = "@kirchdev/gitignore-sync/npm/gitignore-sync.mjs";

    #[test]
    fn tells_every_install_path_apart() {
        let cases = [
            (
                probe("/home/me/.local/bin/gitignore-sync", None),
                InstallKind::Curl,
            ),
            (
                probe("/usr/local/bin/gitignore-sync", None),
                InstallKind::Curl,
            ),
            (
                probe("/home/me/.cargo/bin/gitignore-sync", None),
                InstallKind::Cargo,
            ),
            (
                probe(
                    "/opt/homebrew/Cellar/gitignore-sync/0.8.0/bin/gitignore-sync",
                    None,
                ),
                InstallKind::Homebrew,
            ),
            (
                probe(
                    "/home/linuxbrew/.linuxbrew/Cellar/gitignore-sync/0.8.0_1/bin/gitignore-sync",
                    None,
                ),
                InstallKind::Homebrew,
            ),
            // Below Homebrew's prefix, but no keg of ours.
            (
                probe("/opt/homebrew/bin/gitignore-sync", None),
                InstallKind::Curl,
            ),
            // A global npm package of Homebrew's Node is npm's.
            (
                probe(
                    &format!("/opt/homebrew/lib/node_modules/{PLATFORM}"),
                    Some(&format!("/opt/homebrew/lib/node_modules/{WRAPPER}")),
                ),
                InstallKind::NpmGlobal,
            ),
            (
                probe(
                    &format!("/usr/local/lib/node_modules/{PLATFORM}"),
                    Some(&format!("/usr/local/lib/node_modules/{WRAPPER}")),
                ),
                InstallKind::NpmGlobal,
            ),
            (
                probe(
                    &format!("/home/me/.local/share/pnpm/global/v11/abc/node_modules/{PLATFORM}"),
                    Some(&format!(
                        "/home/me/.local/share/pnpm/global/v11/abc/node_modules/{WRAPPER}"
                    )),
                ),
                InstallKind::PnpmGlobal,
            ),
            (
                probe(
                    &format!("/home/me/.local/share/pnpm/global/5/node_modules/{PLATFORM}"),
                    Some(&format!(
                        "/home/me/.local/share/pnpm/global/5/node_modules/{WRAPPER}"
                    )),
                ),
                InstallKind::PnpmGlobal,
            ),
            (
                probe(
                    &format!("/home/me/.config/yarn/global/node_modules/{PLATFORM}"),
                    Some(&format!(
                        "/home/me/.config/yarn/global/node_modules/{WRAPPER}"
                    )),
                ),
                InstallKind::YarnGlobal,
            ),
            (
                probe(
                    &format!("/home/me/.bun/install/global/node_modules/{PLATFORM}"),
                    Some(&format!(
                        "/home/me/.bun/install/global/node_modules/{WRAPPER}"
                    )),
                ),
                InstallKind::BunGlobal,
            ),
            (
                probe(
                    &format!("/home/me/app/node_modules/{PLATFORM}"),
                    Some(&format!("/home/me/app/node_modules/{WRAPPER}")),
                ),
                InstallKind::DevDependency,
            ),
            (
                probe(
                    &format!("/home/me/.npm/_npx/0a1b/node_modules/{PLATFORM}"),
                    Some(&format!("/home/me/.npm/_npx/0a1b/node_modules/{WRAPPER}")),
                ),
                InstallKind::Npx,
            ),
            (
                probe(
                    &format!("/home/me/.cache/pnpm/dlx/xyz/node_modules/{PLATFORM}"),
                    None,
                ),
                InstallKind::Npx,
            ),
            // A project dependency resolved into pnpm 11's shared store, with
            // no wrapper path to place it: unknown, never a guessed command.
            (
                probe(
                    &format!(
                        "/home/me/.local/share/pnpm/store/v11/links/@kirchdev/x/1/node_modules/{PLATFORM}"
                    ),
                    None,
                ),
                InstallKind::Unknown,
            ),
        ];
        for (probe, kind) in cases {
            assert_eq!(classify(&probe), kind, "{:?}", probe.binary);
        }
        // A wrapper path that is no wrapper of this package's, or a binary
        // that is no platform package's: origins that disagree.
        let conflict = Probe {
            shim_conflict: true,
            ..probe(
                &format!("/usr/local/lib/node_modules/{PLATFORM}"),
                Some("/usr/local/bin/something-else"),
            )
        };
        assert_eq!(classify(&conflict), InstallKind::Unknown);
        // A project that happens to be called `lib` is no npm prefix.
        let project = Probe {
            lib_project: true,
            ..probe(
                &format!("/home/me/lib/node_modules/{PLATFORM}"),
                Some(&format!("/home/me/lib/node_modules/{WRAPPER}")),
            )
        };
        assert_eq!(classify(&project), InstallKind::DevDependency);
    }

    #[test]
    fn a_dev_build_and_a_vendored_source_build_win_over_paths() {
        let mut linked = probe("/home/me/.cargo/bin/gitignore-sync", None);
        linked.linked = true;
        assert_eq!(classify(&linked), InstallKind::Linked);
        let mut vendored = probe("/home/me/.cargo/bin/gitignore-sync", None);
        vendored.source_build = true;
        assert_eq!(classify(&vendored), InstallKind::Unknown);
        assert_eq!(classify(&Probe::default()), InstallKind::Unknown);
    }

    #[test]
    fn cargo_home_moves_the_cargo_install() {
        let mut p = probe("/opt/cargo/bin/gitignore-sync", None);
        assert_eq!(classify(&p), InstallKind::Curl);
        p.cargo_home = Some("/opt/cargo".into());
        assert_eq!(classify(&p), InstallKind::Cargo);
    }

    fn install(kind: InstallKind, writable: bool) -> Install {
        Install {
            kind,
            path: Some("/usr/local/bin/gitignore-sync".into()),
            binary: Some("/usr/local/bin/gitignore-sync".into()),
            dir: Some("/usr/local/bin".into()),
            writable,
            project_manager: "pnpm",
            wrapper: None,
            manager_bin: None,
        }
    }

    #[test]
    fn never_runs_sudo_and_checks_the_script_first() {
        let key = sh_quote(crate::release::release_key_text());
        let base = "https://github.com/kirchDev/gitignore-sync/releases/download/v0.7.0";
        // A directory no one else can write: whether the real /usr/local/bin
        // is shared depends on the machine (CI runners open it to others).
        let private = tempfile::tempdir().unwrap();
        let mut locked = install(InstallKind::Curl, false);
        locked.dir = Some(private.path().into());
        assert_eq!(
            locked.blocker(),
            Some(format!(
                "{} is not writable for you, and gitignore-sync never runs sudo",
                private.path().display()
            ))
        );
        assert_eq!(
            locked.command(Some("0.7.0")).unwrap(),
            format!(
                "(set -e; d=\"$(mktemp -d)\"; trap 'rm -rf -- \"${{d:?}}\"' EXIT; cd \"${{d:?}}\"\n  curl -fsSLO {base}/install.sh\n  curl -fsSLO {base}/install.sh.sig\n  minisign -V -P {key} -m install.sh -x install.sh.sig | grep -Fq 'tag=v0.7.0 file=install.sh '\n  sh install.sh --dir \"$HOME/.local/bin\" --version 0.7.0)"
            )
        );
        assert!(
            locked.argv(Some("0.7.0")).is_none(),
            "install.sh is only printed"
        );
        let mut open = install(InstallKind::Curl, true);
        open.dir = Some(private.path().into());
        assert_eq!(open.blocker(), None);
        assert!(open.command(Some("0.7.0")).unwrap().ends_with(&format!(
            "--dir {} --version 0.7.0)",
            sh_quote(&private.path().to_string_lossy())
        )));
        assert_eq!(
            open.update_hint("0.7.0").as_deref(),
            Some("gitignore-sync self-update")
        );
        for install in [locked, open] {
            assert!(!install.command(None).unwrap().contains("sudo"));
        }
    }

    #[test]
    fn quotes_every_dynamic_word_for_sh() {
        assert_eq!(sh_quote("/usr/local/bin"), "/usr/local/bin");
        assert_eq!(sh_quote("/home/me/my bin"), "'/home/me/my bin'");
        assert_eq!(sh_quote("/home/o'neil/bin"), r"'/home/o'\''neil/bin'");
        assert_eq!(sh_quote("$(reboot)"), "'$(reboot)'");
        assert_eq!(sh_quote(""), "''");
        let mut odd = install(InstallKind::Curl, true);
        odd.dir = Some("/home/o'neil/my bin".into());
        let command = odd.command(Some("0.7.0")).unwrap();
        assert!(
            command.ends_with(r"--dir '/home/o'\''neil/my bin' --version 0.7.0)"),
            "{command}"
        );
        // What sh makes of it: exactly the directory, one word.
        let last = command.lines().last().unwrap();
        let word = last
            .split(" --dir ")
            .nth(1)
            .unwrap()
            .split(" --version")
            .next()
            .unwrap();
        let out = std::process::Command::new("sh")
            .args(["-c", &format!("printf '%s' {word}")])
            .output()
            .unwrap();
        assert_eq!(String::from_utf8_lossy(&out.stdout), "/home/o'neil/my bin");
    }

    #[test]
    fn names_each_managers_own_command() {
        let at = |kind| install(kind, true).command(Some("0.7.0")).unwrap();
        assert_eq!(
            at(InstallKind::NpmGlobal),
            "npm install -g @kirchdev/gitignore-sync@0.7.0"
        );
        assert_eq!(
            at(InstallKind::PnpmGlobal),
            "pnpm add -g @kirchdev/gitignore-sync@0.7.0"
        );
        assert_eq!(
            at(InstallKind::YarnGlobal),
            "yarn global add @kirchdev/gitignore-sync@0.7.0"
        );
        assert_eq!(
            at(InstallKind::BunGlobal),
            "bun add -g @kirchdev/gitignore-sync@0.7.0"
        );
        assert_eq!(
            at(InstallKind::DevDependency),
            "pnpm add -D @kirchdev/gitignore-sync@0.7.0"
        );
        assert_eq!(
            install(InstallKind::PnpmGlobal, true)
                .command(None)
                .unwrap(),
            "pnpm add -g @kirchdev/gitignore-sync@latest"
        );
        assert_eq!(
            install(InstallKind::PnpmGlobal, true)
                .removal()
                .unwrap()
                .join(" "),
            "pnpm remove -g @kirchdev/gitignore-sync"
        );
        let pinned = install(InstallKind::DevDependency, true);
        assert!(pinned.blocker().is_some());
        assert_eq!(
            pinned.update_hint("0.7.0").as_deref(),
            Some("pnpm add -D @kirchdev/gitignore-sync@0.7.0")
        );
        for kind in [InstallKind::Npx, InstallKind::Linked, InstallKind::Unknown] {
            assert!(install(kind, true).command(None).is_none());
            assert!(install(kind, true).update_hint("0.7.0").is_none());
        }
    }
}
