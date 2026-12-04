//! The GitHub release: which version is the latest, and its archive for this
//! platform — downloaded, checked and unpacked.
//!
//! The only network access the binary has. It happens in `self-update`, and
//! in the background refresh of the update notice; never in a command that
//! works on a `.gitignore`. Every request runs under a timeout, over HTTPS
//! with rustls, and nothing downloaded is used before its SHA-256 matches
//! SHA256SUMS and its minisign signature verifies against the key built into
//! this binary.

use std::io::Read;
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};

/// The release key, as committed in minisign.pub.
const RELEASE_KEY_FILE: &str = include_str!("../minisign.pub");

const API: &str = "https://api.github.com/repos/kirchDev/gitignore-sync";
const DOWNLOADS: &str = "https://github.com/kirchDev/gitignore-sync/releases/download";
/// How long asking for the latest version may take, redirects included.
const LOOKUP_TIMEOUT: Duration = Duration::from_secs(5);
/// How long downloading an archive, its SHA256SUMS and its signature may
/// take together, redirects included.
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(120);

/// The release archive's target triple for this build, if one is shipped.
pub fn target() -> Option<&'static str> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("linux", "x86_64") => Some("x86_64-unknown-linux-musl"),
        ("linux", "aarch64") => Some("aarch64-unknown-linux-musl"),
        ("macos", "x86_64") => Some("x86_64-apple-darwin"),
        ("macos", "aarch64") => Some("aarch64-apple-darwin"),
        _ => None,
    }
}

pub fn archive_name(target: &str) -> String {
    format!("gitignore-sync-{target}.tar.gz")
}

/// The hosts GitHub serves releases from: the API, the release page and the
/// asset storage its downloads redirect to.
const GITHUB_HOSTS: &[&str] = &[
    "api.github.com",
    "github.com",
    "objects.githubusercontent.com",
    "release-assets.githubusercontent.com",
];
/// How many redirects one request may follow.
const MAX_REDIRECTS: usize = 5;
/// The most an API answer, SHA256SUMS or a signature may weigh.
const METADATA_LIMIT: u64 = 1024 * 1024;
/// The most a release archive, and the binary inside it, may weigh.
pub(crate) const ARCHIVE_LIMIT: u64 = 64 * 1024 * 1024;
/// The most the unpacked tar stream may weigh, headers, long names and
/// every other entry included: the binary plus room for the rest.
const UNPACKED_LIMIT: u64 = ARCHIVE_LIMIT + METADATA_LIMIT;

const API_VAR: &str = "GITIGNORE_SYNC_API_URL";
const DOWNLOAD_VAR: &str = "GITIGNORE_SYNC_DOWNLOAD_URL";

/// `GITIGNORE_SYNC_API_URL` / `GITIGNORE_SYNC_DOWNLOAD_URL` point at a mirror
/// (or a test server). Safe to expose: what comes back must still be signed
/// by the release key, and the mirror is held to HTTPS like GitHub.
fn base(var: &str, default: &str) -> String {
    std::env::var(var)
        .ok()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| default.to_owned())
        .trim_end_matches('/')
        .to_owned()
}

/// GitHub's hosts plus those of a configured mirror: the only hosts a
/// request, or a redirect it follows, may reach.
fn allowed_hosts() -> Vec<String> {
    let mut hosts: Vec<String> = GITHUB_HOSTS.iter().map(|h| (*h).to_owned()).collect();
    for var in [API_VAR, DOWNLOAD_VAR] {
        if let Some(host) = std::env::var(var)
            .ok()
            .and_then(|url| url.parse::<ureq::http::Uri>().ok())
            .and_then(|uri| uri.host().map(str::to_owned))
        {
            hosts.push(host);
        }
    }
    hosts
}

/// Plain HTTP is for the test suite's server on this machine, and only in a
/// debug build: a release build speaks HTTPS on every hop.
fn plain_http_allowed(host: &str) -> bool {
    cfg!(debug_assertions) && matches!(host, "127.0.0.1" | "localhost" | "[::1]")
}

/// Whether `url` may be requested: HTTPS (see [`plain_http_allowed`]) to
/// one of `hosts`.
fn check_url(url: &str, hosts: &[String]) -> Result<(), Failure> {
    let uri: ureq::http::Uri = url
        .parse()
        .map_err(|_| Failure::Network(format!("{url} is not a URL")))?;
    let host = uri.host().unwrap_or("");
    match uri.scheme_str() {
        Some("https") => {}
        Some("http") if plain_http_allowed(host) => {}
        _ => {
            return Err(Failure::Network(format!(
                "{url} is not HTTPS, and gitignore-sync downloads over HTTPS only"
            )));
        }
    }
    if !hosts.iter().any(|h| h == host) {
        return Err(Failure::Network(format!(
            "{url} is not a host gitignore-sync downloads from"
        )));
    }
    Ok(())
}

/// Where a redirect from `from` to `location` leads.
fn redirect(from: &str, location: &str) -> String {
    if location.contains("://") {
        return location.to_owned();
    }
    let (scheme, rest) = from.split_once("://").unwrap_or(("https", from));
    if let Some(net) = location.strip_prefix("//") {
        return format!("{scheme}://{net}");
    }
    let authority = rest.split('/').next().unwrap_or(rest);
    if location.starts_with('/') {
        return format!("{scheme}://{authority}{location}");
    }
    let dir = from.rsplit_once('/').map_or(from, |(dir, _)| dir);
    format!("{dir}/{location}")
}

/// Redirects are followed by hand, each hop checked by [`check_url`]. The
/// time limit is set per request, from one deadline ([`get`]).
fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .https_only(!cfg!(debug_assertions))
        .max_redirects(0)
        .http_status_as_error(false)
        .user_agent(format!("gitignore-sync/{}", crate::VERSION))
        .build()
        .into()
}

/// Why a lookup or download failed, worded for a person.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// No answer, a timeout, or an error status.
    Network(String),
    /// The release exists but this file is not on it (yet).
    Missing(String),
    /// The archive does not match SHA256SUMS.
    Checksum,
    /// The signature does not verify against the release key.
    Signature,
    /// Authentic, but signed for another release or file: an old archive
    /// served under a new tag. Holds the comment it was signed with.
    OtherRelease(String),
    /// This build carries no usable release key.
    NoKey(String),
    /// The archive could not be unpacked.
    Archive(String),
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Network(e) => write!(f, "{e}"),
            Self::Missing(file) => write!(
                f,
                "the release has no {file} yet; it may still be being published, try again in a few minutes"
            ),
            Self::Checksum => write!(f, "the download does not match the release's SHA256SUMS"),
            Self::Signature => write!(
                f,
                "the download is not signed by the gitignore-sync release key"
            ),
            Self::OtherRelease(signed) => {
                write!(f, "the download is signed for another release ('{signed}')")
            }
            Self::NoKey(e) => write!(f, "{e}"),
            Self::Archive(e) => write!(f, "the archive could not be unpacked: {e}"),
        }
    }
}

/// `url`'s body, at most `limit` bytes, following up to [`MAX_REDIRECTS`]
/// redirects that each pass [`check_url`] — all before `deadline`: each hop
/// gets only the time that is left, so redirects cannot add up to more.
fn get(
    agent: &ureq::Agent,
    url: &str,
    accept: &str,
    limit: u64,
    deadline: Instant,
) -> Result<Vec<u8>, Failure> {
    get_within(agent, url, accept, limit, deadline, &allowed_hosts())
}

/// [`get`], against the given hosts.
fn get_within(
    agent: &ureq::Agent,
    url: &str,
    accept: &str,
    limit: u64,
    deadline: Instant,
    hosts: &[String],
) -> Result<Vec<u8>, Failure> {
    let mut at = url.to_owned();
    for _ in 0..=MAX_REDIRECTS {
        check_url(&at, hosts)?;
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(Failure::Network(format!("{at} did not answer in time")));
        }
        let request = agent
            .get(&at)
            .header("Accept", accept)
            .config()
            .timeout_global(Some(left))
            .build();
        let mut response = match request.call() {
            Ok(r) => r,
            Err(ureq::Error::Timeout(_)) => {
                return Err(Failure::Network(format!("{at} did not answer in time")));
            }
            Err(e) => return Err(Failure::Network(format!("{at}: {e}"))),
        };
        let status = response.status().as_u16();
        if (300..400).contains(&status) {
            let location = response
                .headers()
                .get("location")
                .and_then(|v| v.to_str().ok())
                .ok_or_else(|| Failure::Network(format!("{at} redirected nowhere")))?;
            at = redirect(&at, location);
            continue;
        }
        return match status {
            200..=299 => response
                .body_mut()
                .with_config()
                .limit(limit)
                .read_to_vec()
                .map_err(|e| Failure::Network(format!("{at}: {e}"))),
            404 => Err(Failure::Missing(
                url.rsplit('/').next().unwrap_or(url).to_owned(),
            )),
            code => Err(Failure::Network(format!("{at} answered {code}"))),
        };
    }
    Err(Failure::Network(format!("{url} redirected too often")))
}

/// The latest release's version, without a `v`: the tag checked as exactly
/// `v` and a release version ([`crate::version::release_version`]), so
/// nothing else the API might answer reaches a URL, a package manager or
/// the cache.
pub fn latest_version() -> Result<String, Failure> {
    let url = format!("{}/releases/latest", base(API_VAR, API));
    let body = get(
        &agent(),
        &url,
        "application/vnd.github+json",
        METADATA_LIMIT,
        Instant::now() + LOOKUP_TIMEOUT,
    )?;
    let json: serde_json::Value = serde_json::from_slice(&body)
        .map_err(|e| Failure::Network(format!("{url} sent no JSON: {e}")))?;
    let tag = json["tag_name"]
        .as_str()
        .ok_or_else(|| Failure::Network(format!("{url} named no tag")))?;
    tag.strip_prefix('v')
        .and_then(crate::version::release_version)
        .map(str::to_owned)
        .ok_or_else(|| {
            Failure::Network(format!(
                "{url} named {}, which is no release tag",
                serde_json::Value::from(tag)
            ))
        })
}

/// The release key as minisign.pub spells it, for commands a user runs.
pub fn release_key_text() -> &'static str {
    RELEASE_KEY_FILE.lines().nth(1).unwrap_or("").trim()
}

/// The release public key: the second line of minisign.pub.
///
/// Debug builds — the test suite — may swap it with
/// `GITIGNORE_SYNC_TEST_PUBKEY`; a release build never reads that variable.
pub fn release_key() -> Result<minisign_verify::PublicKey, Failure> {
    #[cfg(debug_assertions)]
    if let Ok(key) = std::env::var("GITIGNORE_SYNC_TEST_PUBKEY") {
        return minisign_verify::PublicKey::from_base64(&key)
            .map_err(|e| Failure::NoKey(format!("GITIGNORE_SYNC_TEST_PUBKEY: {e}")));
    }
    let line = RELEASE_KEY_FILE.lines().nth(1).unwrap_or("");
    if line.contains("PLACEHOLDER") {
        return Err(Failure::NoKey(
            "this build carries no release key, so it cannot check a download; install the update yourself".into(),
        ));
    }
    minisign_verify::PublicKey::from_base64(line)
        .map_err(|e| Failure::NoKey(format!("the built-in release key is unusable: {e}")))
}

/// The trusted comment the release workflow signs with each file. minisign
/// signs it together with the file, so it binds the bytes to their release
/// tag, their name (which carries the platform) and their digest.
pub fn trusted_comment(tag: &str, file: &str, sha256: &str) -> String {
    format!("gitignore-sync tag={tag} file={file} sha256={sha256}")
}

/// Check `archive` against SHA256SUMS, its minisign signature and the
/// signature's trusted comment, which must name `tag`, `name` and the
/// archive's digest. Pure.
pub fn verify(
    archive: &[u8],
    name: &str,
    tag: &str,
    sums: &str,
    signature: &str,
    key: &minisign_verify::PublicKey,
) -> Result<(), Failure> {
    let digest: String = Sha256::digest(archive)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let listed = sums.lines().find_map(|line| {
        let (hash, file) = line.split_once(char::is_whitespace)?;
        let file = file.trim_start();
        let file = file.strip_prefix('*').unwrap_or(file);
        (file == name).then(|| hash.to_ascii_lowercase())
    });
    if listed.as_deref() != Some(digest.as_str()) {
        return Err(Failure::Checksum);
    }
    let signature =
        minisign_verify::Signature::decode(signature).map_err(|_| Failure::Signature)?;
    key.verify(archive, &signature, false)
        .map_err(|_| Failure::Signature)?;
    let signed = signature.trusted_comment();
    if signed != trusted_comment(tag, name, &digest) {
        return Err(Failure::OtherRelease(signed.to_owned()));
    }
    Ok(())
}

/// The `gitignore-sync` executable inside a release archive.
pub fn unpack(archive: &[u8]) -> Result<Vec<u8>, Failure> {
    // Capped as a whole, not only the entry kept: tar reads a GNU long name
    // or a PAX header into memory before any entry can be looked at.
    let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(archive).take(UNPACKED_LIMIT));
    let entries = tar.entries().map_err(|e| Failure::Archive(e.to_string()))?;
    for entry in entries {
        let mut entry = entry.map_err(|e| Failure::Archive(e.to_string()))?;
        let path = entry
            .path()
            .map_err(|e| Failure::Archive(e.to_string()))?
            .into_owned();
        if path.file_name().is_some_and(|n| n == "gitignore-sync")
            && entry.header().entry_type().is_file()
        {
            let too_big = || {
                Failure::Archive(format!(
                    "gitignore-sync inside is over {ARCHIVE_LIMIT} bytes"
                ))
            };
            if entry
                .header()
                .size()
                .map_err(|e| Failure::Archive(e.to_string()))?
                > ARCHIVE_LIMIT
            {
                return Err(too_big());
            }
            // The header's size is the archive's word; what is read is capped
            // on its own.
            let mut bytes = Vec::new();
            entry
                .by_ref()
                .take(ARCHIVE_LIMIT + 1)
                .read_to_end(&mut bytes)
                .map_err(|e| Failure::Archive(e.to_string()))?;
            if bytes.len() as u64 > ARCHIVE_LIMIT {
                return Err(too_big());
            }
            return Ok(bytes);
        }
    }
    Err(Failure::Archive("no gitignore-sync inside".into()))
}

/// A release archive and what vouches for it, not yet checked.
pub struct Fetched {
    pub name: String,
    pub archive: Vec<u8>,
    pub sums: String,
    pub signature: String,
}

/// Download `version`'s archive for `target`, with SHA256SUMS and the
/// archive's signature. Checks nothing: see [`verify`].
pub fn fetch(version: &str, target: &str) -> Result<Fetched, Failure> {
    let name = archive_name(target);
    let base = format!("{}/v{version}", base(DOWNLOAD_VAR, DOWNLOADS));
    let agent = agent();
    let deadline = Instant::now() + DOWNLOAD_TIMEOUT;
    let archive = get(
        &agent,
        &format!("{base}/{name}"),
        "application/octet-stream",
        ARCHIVE_LIMIT,
        deadline,
    )?;
    let sums = get(
        &agent,
        &format!("{base}/SHA256SUMS"),
        "text/plain",
        METADATA_LIMIT,
        deadline,
    )?;
    let signature = get(
        &agent,
        &format!("{base}/{name}.sig"),
        "text/plain",
        METADATA_LIMIT,
        deadline,
    )?;
    Ok(Fetched {
        name,
        archive,
        sums: String::from_utf8_lossy(&sums).into_owned(),
        signature: String::from_utf8_lossy(&signature).into_owned(),
    })
}

/// A new binary, prepared in a private directory beside the one it will
/// replace. Dropping it removes what it created, and nothing else.
pub struct Staged {
    dir: std::path::PathBuf,
    file: std::path::PathBuf,
    /// What the binary replaces, as the checked path names it.
    target: std::path::PathBuf,
}

impl Staged {
    /// The prepared executable, to run once before [`Staged::commit`].
    pub fn path(&self) -> &std::path::Path {
        &self.file
    }

    /// The target, as the checked directory names it: what [`Staged::commit`]
    /// renames over.
    pub fn target(&self) -> &std::path::Path {
        &self.target
    }

    /// Rename the prepared binary over the target, atomically.
    pub fn commit(self) -> std::io::Result<()> {
        crate::interrupt::replacing(|| std::fs::rename(&self.file, &self.target))
        // Drop removes the then empty directory.
    }
}

impl Drop for Staged {
    fn drop(&mut self) {
        crate::interrupt::untrack(&self.dir, || {
            let _ = std::fs::remove_file(&self.file);
            let _ = std::fs::remove_dir(&self.dir);
        });
    }
}

/// Why a binary could not be staged.
#[derive(Debug)]
pub enum StageError {
    /// Other users may write the directory or one of its ancestors
    /// ([`crate::install::exposed`]): whatever lands there could be swapped
    /// before or after it runs.
    Shared(std::path::PathBuf),
    Io(std::io::Error),
}

impl std::fmt::Display for StageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Shared(dir) => write!(
                f,
                "{} can be written by other users; install into a directory only you can write to",
                dir.display()
            ),
            Self::Io(e) => write!(f, "{e}"),
        }
    }
}

impl From<std::io::Error> for StageError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

/// Write `bytes` as the executable that will replace `target`, in a
/// directory only this user can enter, created beside `target` so the final
/// rename stays on one file system. Both the directory and the file are
/// created exclusively — an entry that is already there, a symlink
/// included, is never reused — and the file's mode is set on the open file,
/// not by name: the mode `target` has now, or 0755 under the umask for a new
/// install. A directory others could write through is refused, and every
/// later step goes through the checked path ([`crate::install::private_dir`]),
/// not through links in the one given.
#[cfg(unix)]
pub fn stage(target: &std::path::Path, bytes: &[u8]) -> Result<Staged, StageError> {
    use std::io::Write;
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
    let parent = target.parent().unwrap_or(std::path::Path::new("."));
    std::fs::metadata(parent)?;
    let parent = crate::install::private_dir(parent).map_err(StageError::Shared)?;
    let target = parent.join(target.file_name().unwrap_or_default());
    let target = target.as_path();
    let parent = parent.as_path();
    // The mode a replaced binary had: its permission bits, never setuid,
    // setgid or sticky.
    let keep = std::fs::symlink_metadata(target)
        .ok()
        .filter(std::fs::Metadata::is_file)
        .map(|m| m.permissions().mode() & 0o777);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.subsec_nanos());
    let mut dir = None;
    for attempt in 0..16 {
        let candidate = parent.join(format!(
            ".gitignore-sync-update.{}.{nanos}.{attempt}",
            std::process::id()
        ));
        match crate::interrupt::track(&candidate, || {
            std::fs::DirBuilder::new().mode(0o700).create(&candidate)
        }) {
            Ok(()) => {
                dir = Some(candidate);
                break;
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e.into()),
        }
    }
    let dir = dir.ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::AlreadyExists,
            "no free name for a staging directory",
        )
    })?;
    let staged = Staged {
        file: dir.join("gitignore-sync"),
        dir,
        target: target.to_path_buf(),
    };
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o755)
        .open(&staged.file)?;
    file.write_all(bytes)?;
    if let Some(mode) = keep {
        file.set_permissions(std::fs::Permissions::from_mode(mode))?;
    }
    file.sync_all()?;
    Ok(staged)
}

/// No release binary exists outside Unix, so there is nothing to stage.
#[cfg(not(unix))]
pub fn stage(_target: &std::path::Path, _bytes: &[u8]) -> Result<Staged, StageError> {
    Err(StageError::Io(std::io::ErrorKind::Unsupported.into()))
}

/// `1.0 MB`, the way a download is announced.
pub fn megabytes(bytes: usize) -> String {
    format!("{:.1} MB", bytes as f64 / 1_000_000.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs under `cargo test --release` only: there the test key variable
    /// must change nothing (binaries.yml also checks the built binary never
    /// names it). The variable is set for a child run of this test binary,
    /// never in this process, where other tests read the environment.
    #[test]
    #[cfg(not(debug_assertions))]
    fn a_release_build_ignores_the_test_key() {
        let test_key = minisign::KeyPair::generate_unencrypted_keypair().unwrap();
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "release::tests::the_built_in_key_wins_over_the_test_key",
                "--ignored",
                "--test-threads=1",
            ])
            .env("GITIGNORE_SYNC_TEST_PUBKEY", test_key.pk.to_base64())
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&out.stdout);
        assert!(out.status.success(), "{text}");
        assert!(text.contains("1 passed"), "{text}");
    }

    /// The child half of [`a_release_build_ignores_the_test_key`].
    #[test]
    #[ignore = "run by a_release_build_ignores_the_test_key, with the variable set"]
    #[cfg(not(debug_assertions))]
    fn the_built_in_key_wins_over_the_test_key() {
        assert!(std::env::var_os("GITIGNORE_SYNC_TEST_PUBKEY").is_some());
        let built_in = release_key_text();
        match release_key() {
            Ok(key) => assert_eq!(
                Some(key),
                minisign_verify::PublicKey::from_base64(built_in).ok()
            ),
            Err(Failure::NoKey(_)) => assert!(built_in.contains("PLACEHOLDER")),
            Err(e) => panic!("{e}"),
        }
    }

    #[test]
    fn requests_only_https_to_github_or_the_mirror() {
        let hosts: Vec<String> = GITHUB_HOSTS
            .iter()
            .map(|h| (*h).to_owned())
            .chain(["mirror.example".to_owned(), "127.0.0.1".to_owned()])
            .collect();
        for ok in [
            "https://api.github.com/repos/kirchDev/gitignore-sync/releases/latest",
            "https://github.com/kirchDev/gitignore-sync/releases/download/v1.0.0/x",
            "https://release-assets.githubusercontent.com/x?sig=1",
            "https://mirror.example/v1.0.0/x",
        ] {
            assert_eq!(check_url(ok, &hosts), Ok(()), "{ok}");
        }
        // Plain HTTP to loopback is for the test server: debug builds only.
        let local = "http://127.0.0.1:8080/dl/x";
        assert_eq!(
            check_url(local, &hosts).is_ok(),
            cfg!(debug_assertions),
            "{local}"
        );
        for bad in [
            "http://github.com/x",
            "http://mirror.example/x",
            "https://evil.example/x",
            "https://github.com.evil.example/x",
            "ftp://github.com/x",
            "file:///etc/passwd",
            "not a url",
        ] {
            assert!(check_url(bad, &hosts).is_err(), "{bad}");
        }
    }

    /// Five slow redirects must not each get the whole budget.
    #[test]
    #[cfg(debug_assertions)]
    fn redirects_share_one_deadline() {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { return };
                std::thread::spawn(move || {
                    let mut buf = [0u8; 1024];
                    let _ = stream.read(&mut buf);
                    std::thread::sleep(Duration::from_millis(400));
                    let _ = stream.write_all(
                        b"HTTP/1.1 302 Found\r\nLocation: /again\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                    );
                });
            }
        });
        let started = Instant::now();
        let result = get_within(
            &agent(),
            &format!("http://127.0.0.1:{port}/start"),
            "text/plain",
            METADATA_LIMIT,
            started + Duration::from_millis(1000),
            &["127.0.0.1".to_owned()],
        );
        let took = started.elapsed();
        match result {
            Err(Failure::Network(e)) => assert!(e.contains("in time"), "{e}"),
            other => panic!("{other:?}"),
        }
        // It did follow redirects until the deadline, and stopped there:
        // six hops at 400 ms each would take 2.4 s.
        assert!(took >= Duration::from_millis(900), "{took:?}");
        assert!(took < Duration::from_millis(1800), "{took:?}");
    }

    #[test]
    fn resolves_redirects_like_a_browser() {
        let from = "https://github.com/o/r/releases/download/v1/a.tar.gz";
        assert_eq!(redirect(from, "https://x.example/y"), "https://x.example/y");
        assert_eq!(redirect(from, "//x.example/y"), "https://x.example/y");
        assert_eq!(redirect(from, "/y"), "https://github.com/y");
        assert_eq!(
            redirect(from, "b.tar.gz"),
            "https://github.com/o/r/releases/download/v1/b.tar.gz"
        );
    }

    #[test]
    #[cfg(unix)]
    fn stages_privately_and_cleans_up_only_its_own() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let target = tmp.path().join("gitignore-sync");
        std::fs::write(&target, "old").unwrap();
        std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o4710)).unwrap();
        let other = tmp.path().join("someone-elses");
        std::fs::write(&other, "keep").unwrap();

        let staged = stage(&target, b"new").unwrap();
        let dir = staged.path().parent().unwrap().to_path_buf();
        // Staged beside the target as the checked path, links resolved
        // (macOS: /var is a link to /private/var).
        let checked = std::fs::canonicalize(tmp.path()).unwrap();
        assert_eq!(dir.parent(), Some(checked.as_path()));
        let mode =
            |p: &std::path::Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o7777;
        assert_eq!(mode(&dir), 0o700);
        // The old mode, without setuid.
        assert_eq!(mode(staged.path()), 0o710);
        drop(staged);
        assert!(!dir.exists());
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "old");
        assert_eq!(std::fs::read_to_string(&other).unwrap(), "keep");

        let staged = stage(&target, b"new").unwrap();
        staged.commit().unwrap();
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "new");
        assert_eq!(mode(&target), 0o710);
        let left: Vec<_> = std::fs::read_dir(tmp.path()).unwrap().collect();
        assert_eq!(left.len(), 2, "the staging directory is gone");
    }

    #[test]
    #[cfg(unix)]
    fn refuses_a_directory_every_user_may_write() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        std::fs::set_permissions(tmp.path(), std::fs::Permissions::from_mode(0o1777)).unwrap();
        let target = tmp.path().join("gitignore-sync");
        assert!(matches!(stage(&target, b"x"), Err(StageError::Shared(_))));
        assert_eq!(std::fs::read_dir(tmp.path()).unwrap().count(), 0);
    }

    #[test]
    #[cfg(unix)]
    fn refuses_a_directory_below_one_others_may_write() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let bin = tmp.path().join("bin");
        std::fs::create_dir(&bin).unwrap();
        std::fs::set_permissions(tmp.path(), std::fs::Permissions::from_mode(0o777)).unwrap();
        let target = bin.join("gitignore-sync");
        match stage(&target, b"x") {
            Err(StageError::Shared(open)) => {
                assert_eq!(open, std::fs::canonicalize(tmp.path()).unwrap());
            }
            Err(other) => panic!("{other}"),
            Ok(_) => panic!("staged below an open directory"),
        }
        assert_eq!(std::fs::read_dir(&bin).unwrap().count(), 0);
        // With the sticky bit, others may not rename what is not theirs.
        std::fs::set_permissions(tmp.path(), std::fs::Permissions::from_mode(0o1777)).unwrap();
        assert!(stage(&target, b"x").is_ok());
    }

    /// Staged through a link, the binary lands where the checked path
    /// leads, whatever the link points at by the time it is committed.
    #[test]
    #[cfg(unix)]
    fn stages_and_commits_through_the_checked_path() {
        let tmp = tempfile::tempdir().unwrap();
        let real = tmp.path().join("real");
        let other = tmp.path().join("other");
        std::fs::create_dir(&real).unwrap();
        std::fs::create_dir(&other).unwrap();
        let link = tmp.path().join("link");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let staged = stage(&link.join("gitignore-sync"), b"new").unwrap();
        let expected = real.canonicalize().unwrap().join("gitignore-sync");
        assert_eq!(staged.target(), expected);
        // Redirected meanwhile: the commit still goes where it was checked.
        std::fs::remove_file(&link).unwrap();
        std::os::unix::fs::symlink(&other, &link).unwrap();
        staged.commit().unwrap();
        assert_eq!(std::fs::read(&expected).unwrap(), b"new");
        assert_eq!(std::fs::read_dir(&other).unwrap().count(), 0);
    }

    #[test]
    fn unpacks_no_binary_over_the_limit() {
        let mut builder = tar::Builder::new(flate2::write::GzEncoder::new(
            Vec::new(),
            flate2::Compression::fast(),
        ));
        let mut header = tar::Header::new_gnu();
        header.set_size(ARCHIVE_LIMIT + 1);
        header.set_mode(0o755);
        header.set_cksum();
        builder
            .append_data(
                &mut header,
                "gitignore-sync",
                std::io::repeat(0).take(ARCHIVE_LIMIT + 1),
            )
            .unwrap();
        let archive = builder.into_inner().unwrap().finish().unwrap();
        assert!(matches!(unpack(&archive), Err(Failure::Archive(e)) if e.contains("over")));
    }

    /// Whatever comes before the binary counts too: a stream that unpacks
    /// past the limit ends there.
    #[test]
    fn unpacks_no_stream_over_the_limit() {
        let mut builder = tar::Builder::new(flate2::write::GzEncoder::new(
            Vec::new(),
            flate2::Compression::fast(),
        ));
        let mut header = tar::Header::new_gnu();
        header.set_size(UNPACKED_LIMIT);
        header.set_mode(0o644);
        header.set_cksum();
        builder
            .append_data(
                &mut header,
                "padding",
                std::io::repeat(0).take(UNPACKED_LIMIT),
            )
            .unwrap();
        let mut header = tar::Header::new_gnu();
        header.set_size(3);
        header.set_mode(0o755);
        header.set_cksum();
        builder
            .append_data(&mut header, "gitignore-sync", &b"exe"[..])
            .unwrap();
        let archive = builder.into_inner().unwrap().finish().unwrap();
        assert!(matches!(unpack(&archive), Err(Failure::Archive(_))));
    }

    fn tar_gz(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut builder = tar::Builder::new(flate2::write::GzEncoder::new(
            Vec::new(),
            flate2::Compression::fast(),
        ));
        for (name, bytes) in entries {
            let mut header = tar::Header::new_gnu();
            header.set_size(bytes.len() as u64);
            header.set_mode(0o755);
            header.set_cksum();
            builder.append_data(&mut header, name, *bytes).unwrap();
        }
        builder.into_inner().unwrap().finish().unwrap()
    }

    fn hex(bytes: &[u8]) -> String {
        Sha256::digest(bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    /// Signed the way the release workflow signs: the trusted comment names
    /// `tag`, `file` and the digest.
    fn signed(bytes: &[u8], tag: &str, file: &str) -> (minisign_verify::PublicKey, String) {
        let pair = minisign::KeyPair::generate_unencrypted_keypair().unwrap();
        let comment = trusted_comment(tag, file, &hex(bytes));
        let signature = minisign::sign(None, &pair.sk, bytes, Some(&comment), None).unwrap();
        let key = minisign_verify::PublicKey::from_base64(&pair.pk.to_base64()).unwrap();
        (key, signature.into_string())
    }

    fn sums(bytes: &[u8], name: &str) -> String {
        format!("{}  {name}\n", hex(bytes))
    }

    const NAME: &str = "gitignore-sync-x86_64-unknown-linux-musl.tar.gz";

    #[test]
    fn accepts_only_a_matching_checksum_and_signature() {
        let archive = tar_gz(&[("gitignore-sync", b"binary")]);
        let (key, signature) = signed(&archive, "v0.7.0", NAME);
        let good_sums = sums(&archive, NAME);
        let check = |archive: &[u8], name: &str, sums: &str, signature: &str, key| {
            verify(archive, name, "v0.7.0", sums, signature, key)
        };
        assert_eq!(check(&archive, NAME, &good_sums, &signature, &key), Ok(()));

        let mut tampered = archive.clone();
        *tampered.last_mut().unwrap() ^= 1;
        assert_eq!(
            check(&tampered, NAME, &good_sums, &signature, &key),
            Err(Failure::Checksum)
        );
        // Archive and SHA256SUMS swapped together: only the signature notices.
        assert_eq!(
            check(&tampered, NAME, &sums(&tampered, NAME), &signature, &key),
            Err(Failure::Signature)
        );
        let (other_key, _) = signed(b"other", "v0.7.0", NAME);
        assert_eq!(
            check(&archive, NAME, &good_sums, &signature, &other_key),
            Err(Failure::Signature)
        );
        assert_eq!(
            check(&archive, "other.tar.gz", &good_sums, &signature, &key),
            Err(Failure::Checksum)
        );
        assert_eq!(
            check(&archive, NAME, &good_sums, "garbage", &key),
            Err(Failure::Signature)
        );
    }

    #[test]
    fn refuses_an_authentic_archive_of_another_release_or_platform() {
        let archive = tar_gz(&[("gitignore-sync", b"old binary")]);
        let good_sums = sums(&archive, NAME);
        // The 0.6.0 archive, its signature and checksum, served as 0.7.0.
        let (key, old) = signed(&archive, "v0.6.0", NAME);
        assert_eq!(
            verify(&archive, NAME, "v0.7.0", &good_sums, &old, &key),
            Err(Failure::OtherRelease(trusted_comment(
                "v0.6.0",
                NAME,
                &hex(&archive)
            )))
        );
        // Another platform's archive under this platform's name.
        let other = "gitignore-sync-aarch64-apple-darwin.tar.gz";
        let (key, signature) = signed(&archive, "v0.7.0", other);
        assert!(matches!(
            verify(&archive, NAME, "v0.7.0", &good_sums, &signature, &key),
            Err(Failure::OtherRelease(_))
        ));
        // A comment that is not ours at all, as plain minisign writes it.
        let pair = minisign::KeyPair::generate_unencrypted_keypair().unwrap();
        let plain = minisign::sign(None, &pair.sk, archive.as_slice(), None, None)
            .unwrap()
            .into_string();
        let key = minisign_verify::PublicKey::from_base64(&pair.pk.to_base64()).unwrap();
        assert!(matches!(
            verify(&archive, NAME, "v0.7.0", &good_sums, &plain, &key),
            Err(Failure::OtherRelease(_))
        ));
    }

    #[test]
    fn unpacks_the_executable_wherever_it_sits() {
        let archive = tar_gz(&[("README.md", b"read me"), ("dir/gitignore-sync", b"exe")]);
        assert_eq!(unpack(&archive).unwrap(), b"exe");
        let empty = tar_gz(&[("README.md", b"read me")]);
        assert!(matches!(unpack(&empty), Err(Failure::Archive(_))));
        assert!(matches!(unpack(b"not gzip"), Err(Failure::Archive(_))));
    }

    #[test]
    fn the_committed_key_is_read_or_refused() {
        let line = RELEASE_KEY_FILE.lines().nth(1).unwrap_or("");
        if line.contains("PLACEHOLDER") {
            // Only a debug build reads the test variable instead.
            if cfg!(debug_assertions) {
                assert!(std::env::var_os("GITIGNORE_SYNC_TEST_PUBKEY").is_none());
            }
            assert!(matches!(release_key(), Err(Failure::NoKey(_))));
        } else {
            assert!(minisign_verify::PublicKey::from_base64(line).is_ok());
        }
    }
}
