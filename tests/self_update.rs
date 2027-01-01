//! `self-update` end to end, against a release served from 127.0.0.1 and
//! signed with a key made for the test. Never the real network.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::{Arc, Mutex};

use gitignore_sync::VERSION;
use sha2::{Digest, Sha256};

type Routes = Arc<Mutex<HashMap<String, (u16, Vec<u8>)>>>;
/// Run once when their path is first asked for, before the answer.
type Hooks = Arc<Mutex<HashMap<String, Box<dyn FnOnce() + Send>>>>;

/// A minimal HTTP/1.1 server: one response per connection, then close.
fn serve(routes: Routes, hooks: Hooks) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut request = String::new();
            if reader.read_line(&mut request).is_err() {
                continue;
            }
            loop {
                let mut header = String::new();
                if reader.read_line(&mut header).unwrap_or(0) == 0 || header == "\r\n" {
                    break;
                }
            }
            let path = request.split_whitespace().nth(1).unwrap_or("/").to_owned();
            let hook = hooks.lock().unwrap().remove(&path);
            if let Some(hook) = hook {
                hook();
            }
            let (status, body) = routes
                .lock()
                .unwrap()
                .get(&path)
                .cloned()
                .unwrap_or((404, b"not found".to_vec()));
            // A redirect's body is where it leads.
            if (300..400).contains(&status) {
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status} X\r\nLocation: {}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                    String::from_utf8_lossy(&body)
                );
                continue;
            }
            let _ = write!(
                stream,
                "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(&body);
        }
    });
    address
}

fn tar_gz(name: &str, bytes: &[u8]) -> Vec<u8> {
    let mut builder = tar::Builder::new(flate2::write::GzEncoder::new(
        Vec::new(),
        flate2::Compression::fast(),
    ));
    let mut header = tar::Header::new_gnu();
    header.set_size(bytes.len() as u64);
    header.set_mode(0o755);
    header.set_cksum();
    builder.append_data(&mut header, name, bytes).unwrap();
    builder.into_inner().unwrap().finish().unwrap()
}

fn hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// What a release looks like on the server.
struct Release {
    latest: String,
    signer: Option<minisign::KeyPair>,
    break_checksum: bool,
    without_archive: bool,
    /// The tag the signature names, when it is not the release's own: an
    /// older archive replayed under a newer tag.
    signed_as: Option<String>,
    /// What the API names as the latest tag, when it is not `v{latest}`.
    tag_name: Option<String>,
    /// The file the signature names, when it is not the archive's own: a
    /// genuine archive of another platform.
    signed_file: Option<String>,
    /// The archive's executable, when it is not [`TARGET_SCRIPT`].
    script: Option<String>,
}

impl Release {
    fn of(latest: &str) -> Self {
        Self {
            latest: latest.into(),
            signer: None,
            break_checksum: false,
            without_archive: false,
            signed_as: None,
            tag_name: None,
            signed_file: None,
            script: None,
        }
    }
}

/// A sandbox: a home, a cache, a PATH of fakes, a server, a key.
struct Sandbox {
    _tmp: tempfile::TempDir,
    root: PathBuf,
    server: String,
    key: minisign::KeyPair,
    fakebin: PathBuf,
    routes: Routes,
    hooks: Hooks,
}

/// The release's binary: prints its version, and leaves a mark in $HOME
/// when it ran, so a test can tell whether the probe run happened.
const TARGET_SCRIPT: &str = "#!/bin/sh\n: > \"$HOME/probe-ran\"\necho {VERSION}\n";

impl Sandbox {
    fn new(release: Release) -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let key = minisign::KeyPair::generate_unencrypted_keypair().unwrap();
        let routes: Routes = Arc::default();
        let hooks: Hooks = Arc::default();
        let server = serve(routes.clone(), hooks.clone());
        {
            let mut routes = routes.lock().unwrap();
            routes.insert(
                "/api/releases/latest".into(),
                (
                    200,
                    serde_json::json!({
                        "tag_name": release
                            .tag_name
                            .clone()
                            .unwrap_or_else(|| format!("v{}", release.latest))
                    })
                    .to_string()
                    .into_bytes(),
                ),
            );
            let target = gitignore_sync::release::target().unwrap();
            let name = format!("gitignore-sync-{target}.tar.gz");
            let script = release
                .script
                .clone()
                .unwrap_or_else(|| TARGET_SCRIPT.replace("{VERSION}", &release.latest));
            let archive = tar_gz("gitignore-sync", script.as_bytes());
            let signer = release.signer.as_ref().unwrap_or(&key);
            let tag = release
                .signed_as
                .clone()
                .unwrap_or_else(|| format!("v{}", release.latest));
            let signed_file = release.signed_file.clone().unwrap_or_else(|| name.clone());
            let comment =
                gitignore_sync::release::trusted_comment(&tag, &signed_file, &hex(&archive));
            let signature =
                minisign::sign(None, &signer.sk, archive.as_slice(), Some(&comment), None)
                    .unwrap()
                    .into_string();
            let digest = if release.break_checksum {
                "0".repeat(64)
            } else {
                hex(&archive)
            };
            let base = format!("/dl/v{}", release.latest);
            if !release.without_archive {
                routes.insert(format!("{base}/{name}"), (200, archive));
            }
            routes.insert(
                format!("{base}/SHA256SUMS"),
                (200, format!("{digest}  {name}\n").into_bytes()),
            );
            routes.insert(format!("{base}/{name}.sig"), (200, signature.into_bytes()));
        }
        let fakebin = root.join("fakebin");
        std::fs::create_dir_all(&fakebin).unwrap();
        std::fs::create_dir_all(root.join("home")).unwrap();
        Self {
            _tmp: tmp,
            root,
            server,
            key,
            fakebin,
            routes,
            hooks,
        }
    }

    /// The test binary, copied to `rel` below the sandbox.
    fn place(&self, rel: &str) -> PathBuf {
        let path = self.root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        copy_executable(Path::new(env!("CARGO_BIN_EXE_gitignore-sync")), &path);
        path
    }

    /// A fake command on the PATH that records its arguments. As a package
    /// manager it answers `root -g` / `global dir` with what [`Self::manages`]
    /// set, and nothing before that.
    fn fake(&self, name: &str) -> PathBuf {
        let log = self.root.join(format!("{name}.log"));
        let root = self.root.join(format!("{name}.root"));
        let path = self.fakebin.join(name);
        std::fs::write(
            &path,
            format!(
                "#!/bin/sh\ncase \"$*\" in\n  'root -g'|'global dir') cat '{}' 2> /dev/null; exit ;;\nesac\necho \"$@\" >> '{}'\n",
                root.display(),
                log.display()
            ),
        )
        .unwrap();
        make_executable(&path);
        log
    }

    /// Make the fake `manager` answer that it manages `dir`.
    fn manages(&self, manager: &str, dir: &Path) {
        std::fs::write(
            self.root.join(format!("{manager}.root")),
            format!("{}\n", dir.display()),
        )
        .unwrap();
    }

    /// The npm wrapper at `rel`, as an existing file.
    fn wrapper(&self, rel: &str) -> PathBuf {
        let path = self.root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "// the npm wrapper\n").unwrap();
        path
    }

    fn command(&self, binary: &Path) -> Command {
        let mut cmd = Command::new(binary);
        cmd.env_clear()
            .env("PATH", format!("{}:/usr/bin:/bin", self.fakebin.display()))
            .env("HOME", self.root.join("home"))
            .env("XDG_CACHE_HOME", self.root.join("cache"))
            .env("CARGO_HOME", self.root.join("cargo"))
            .env("NO_COLOR", "1")
            .env("GITIGNORE_SYNC_NO_UPDATE_CHECK", "1")
            .env("GITIGNORE_SYNC_API_URL", format!("{}/api", self.server))
            .env("GITIGNORE_SYNC_DOWNLOAD_URL", format!("{}/dl", self.server))
            .env("GITIGNORE_SYNC_TEST_PUBKEY", self.key.pk.to_base64())
            .current_dir(&self.root);
        cmd
    }
}

/// Copy a file that will be run, in a process of its own. Written from here,
/// its write handle could be inherited by a command a parallel test starts at
/// that moment, and running the copy then fails with "text file busy" — also
/// inside a shell or the binary itself, where [`run`] cannot retry.
fn copy_executable(from: &Path, to: &Path) {
    let status = Command::new("cp").arg(from).arg(to).status().unwrap();
    assert!(status.success(), "cp to {}", to.display());
}

/// Make the script just written to `path` executable, as a fresh copy
/// ([`copy_executable`]): the file this process wrote is never the one run.
fn make_executable(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let mut written = path.as_os_str().to_owned();
    written.push(".written");
    let written = PathBuf::from(written);
    std::fs::rename(path, &written).unwrap();
    copy_executable(&written, path);
    std::fs::remove_file(&written).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// Start `cmd` without waiting, retrying while the freshly copied binary
/// is still busy, as [`run`] does.
fn spawn(cmd: &mut Command) -> std::process::Child {
    for _ in 0..50 {
        match cmd.spawn() {
            Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy => {
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            other => return other.unwrap(),
        }
    }
    panic!("the binary stayed busy");
}

/// Run, retrying while a freshly copied binary is still "text file busy".
fn run(cmd: &mut Command) -> Output {
    for _ in 0..50 {
        match cmd.output() {
            Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy => {
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            other => return other.unwrap(),
        }
    }
    panic!("the binary stayed busy");
}

fn out(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}
fn err(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

const CURL: &str = "home/.local/bin/gitignore-sync";

#[test]
fn check_reports_a_newer_release_with_exit_1() {
    let sb = Sandbox::new(Release::of("9.9.9"));
    let bin = sb.place(CURL);
    let o = run(sb.command(&bin).args(["self-update", "--check"]));
    assert_eq!(o.status.code(), Some(1), "{}", err(&o));
    assert_eq!(
        out(&o),
        format!(
            "ℹ gitignore-sync 9.9.9 is available (you have {VERSION})\n  installed via  curl (~/.local/bin/gitignore-sync)\n  update with    gitignore-sync self-update\n"
        )
    );
    // The lookup is cached for the update notice.
    let cache =
        std::fs::read_to_string(sb.root.join("cache/gitignore-sync/update-check.json")).unwrap();
    assert!(cache.contains("\"latest\":\"9.9.9\""), "{cache}");
}

#[test]
fn check_on_the_latest_version_exits_0() {
    let sb = Sandbox::new(Release::of(VERSION));
    let bin = sb.place(CURL);
    let o = run(sb.command(&bin).args(["self-update", "--check"]));
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    assert_eq!(
        out(&o),
        format!("✔ gitignore-sync {VERSION} is the latest version.\n")
    );
}

#[test]
fn json_says_what_check_says() {
    let sb = Sandbox::new(Release::of("9.9.9"));
    let bin = sb.place(CURL);
    let o = run(sb.command(&bin).args(["self-update", "--json"]));
    assert_eq!(o.status.code(), Some(1));
    let json: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    let v1 =
        run(sb
            .command(&bin)
            .args(["self-update", "--json", "--output-schema=v1", "--no-input"]));
    assert_eq!(v1.status.code(), Some(1));
    let envelope: serde_json::Value = serde_json::from_slice(&v1.stdout).unwrap();
    assert_eq!(envelope["ok"], true);
    assert_eq!(envelope["data"], json);
    assert_eq!(json["current"], VERSION);
    assert_eq!(json["latest"], "9.9.9");
    assert_eq!(json["outdated"], true);
    assert_eq!(json["install"]["kind"], "curl");
    assert_eq!(json["install"]["path"], bin.to_str().unwrap());
    assert_eq!(json["blocker"], serde_json::Value::Null);
    assert!(
        json["command"]
            .as_str()
            .unwrap()
            .ends_with("--version 9.9.9)")
    );
}

#[test]
fn replaces_itself_after_checking_checksum_and_signature() {
    let sb = Sandbox::new(Release::of("9.9.9"));
    let bin = sb.place(CURL);
    let o = run(sb.command(&bin).args(["self-update", "--yes"]));
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    let stdout = out(&o);
    assert!(stdout.contains("  download  gitignore-sync-"), "{stdout}");
    assert!(
        stdout.contains("  verify    sha256 ok, signature ok (minisign, key built in)\n"),
        "{stdout}"
    );
    assert!(stdout.ends_with("✔ Updated to 9.9.9.\n"), "{stdout}");
    let after = run(sb.command(&bin).arg("--version"));
    assert_eq!(out(&after), "9.9.9\n");
    // Nothing staged is left beside it.
    let left: Vec<_> = std::fs::read_dir(bin.parent().unwrap())
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(left, ["gitignore-sync"]);
}

fn assert_untouched(bin: &Path) {
    let original = std::fs::read(env!("CARGO_BIN_EXE_gitignore-sync")).unwrap();
    assert!(
        std::fs::read(bin).unwrap() == original,
        "the binary changed"
    );
}

#[test]
fn a_foreign_signature_replaces_nothing() {
    let mut release = Release::of("9.9.9");
    release.signer = Some(minisign::KeyPair::generate_unencrypted_keypair().unwrap());
    let sb = Sandbox::new(release);
    let bin = sb.place(CURL);
    let o = run(sb.command(&bin).args(["self-update", "--yes"]));
    assert_eq!(o.status.code(), Some(1));
    assert!(
        out(&o).contains("  verify    sha256 ok, signature MISMATCH\n"),
        "{}",
        out(&o)
    );
    assert_eq!(
        err(&o),
        "✖ The download is not signed by the gitignore-sync release key. Nothing was replaced.\n  If this keeps happening, please report it: https://github.com/kirchDev/gitignore-sync/security\n"
    );
    assert_untouched(&bin);
}

#[test]
fn an_older_release_replayed_under_the_new_tag_replaces_nothing() {
    let mut release = Release::of("9.9.9");
    release.signed_as = Some("v9.9.8".into());
    let sb = Sandbox::new(release);
    let bin = sb.place(CURL);
    let o = run(sb.command(&bin).args(["self-update", "--yes"]));
    assert_eq!(o.status.code(), Some(1));
    assert!(
        out(&o).contains("  verify    sha256 ok, signature ok, release MISMATCH\n"),
        "{}",
        out(&o)
    );
    assert!(
        err(&o).starts_with("✖ The download is signed for another release ('gitignore-sync tag=v9.9.8 file=gitignore-sync-"),
        "{}",
        err(&o)
    );
    assert_untouched(&bin);
}

#[test]
fn a_broken_checksum_replaces_nothing() {
    let mut release = Release::of("9.9.9");
    release.break_checksum = true;
    let sb = Sandbox::new(release);
    let bin = sb.place(CURL);
    let o = run(sb.command(&bin).args(["self-update", "--yes"]));
    assert_eq!(o.status.code(), Some(1));
    assert!(
        out(&o).contains("  verify    sha256 MISMATCH\n"),
        "{}",
        out(&o)
    );
    assert!(
        err(&o).starts_with(
            "✖ The download does not match the release's SHA256SUMS. Nothing was replaced."
        ),
        "{}",
        err(&o)
    );
    assert_untouched(&bin);
}

#[test]
fn a_release_without_its_archive_yet_says_so() {
    let mut release = Release::of("9.9.9");
    release.without_archive = true;
    let sb = Sandbox::new(release);
    let bin = sb.place(CURL);
    let o = run(sb.command(&bin).args(["self-update", "--yes"]));
    assert_eq!(o.status.code(), Some(1));
    assert!(
        err(&o).contains("yet; it may still be being published, try again in a few minutes"),
        "{}",
        err(&o)
    );
    assert_untouched(&bin);
}

#[test]
fn never_downgrades_without_force() {
    let sb = Sandbox::new(Release::of("0.0.1"));
    let bin = sb.place(CURL);
    let o = run(sb.command(&bin).args(["self-update", "--yes"]));
    assert_eq!(o.status.code(), Some(0));
    assert_eq!(
        out(&o),
        format!(
            "✔ gitignore-sync {VERSION} is newer than the latest release (0.0.1). Nothing to update.\n"
        )
    );
    assert_untouched(&bin);

    let o = run(sb.command(&bin).args(["self-update", "--yes", "--force"]));
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    assert!(out(&o).ends_with("✔ Updated to 0.0.1.\n"), "{}", out(&o));
}

#[test]
fn asks_before_replacing_and_refuses_with_nobody_to_ask() {
    let sb = Sandbox::new(Release::of("9.9.9"));
    let bin = sb.place(CURL);
    let o = run(sb.command(&bin).arg("self-update"));
    assert_eq!(o.status.code(), Some(1));
    assert_eq!(
        err(&o),
        "✖ Nobody is there to confirm the update. Run it with --yes.\n"
    );
    assert_untouched(&bin);
}

#[test]
fn an_unreachable_release_fails_with_the_command_to_run() {
    let sb = Sandbox::new(Release::of("9.9.9"));
    let bin = sb.place(CURL);
    let o = run(sb
        .command(&bin)
        .args(["self-update", "--check"])
        .env("GITIGNORE_SYNC_API_URL", "http://127.0.0.1:1"));
    assert_eq!(o.status.code(), Some(1));
    assert!(
        err(&o).starts_with("✖ Could not look up the latest version: "),
        "{}",
        err(&o)
    );
    // Checked before it runs, never piped into a shell, never with sudo.
    assert!(
        err(&o).contains(&format!(
            "  Update it yourself:\n  (set -e; d=\"$(mktemp -d)\"; trap 'rm -rf -- \"${{d:?}}\"' EXIT; cd \"${{d:?}}\"\n    curl -fsSLO https://github.com/kirchDev/gitignore-sync/releases/download/v{VERSION}/install.sh\n    curl -fsSLO https://github.com/kirchDev/gitignore-sync/releases/download/v{VERSION}/install.sh.sig\n    minisign -V -P "
        )),
        "{}",
        err(&o)
    );
    assert!(!err(&o).contains("| sh") && !err(&o).contains("sudo"));
}

#[test]
fn print_stays_offline_and_prints_only_the_command() {
    let sb = Sandbox::new(Release::of("9.9.9"));
    let bin = sb.place("prefix/lib/node_modules/@kirchdev/gitignore-sync-x/bin/gitignore-sync");
    let o = run(sb
        .command(&bin)
        .args(["self-update", "--print"])
        .env("GITIGNORE_SYNC_API_URL", "http://127.0.0.1:1")
        .env(
            "GITIGNORE_SYNC_NPM_BIN",
            sb.wrapper("prefix/lib/node_modules/@kirchdev/gitignore-sync/npm/gitignore-sync.mjs"),
        ));
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    assert_eq!(out(&o), "npm install -g @kirchdev/gitignore-sync@latest\n");
}

/// Offline, the latest version is unknown, so the printed command must not
/// pin one: pinning the running version would reinstall it. The script this
/// version shipped with — its signature checkable against the key — is
/// downloaded whole, checked, and left to resolve the latest release.
#[test]
fn print_for_a_release_binary_leaves_the_version_to_the_script() {
    let sb = Sandbox::new(Release::of("9.9.9"));
    let bin = sb.place(CURL);
    let o = run(sb
        .command(&bin)
        .args(["self-update", "--print"])
        .env("GITIGNORE_SYNC_API_URL", "http://127.0.0.1:1"));
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    let printed = out(&o);
    assert!(
        printed.contains(&format!(
            "download/v{VERSION}/install.sh.sig\n  minisign -V -P "
        )),
        "{printed}"
    );
    assert!(
        printed.contains(&format!(
            " -m install.sh -x install.sh.sig | grep -Fq 'tag=v{VERSION} file=install.sh '\n  sh install.sh --dir "
        )),
        "{printed}"
    );
    assert!(!printed.contains("--version"), "{printed}");
    assert!(
        printed.starts_with(
            "(set -e; d=\"$(mktemp -d)\"; trap 'rm -rf -- \"${d:?}\"' EXIT; cd \"${d:?}\"\n"
        ) && printed.ends_with(")\n")
    );
}

#[test]
fn a_global_npm_install_updates_with_npm_under_yes() {
    let sb = Sandbox::new(Release::of("9.9.9"));
    let npm = sb.fake("npm");
    sb.manages("npm", &sb.root.join("prefix/lib/node_modules"));
    let bin = sb.place("prefix/lib/node_modules/@kirchdev/gitignore-sync-x/bin/gitignore-sync");
    let shim =
        sb.wrapper("prefix/lib/node_modules/@kirchdev/gitignore-sync/npm/gitignore-sync.mjs");
    let o = run(sb
        .command(&bin)
        .args(["self-update", "--yes"])
        .env("GITIGNORE_SYNC_NPM_BIN", &shim));
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    assert_eq!(
        out(&o),
        format!(
            "ℹ gitignore-sync 9.9.9 is available (you have {VERSION})\n  installed via  npm, global\n  run            npm install -g @kirchdev/gitignore-sync@9.9.9\n✔ Updated to 9.9.9.\n"
        )
    );
    assert_eq!(
        std::fs::read_to_string(npm).unwrap(),
        "install -g @kirchdev/gitignore-sync@9.9.9\n"
    );

    // Nobody to ask which way: nothing runs, the switch never happens.
    let o = run(sb
        .command(&bin)
        .arg("self-update")
        .env("GITIGNORE_SYNC_NPM_BIN", &shim));
    assert_eq!(o.status.code(), Some(1));
    assert!(err(&o).starts_with("✖ Nobody is there to choose how to update."));
    assert!(!sb.root.join("home/.local/bin/gitignore-sync").exists());
}

#[test]
fn a_dev_dependency_is_bumped_in_package_json() {
    let sb = Sandbox::new(Release::of("9.9.9"));
    let pnpm = sb.fake("pnpm");
    let bin = sb.place("node_modules/@kirchdev/gitignore-sync-x/bin/gitignore-sync");
    let o = run(sb
        .command(&bin)
        .args(["self-update", "--yes"])
        .env("npm_config_user_agent", "pnpm/11.0.0 npm/? node/v24.0.0")
        .env(
            "GITIGNORE_SYNC_NPM_BIN",
            sb.wrapper("node_modules/@kirchdev/gitignore-sync/npm/gitignore-sync.mjs"),
        ));
    assert_eq!(o.status.code(), Some(1));
    assert!(
        out(&o).ends_with("  installed via  devDependency (./node_modules)\n"),
        "{}",
        out(&o)
    );
    assert_eq!(
        err(&o),
        "⚠ This copy is pinned by package.json. Bump it there:\n  pnpm add -D @kirchdev/gitignore-sync@9.9.9\n"
    );
    assert!(!pnpm.exists(), "self-update ran pnpm");
}

#[test]
fn an_npx_copy_has_nothing_to_update() {
    let sb = Sandbox::new(Release::of("9.9.9"));
    let bin =
        sb.place("home/.npm/_npx/0a1b/node_modules/@kirchdev/gitignore-sync-x/bin/gitignore-sync");
    let o = run(sb.command(&bin).arg("self-update"));
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    assert_eq!(
        out(&o),
        "ℹ npx runs whichever version you ask for. Nothing to update.\n  Pin one with: npx @kirchdev/gitignore-sync@9.9.9\n"
    );
}

#[test]
fn a_cargo_install_prefers_binstall() {
    let sb = Sandbox::new(Release::of("9.9.9"));
    let cargo = sb.fake("cargo");
    let bin = sb.place("cargo/bin/gitignore-sync");
    // A cargo that installs what it is asked for: the version after the @.
    std::fs::write(
        sb.fakebin.join("cargo"),
        format!(
            "#!/bin/sh\necho \"$@\" >> '{}'\nfor a; do v=\"${{a##*@}}\"; done\nprintf '#!/bin/sh\\necho %s\\n' \"$v\" > '{}.new' && chmod 755 '{}.new' && mv '{}.new' '{}'\n",
            cargo.display(),
            bin.display(),
            bin.display(),
            bin.display(),
            bin.display()
        ),
    )
    .unwrap();
    let o = run(sb.command(&bin).args(["self-update", "--yes"]));
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    assert!(
        out(&o).contains("  run            cargo install --locked gitignore-sync@9.9.9\n"),
        "{}",
        out(&o)
    );
    let bin = sb.place("cargo/bin/gitignore-sync");
    sb.fake("cargo-binstall");
    let o = run(sb.command(&bin).args(["self-update", "--yes"]));
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    assert!(
        out(&o).contains(&format!("  installed via  cargo ({})\n", bin.display())),
        "{}",
        out(&o)
    );
    assert_eq!(
        std::fs::read_to_string(cargo).unwrap(),
        "install --locked gitignore-sync@9.9.9\nbinstall --no-confirm --only-signed gitignore-sync@9.9.9\n"
    );
}

/// cargo reporting success is not enough: the binary must report the
/// version asked for.
#[test]
fn a_cargo_update_that_installs_another_version_fails() {
    let sb = Sandbox::new(Release::of("9.9.9"));
    sb.fake("cargo");
    let bin = sb.place("cargo/bin/gitignore-sync");
    let o = run(sb.command(&bin).args(["self-update", "--yes"]));
    assert_eq!(o.status.code(), Some(1), "{}", out(&o));
    assert!(
        err(&o).contains("succeeded, but") && err(&o).contains("does not report 9.9.9."),
        "{}",
        err(&o)
    );
}

/// A keg in a fake Homebrew, and a `brew` that answers for it. `upgrade` and
/// `reinstall` install `installs`.
fn homebrew(sb: &Sandbox, installs: &str) -> (PathBuf, PathBuf) {
    let bin = sb.place(&format!(
        "brew/Cellar/gitignore-sync/{VERSION}/bin/gitignore-sync"
    ));
    let log = sb.root.join("brew.log");
    let prefix = sb.root.join("brew");
    let script = sb.fakebin.join("brew");
    std::fs::write(
        &script,
        format!(
            "#!/bin/sh\nopt='{prefix}/opt/gitignore-sync'\ncase \"$1\" in\n  --cellar) echo '{prefix}/Cellar'; exit ;;\n  --prefix) echo \"$opt\"; exit ;;\nesac\necho \"$@ ask=$HOMEBREW_NO_ASK\" >> '{log}'\n[ \"$1\" = update ] && exit\nmkdir -p \"$opt/bin\"\nprintf '#!/bin/sh\\necho {installs}\\n' > \"$opt/bin/gitignore-sync\"\nchmod 755 \"$opt/bin/gitignore-sync\"\n",
            prefix = prefix.display(),
            log = log.display(),
            installs = installs,
        ),
    )
    .unwrap();
    make_executable(&script);
    (bin, log)
}

#[test]
fn a_homebrew_install_is_left_to_brew() {
    let sb = Sandbox::new(Release::of("9.9.9"));
    let (bin, log) = homebrew(&sb, "9.9.9");
    let before = std::fs::read(&bin).unwrap();
    let o = run(sb.command(&bin).args(["self-update", "--print"]));
    assert_eq!(
        out(&o),
        "brew update && brew upgrade kirchdev/tap/gitignore-sync\n"
    );
    let o = run(sb.command(&bin).args(["self-update", "--json"]));
    let json: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(json["install"]["kind"], "homebrew", "{json}");
    assert!(json["blocker"].is_null(), "{json}");
    assert!(!log.exists(), "a report ran brew");

    let o = run(sb.command(&bin).args(["self-update", "--yes"]));
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    assert!(out(&o).ends_with("✔ Updated to 9.9.9.\n"), "{}", out(&o));
    assert_eq!(
        std::fs::read_to_string(&log).unwrap(),
        "update ask=1\nupgrade kirchdev/tap/gitignore-sync ask=1\n"
    );
    assert_eq!(std::fs::read(&bin).unwrap(), before, "the keg was replaced");
}

/// The tap may not carry the release yet, or the formula is pinned: brew
/// succeeds and installs nothing new.
#[test]
fn a_homebrew_update_that_installs_no_newer_version_fails() {
    let sb = Sandbox::new(Release::of("9.9.9"));
    let (bin, _) = homebrew(&sb, VERSION);
    let o = run(sb.command(&bin).args(["self-update", "--yes"]));
    assert_eq!(o.status.code(), Some(1), "{}", out(&o));
    assert!(
        err(&o).contains(&format!("reports {VERSION}, not 9.9.9.")),
        "{}",
        err(&o)
    );
}

/// `brew upgrade` leaves a current formula alone; `--force` asks for more.
#[test]
fn force_reinstalls_a_current_homebrew_install() {
    let sb = Sandbox::new(Release::of(VERSION));
    let (bin, log) = homebrew(&sb, VERSION);
    let o = run(sb.command(&bin).args(["self-update", "--yes", "--force"]));
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    assert_eq!(
        std::fs::read_to_string(&log).unwrap(),
        "update ask=1\nreinstall kirchdev/tap/gitignore-sync ask=1\n"
    );
}

/// Another Homebrew on the PATH would update another copy.
#[test]
fn a_brew_of_another_prefix_is_not_run() {
    let sb = Sandbox::new(Release::of("9.9.9"));
    let (_, log) = homebrew(&sb, "9.9.9");
    let bin = sb.place(&format!(
        "other/Cellar/gitignore-sync/{VERSION}/bin/gitignore-sync"
    ));
    let o = run(sb.command(&bin).args(["self-update", "--yes"]));
    assert_eq!(o.status.code(), Some(1), "{}", out(&o));
    assert!(
        err(&o).contains("The brew on your PATH manages"),
        "{}",
        err(&o)
    );
    assert!(!log.exists(), "brew was run");
}

/// `self-update` from `binary`, offline: what it says about the install.
fn offline_self_update(binary: &Path) -> Output {
    run(Command::new(binary)
        .arg("self-update")
        .env("NO_COLOR", "1")
        .env("GITIGNORE_SYNC_NO_UPDATE_CHECK", "1")
        .env("GITIGNORE_SYNC_API_URL", "http://127.0.0.1:1"))
}

const DEV_BUILD: &str =
    "⚠ This is a dev build linked from a git work tree. Update it with git pull.\n";
const CACHEDIR_TAG: &str = "Signature: 8a477f597d28d172789f06886806bc55\n";

#[test]
fn a_dev_build_points_at_git_without_going_online() {
    let o = offline_self_update(Path::new(env!("CARGO_BIN_EXE_gitignore-sync")));
    assert_eq!(o.status.code(), Some(1));
    assert_eq!(err(&o), DEV_BUILD);
}

/// The same holds wherever the target directory is: inside the work tree,
/// or outside it (CARGO_TARGET_DIR), where no Cargo.toml is above it.
#[test]
fn a_dev_build_is_one_in_any_target_directory() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().canonicalize().unwrap();
    let copy = |rel: &str| {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        copy_executable(Path::new(env!("CARGO_BIN_EXE_gitignore-sync")), &path);
        path
    };

    // An external target directory: the sources it was built from count.
    std::fs::create_dir_all(root.join("ext-target")).unwrap();
    std::fs::write(root.join("ext-target/CACHEDIR.TAG"), CACHEDIR_TAG).unwrap();
    let o = offline_self_update(&copy("ext-target/debug/gitignore-sync"));
    assert_eq!((o.status.code(), err(&o)), (Some(1), DEV_BUILD.to_owned()));
    let o = offline_self_update(&copy(
        "ext-target/x86_64-unknown-linux-musl/release/gitignore-sync",
    ));
    assert_eq!((o.status.code(), err(&o)), (Some(1), DEV_BUILD.to_owned()));

    // A work tree of the crate with its own target directory.
    std::fs::create_dir_all(root.join("work/.git")).unwrap();
    std::fs::write(
        root.join("work/Cargo.toml"),
        "[package]\nname = 'gitignore-sync'\n",
    )
    .unwrap();
    let o = offline_self_update(&copy("work/target/debug/gitignore-sync"));
    assert_eq!((o.status.code(), err(&o)), (Some(1), DEV_BUILD.to_owned()));

    // Not a build at all: a copy in a plain directory is a release binary
    // (offline, so the lookup fails — but it was attempted).
    let o = offline_self_update(&copy("plain/bin/gitignore-sync"));
    assert_eq!(o.status.code(), Some(1));
    assert!(
        err(&o).starts_with("✖ Could not look up the latest version"),
        "{}",
        err(&o)
    );
}

#[test]
fn info_shows_the_install_path_and_the_cached_update() {
    let sb = Sandbox::new(Release::of("9.9.9"));
    let bin = sb.place(CURL);
    let o = run(sb.command(&bin).arg("info"));
    assert!(
        out(&o).contains("  update     not checked yet\n"),
        "{}",
        out(&o)
    );

    let cache = sb.root.join("cache/gitignore-sync");
    std::fs::create_dir_all(&cache).unwrap();
    std::fs::write(
        cache.join("update-check.json"),
        r#"{"checkedAt":1,"latest":"9.9.9"}"#,
    )
    .unwrap();
    let o = run(sb
        .command(&bin)
        .arg("info")
        .env("GITIGNORE_SYNC_API_URL", "http://127.0.0.1:1"));
    let stdout = out(&o);
    assert!(stdout.contains("  installed  curl\n"), "{stdout}");
    assert!(
        stdout.contains("  update     9.9.9 available, gitignore-sync self-update\n"),
        "{stdout}"
    );
    let o = run(sb.command(&bin).args(["info", "--json"]));
    let json: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(json["install"]["kind"], "curl");
    assert_eq!(json["update"]["latest"], "9.9.9");
    assert_eq!(json["update"]["outdated"], true);
    assert_eq!(json["update"]["command"], "gitignore-sync self-update");
}

/// Run under a pseudo-terminal (util-linux `script`), typing `keys`.
/// `None` where there is no such `script`.
#[cfg(target_os = "linux")]
fn in_pty(cmd: &mut Command, keys: &str) -> Option<(Option<i32>, String)> {
    use std::process::Stdio;
    if !Path::new("/usr/bin/script").exists() {
        return None;
    }
    let program = cmd.get_program().to_string_lossy().into_owned();
    let args: Vec<String> = cmd
        .get_args()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    let line = std::iter::once(program)
        .chain(args)
        .map(|w| format!("'{w}'"))
        .collect::<Vec<_>>()
        .join(" ");
    let mut script = Command::new("/usr/bin/script");
    // Only the command's own environment: a CI=true from the runner would
    // otherwise reach the "interactive" run and switch the notice off.
    script.args(["-qefc", &line, "/dev/null"]).env_clear();
    for (key, value) in cmd.get_envs() {
        match value {
            Some(value) => script.env(key, value),
            None => script.env_remove(key),
        };
    }
    if let Some(dir) = cmd.get_current_dir() {
        script.current_dir(dir);
    }
    let mut child = script
        .env("SHELL", "/bin/sh")
        .env("TERM", "xterm")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .ok()?;
    let mut stdin = child.stdin.take().unwrap();
    if !keys.is_empty() {
        std::thread::sleep(std::time::Duration::from_millis(500));
        let _ = stdin.write_all(keys.as_bytes());
        let _ = stdin.flush();
    }
    let output = child.wait_with_output().unwrap();
    drop(stdin);
    Some((
        output.status.code(),
        String::from_utf8_lossy(&output.stdout).replace('\r', ""),
    ))
}

#[cfg(target_os = "linux")]
fn pnpm_global(sb: &Sandbox) -> (PathBuf, PathBuf) {
    let base = "pnpm/global/v11/abc/node_modules/@kirchdev";
    sb.manages("pnpm", &sb.root.join("pnpm/global/v11/abc/node_modules"));
    let bin = sb.place(&format!("{base}/gitignore-sync-x/bin/gitignore-sync"));
    (
        bin,
        sb.wrapper(&format!("{base}/gitignore-sync/npm/gitignore-sync.mjs")),
    )
}

#[cfg(target_os = "linux")]
#[test]
fn switching_from_pnpm_installs_the_binary_before_removing_pnpms() {
    let sb = Sandbox::new(Release::of("9.9.9"));
    let pnpm = sb.fake("pnpm");
    let (bin, shim) = pnpm_global(&sb);
    let target = sb.root.join("home/.local/bin");
    let mut cmd = sb.command(&bin);
    cmd.arg("self-update")
        .env("GITIGNORE_SYNC_NPM_BIN", &shim)
        .env("GITIGNORE_SYNC_INSTALL_DIR", &target)
        .env(
            "PATH",
            format!(
                "{}:{}:/usr/bin:/bin",
                target.display(),
                sb.fakebin.display()
            ),
        );
    // Enter takes the preselected first choice: the standalone binary.
    let Some((code, screen)) = in_pty(&mut cmd, "\r") else {
        return;
    };
    assert_eq!(code, Some(0), "{screen}");
    assert!(screen.contains("installed via  pnpm, global"), "{screen}");
    assert!(
        screen.contains("Update with pnpm (pnpm add -g @kirchdev/gitignore-sync@9.9.9)"),
        "{screen}"
    );
    assert!(
        screen.contains("  install   ~/.local/bin/gitignore-sync\n"),
        "{screen}"
    );
    assert!(
        screen.contains("  remove    pnpm remove -g @kirchdev/gitignore-sync\n"),
        "{screen}"
    );
    assert!(
        screen.contains("✔ Switched to the standalone binary, version 9.9.9.\n  From now on gitignore-sync self-update updates it in place.\n"),
        "{screen}"
    );
    assert_eq!(
        std::fs::read_to_string(pnpm).unwrap(),
        "remove -g @kirchdev/gitignore-sync\n"
    );
    let installed = run(sb.command(&target.join("gitignore-sync")).arg("--version"));
    assert_eq!(out(&installed), "9.9.9\n");
    assert_eq!(
        std::fs::read_link(target.join("gis")).unwrap(),
        Path::new("gitignore-sync")
    );
}

#[cfg(target_os = "linux")]
#[test]
fn switching_keeps_pnpms_install_while_the_new_one_is_off_the_path() {
    let sb = Sandbox::new(Release::of("9.9.9"));
    let pnpm = sb.fake("pnpm");
    let (bin, shim) = pnpm_global(&sb);
    let target = sb.root.join("home/.local/bin");
    let mut cmd = sb.command(&bin);
    cmd.arg("self-update")
        .env("GITIGNORE_SYNC_NPM_BIN", &shim)
        .env("GITIGNORE_SYNC_INSTALL_DIR", &target);
    let Some((code, screen)) = in_pty(&mut cmd, "\r") else {
        return;
    };
    assert_eq!(code, Some(1), "{screen}");
    assert!(
        screen.contains("⚠ ~/.local/bin is not on your PATH, so the pnpm install stays for now."),
        "{screen}"
    );
    assert!(!pnpm.exists(), "pnpm was touched");
}

// The update notice. It needs a terminal on stderr, so these run in a pty.

fn cache(sb: &Sandbox, latest: &str, checked_at: u64) {
    let dir = sb.root.join("cache/gitignore-sync");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("update-check.json"),
        format!(r#"{{"checkedAt":{checked_at},"latest":"{latest}"}}"#),
    )
    .unwrap();
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

#[cfg(target_os = "linux")]
fn noticed(sb: &Sandbox, bin: &Path, args: &[&str], env: &[(&str, &str)]) -> Option<String> {
    let mut cmd = sb.command(bin);
    cmd.args(args).env_remove("GITIGNORE_SYNC_NO_UPDATE_CHECK");
    for (key, value) in env {
        cmd.env(key, value);
    }
    in_pty(&mut cmd, "").map(|(_, screen)| screen)
}

#[cfg(target_os = "linux")]
#[test]
fn the_notice_follows_the_output_in_a_terminal() {
    let sb = Sandbox::new(Release::of("9.9.9"));
    let bin = sb.place(CURL);
    cache(&sb, "9.9.9", now());
    let Some(screen) = noticed(&sb, &bin, &["list"], &[]) else {
        return;
    };
    assert!(
        screen.ends_with(&format!(
            "ℹ gitignore-sync 9.9.9 is available (you have {VERSION}). Run gitignore-sync self-update\n"
        )),
        "{screen}"
    );
    // CI=false and CI=0 say it is not a CI.
    for ci in ["false", "0"] {
        let screen = noticed(&sb, &bin, &["list"], &[("CI", ci)]).unwrap();
        assert!(screen.contains("is available"), "CI={ci}: {screen}");
    }
}

/// A command that fails says why first; the notice comes after.
#[cfg(target_os = "linux")]
#[test]
fn the_notice_follows_a_failing_commands_diagnosis() {
    let sb = Sandbox::new(Release::of("9.9.9"));
    let bin = sb.place(CURL);
    cache(&sb, "9.9.9", now());
    let repo = sb.root.join("repo");
    std::fs::create_dir_all(repo.join(".gitignore")).unwrap();
    let Some(screen) = noticed(&sb, &bin, &["check", repo.to_str().unwrap()], &[]) else {
        return;
    };
    let error = screen.find("could not read").expect(&screen);
    let notice = screen.find("is available").expect(&screen);
    assert!(error < notice, "{screen}");
}

/// Output piped to another program: no notice, and no refresh either,
/// even with stderr still on the terminal.
#[cfg(target_os = "linux")]
#[test]
fn a_piped_stdout_switches_the_notice_off() {
    let sb = Sandbox::new(Release::of("9.9.9"));
    let bin = sb.place(CURL);
    cache(&sb, "9.9.9", now() - 2 * 24 * 60 * 60);
    let piped = sb.root.join("piped");
    let mut cmd = sb.command(Path::new("/bin/sh"));
    cmd.args([
        "-c",
        &format!("\"{}\" list > \"{}\"", bin.display(), piped.display()),
    ])
    .env_remove("GITIGNORE_SYNC_NO_UPDATE_CHECK");
    let Some((code, screen)) = in_pty(&mut cmd, "") else {
        return;
    };
    assert_eq!(code, Some(0), "{screen}");
    assert!(!screen.contains("is available"), "{screen}");
    assert!(std::fs::read_to_string(&piped).unwrap().contains("core"));
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert!(
        !sb.root
            .join("cache/gitignore-sync/update-check.attempt")
            .exists(),
        "no refresh started"
    );
}

#[cfg(target_os = "linux")]
#[test]
fn the_notice_stays_off_where_it_would_be_noise() {
    let sb = Sandbox::new(Release::of("9.9.9"));
    let bin = sb.place(CURL);
    cache(&sb, "9.9.9", now());
    type Case<'a> = (&'a [&'a str], &'a [(&'a str, &'a str)]);
    let quiet: &[Case] = &[
        (&["list"], &[("CI", "true")]),
        (&["list"], &[("TF_BUILD", "True")]),
        (&["list"], &[("JENKINS_URL", "http://ci")]),
        (&["list"], &[("TEAMCITY_VERSION", "2026.1")]),
        (&["list"], &[("NO_UPDATE_NOTIFIER", "1")]),
        (&["list"], &[("GITIGNORE_SYNC_NO_UPDATE_CHECK", "1")]),
        (&["info", "--json"], &[]),
        (&["info", "--format", "json"], &[]),
        (&["info", "--format", "yaml"], &[]),
        (&["audit", "--json"], &[]),
        (&["audit", "--format", "yaml"], &[]),
        (&["--version"], &[]),
        (&["self-update", "--print"], &[]),
    ];
    for (args, env) in quiet {
        let Some(screen) = noticed(&sb, &bin, args, env) else {
            return;
        };
        assert!(
            !screen.contains("is available"),
            "{args:?} {env:?}: {screen}"
        );
    }
    // Nor when stderr is no terminal.
    let o = run(sb
        .command(&bin)
        .arg("list")
        .env_remove("GITIGNORE_SYNC_NO_UPDATE_CHECK"));
    assert!(!err(&o).contains("is available"), "{}", err(&o));
}

#[cfg(target_os = "linux")]
#[test]
fn the_notice_skips_installs_the_user_cannot_update() {
    let sb = Sandbox::new(Release::of("9.9.9"));
    cache(&sb, "9.9.9", now());
    let npx =
        sb.place("home/.npm/_npx/0a1b/node_modules/@kirchdev/gitignore-sync-x/bin/gitignore-sync");
    let Some(screen) = noticed(&sb, &npx, &["list"], &[]) else {
        return;
    };
    assert!(!screen.contains("is available"), "{screen}");
    let dev = noticed(
        &sb,
        Path::new(env!("CARGO_BIN_EXE_gitignore-sync")),
        &["list"],
        &[],
    )
    .unwrap();
    assert!(!dev.contains("is available"), "{dev}");
}

#[cfg(target_os = "linux")]
#[test]
fn a_stale_cache_is_refreshed_in_the_background_at_most_daily() {
    let sb = Sandbox::new(Release::of("9.9.9"));
    let bin = sb.place(CURL);
    let file = sb.root.join("cache/gitignore-sync/update-check.json");
    let Some(screen) = noticed(&sb, &bin, &["list"], &[]) else {
        return;
    };
    // Nothing cached yet, so nothing to say; the refresh runs detached.
    assert!(!screen.contains("is available"), "{screen}");
    // Detached and racing the other tests: give it time, stop when done.
    let mut text = String::new();
    for _ in 0..1000 {
        text = std::fs::read_to_string(&file).unwrap_or_default();
        if !text.is_empty() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(text.contains(r#""latest":"9.9.9""#), "{text:?}");
    assert!(
        sb.root
            .join("cache/gitignore-sync/update-check.attempt")
            .exists()
    );
    // The next run reads it.
    let screen = noticed(&sb, &bin, &["list"], &[]).unwrap();
    assert!(screen.contains("9.9.9 is available"), "{screen}");

    // A day-old cache whose refresh fails offline: tried once, then the
    // attempt holds the next one back for a day.
    cache(&sb, "9.9.9", now() - 2 * 24 * 60 * 60);
    std::fs::remove_file(sb.root.join("cache/gitignore-sync/update-check.attempt")).unwrap();
    let offline = [("GITIGNORE_SYNC_API_URL", "http://127.0.0.1:1")];
    noticed(&sb, &bin, &["list"], &offline).unwrap();
    // Told by the claim, which every reservation draws anew. The marker's time
    // is no measure: the refresh rewrites the marker, then sets the time back.
    let claim = || {
        let attempt = sb.root.join("cache/gitignore-sync/update-check.attempt");
        let text = std::fs::read_to_string(attempt).unwrap();
        text.trim_start_matches("spent ").to_owned()
    };
    let first = claim();
    noticed(&sb, &bin, &["list"], &offline).unwrap();
    assert_eq!(claim(), first, "a second refresh started within the day");
}

/// A hook that counts how often the API is asked for the latest release.
fn count_lookups(sb: &Sandbox) -> Arc<std::sync::atomic::AtomicUsize> {
    let hits = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let seen = hits.clone();
    sb.hooks.lock().unwrap().insert(
        "/api/releases/latest".into(),
        Box::new(move || {
            seen.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        }),
    );
    hits
}

/// A reservation as the run that starts the refresh leaves it: the attempt
/// marker holding `claim`.
fn reserve_with(sb: &Sandbox, claim: &str) {
    let dir = sb.root.join("cache/gitignore-sync");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("update-check.attempt"), claim).unwrap();
}

/// The hidden refresh command does nothing on its own: run by hand, with a
/// claim the reservation does not hold, under an opt-out or in a CI, it
/// never goes online. With the claim of a reservation made moments ago it
/// looks up and caches — once: the claim is spent.
#[test]
fn the_refresh_runs_only_once_for_a_fresh_reservation() {
    let sb = Sandbox::new(Release::of("9.9.9"));
    let bin = sb.place(CURL);
    let hits = count_lookups(&sb);
    let file = sb.root.join("cache/gitignore-sync/update-check.json");
    let refresh = |env: &[(&str, &str)]| {
        let mut cmd = sb.command(&bin);
        cmd.arg("__refresh-update-check")
            .env_remove("GITIGNORE_SYNC_NO_UPDATE_CHECK");
        for (key, value) in env {
            cmd.env(key, value);
        }
        assert_eq!(run(&mut cmd).status.code(), Some(0));
    };
    let claim = ("GITIGNORE_SYNC_REFRESH_CLAIM", "0123456789abcdef");
    refresh(&[claim]);
    assert!(!file.exists(), "ran without a reservation");
    reserve_with(&sb, "0123456789abcdef");
    refresh(&[]);
    refresh(&[("GITIGNORE_SYNC_REFRESH_CLAIM", "fedcba9876543210")]);
    assert!(!file.exists(), "ran without its claim");
    refresh(&[claim, ("CI", "true")]);
    refresh(&[claim, ("GITIGNORE_SYNC_NO_UPDATE_CHECK", "1")]);
    assert!(!file.exists(), "ran under an opt-out");
    assert_eq!(hits.load(std::sync::atomic::Ordering::SeqCst), 0);
    refresh(&[claim]);
    assert!(std::fs::read_to_string(&file).unwrap().contains("9.9.9"));
    assert_eq!(hits.load(std::sync::atomic::Ordering::SeqCst), 1);
    // Spent: started again with the same claim, even with the cache gone
    // stale meanwhile, it stays offline.
    cache(&sb, "9.9.9", now() - 2 * 24 * 60 * 60);
    refresh(&[claim]);
    assert_eq!(hits.load(std::sync::atomic::Ordering::SeqCst), 1);
}

/// While another run holds the reservation lock, a due run starts no
/// refresh of its own and records no attempt; it waits for nothing.
#[cfg(target_os = "linux")]
#[test]
fn a_held_reservation_starts_no_second_refresh() {
    let sb = Sandbox::new(Release::of("9.9.9"));
    let bin = sb.place(CURL);
    cache(&sb, "9.9.9", now() - 2 * 24 * 60 * 60);
    let lock =
        std::fs::File::create(sb.root.join("cache/gitignore-sync/update-check.lock")).unwrap();
    lock.lock().unwrap();
    let Some(screen) = noticed(&sb, &bin, &["list"], &[]) else {
        return;
    };
    assert!(screen.contains("9.9.9 is available"), "{screen}");
    assert!(
        !sb.root
            .join("cache/gitignore-sync/update-check.attempt")
            .exists()
    );
}

/// A cache directory someone else may write is no cache: its version is
/// not shown, and no refresh is reserved or started there.
#[cfg(target_os = "linux")]
#[test]
fn a_cache_others_may_write_is_ignored() {
    use std::os::unix::fs::PermissionsExt;
    let sb = Sandbox::new(Release::of("9.9.9"));
    let bin = sb.place(CURL);
    cache(&sb, "9.9.9", now());
    let dir = sb.root.join("cache/gitignore-sync");
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o777)).unwrap();
    let hits = count_lookups(&sb);
    let Some(screen) = noticed(&sb, &bin, &["list"], &[]) else {
        return;
    };
    assert!(!screen.contains("is available"), "{screen}");
    assert!(!dir.join("update-check.attempt").exists());
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert_eq!(hits.load(std::sync::atomic::Ordering::SeqCst), 0);
    let o = run(sb.command(&bin).args(["info", "--json"]));
    let json: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    assert!(json["update"].is_null(), "{json}");
}

/// A FIFO, an oversized file or a link at the cache's name reads as no
/// cache, at once: the command neither waits nor runs out of memory.
#[test]
fn an_odd_cache_file_reads_as_none_without_waiting() {
    let sb = Sandbox::new(Release::of("9.9.9"));
    let bin = sb.place(CURL);
    let dir = sb.root.join("cache/gitignore-sync");
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("update-check.json");
    let fifo = std::ffi::CString::new(file.to_str().unwrap()).unwrap();
    // SAFETY: a valid path; mkfifo only creates the node.
    assert_eq!(unsafe { libc::mkfifo(fifo.as_ptr(), 0o600) }, 0);
    let elsewhere = sb.root.join("elsewhere.json");
    std::fs::write(
        &elsewhere,
        format!(r#"{{"checkedAt":{},"latest":"9.9.9"}}"#, now()),
    )
    .unwrap();
    let big = format!(
        r#"{{"checkedAt":{},"latest":"9.9.9","pad":"{}"}}"#,
        now(),
        "x".repeat(8192)
    );
    for case in ["fifo", "big", "link"] {
        if case != "fifo" {
            let _ = std::fs::remove_file(&file);
        }
        match case {
            "big" => std::fs::write(&file, &big).unwrap(),
            "link" => std::os::unix::fs::symlink(&elsewhere, &file).unwrap(),
            _ => {}
        }
        let mut cmd = sb.command(&bin);
        cmd.args(["info", "--json"])
            .stdout(std::process::Stdio::piped());
        let mut child = spawn(&mut cmd);
        let started = std::time::Instant::now();
        let status = loop {
            if let Some(status) = child.try_wait().unwrap() {
                break status;
            }
            if started.elapsed() > std::time::Duration::from_secs(10) {
                let _ = child.kill();
                panic!("{case}: info --json waited on the cache");
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        };
        assert!(status.success(), "{case}");
        let mut out = String::new();
        std::io::Read::read_to_string(&mut child.stdout.take().unwrap(), &mut out).unwrap();
        let json: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert!(json["update"].is_null(), "{case}: {json}");
    }
}

/// A lookup stamped in the future — a clock that was wrong — does not hold
/// the next refresh back.
#[cfg(target_os = "linux")]
#[test]
fn a_cache_from_the_future_is_stale() {
    let sb = Sandbox::new(Release::of("9.9.9"));
    let bin = sb.place(CURL);
    cache(&sb, "1.0.0", now() + 7 * 24 * 60 * 60);
    if noticed(&sb, &bin, &["list"], &[]).is_none() {
        return;
    }
    assert!(
        sb.root
            .join("cache/gitignore-sync/update-check.attempt")
            .exists(),
        "a refresh was reserved"
    );
}

/// What the API answers is checked as a release tag before anything uses
/// it: not reported as up to date, not cached, never handed to a manager.
#[test]
fn a_tag_that_is_no_release_version_is_refused() {
    for tag in ["stable", "v1.2.3 ", "vnpm:evil@1.0.0", "1.2.3", "v01.2.3"] {
        let sb = Sandbox::new(Release {
            tag_name: Some(tag.into()),
            ..Release::of("9.9.9")
        });
        let bin = sb.place(CURL);
        let o = run(sb.command(&bin).args(["self-update", "--check"]));
        assert_eq!(o.status.code(), Some(1), "{tag}: {}", out(&o));
        assert!(
            err(&o).contains("which is no release tag"),
            "{tag}: {}",
            err(&o)
        );
        assert!(!out(&o).contains("latest version"), "{tag}");
        assert!(
            !sb.root
                .join("cache/gitignore-sync/update-check.json")
                .exists(),
            "{tag} was cached"
        );

        let npm = sb.fake("npm");
        let wrapper =
            sb.wrapper("prefix/lib/node_modules/@kirchdev/gitignore-sync/bin/gitignore-sync.mjs");
        std::fs::create_dir_all(wrapper.parent().unwrap()).unwrap();
        std::fs::write(&wrapper, "").unwrap();
        let global = sb
            .place("prefix/lib/node_modules/@kirchdev/gitignore-sync-linux-x64/bin/gitignore-sync");
        let o = run(sb
            .command(&global)
            .env("GITIGNORE_SYNC_NPM_BIN", &wrapper)
            .args(["self-update", "--yes", "--force"]));
        assert_eq!(o.status.code(), Some(1), "{tag}");
        assert!(!npm.exists(), "{tag} reached npm");
    }
}

/// The archive's route, moved to `/elsewhere/` and redirected there with
/// `location` (where `{server}` is this server).
fn redirect_archive(sb: &Sandbox, location: &str) {
    let target = gitignore_sync::release::target().unwrap();
    let path = format!("/dl/v9.9.9/gitignore-sync-{target}.tar.gz");
    let mut routes = sb.routes.lock().unwrap();
    let archive = routes.remove(&path).unwrap();
    routes.insert("/elsewhere/archive".into(), archive);
    let location = location.replace("{server}", &sb.server);
    routes.insert(path, (302, location.into_bytes()));
}

#[test]
fn follows_a_redirect_to_an_allowed_host() {
    let sb = Sandbox::new(Release::of("9.9.9"));
    redirect_archive(&sb, "/elsewhere/archive");
    let bin = sb.place(CURL);
    let o = run(sb.command(&bin).args(["self-update", "--yes"]));
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    assert_eq!(out(&run(sb.command(&bin).arg("--version"))), "9.9.9\n");
}

#[test]
fn refuses_a_redirect_to_another_host() {
    let sb = Sandbox::new(Release::of("9.9.9"));
    let other = sb.server.replace("127.0.0.1", "localhost");
    redirect_archive(&sb, &format!("{other}/elsewhere/archive"));
    let bin = sb.place(CURL);
    let o = run(sb.command(&bin).args(["self-update", "--yes"]));
    assert_eq!(o.status.code(), Some(1));
    assert!(
        err(&o).contains("is not a host gitignore-sync downloads from"),
        "{}",
        err(&o)
    );
    assert_eq!(
        out(&run(Command::new(&bin).arg("--version"))),
        format!("{VERSION}\n")
    );
}

#[test]
fn refuses_a_mirror_without_https() {
    let sb = Sandbox::new(Release::of("9.9.9"));
    let bin = sb.place(CURL);
    let o = run(sb
        .command(&bin)
        .env("GITIGNORE_SYNC_API_URL", "http://mirror.example/api")
        .args(["self-update", "--check"]));
    assert_eq!(o.status.code(), Some(1));
    assert!(err(&o).contains("is not HTTPS"), "{}", err(&o));
}

/// A path that is not UTF-8 is replaced where it is, not at the lossy
/// spelling beside it. Linux only: APFS refuses such a name outright.
#[cfg(target_os = "linux")]
#[test]
fn updates_a_binary_whose_path_is_not_utf8() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;
    let sb = Sandbox::new(Release::of("9.9.9"));
    let dir = sb.root.join(OsStr::from_bytes(b"bin-\xff"));
    std::fs::create_dir_all(&dir).unwrap();
    let bin = dir.join("gitignore-sync");
    copy_executable(Path::new(env!("CARGO_BIN_EXE_gitignore-sync")), &bin);
    let o = run(sb.command(&bin).args(["self-update", "--yes"]));
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    assert_eq!(out(&run(sb.command(&bin).arg("--version"))), "9.9.9\n");
    assert!(!sb.root.join("bin-\u{FFFD}").exists());
}

/// Nothing that failed verification is ever run, not even for the probe:
/// a wrong checksum, another key, another release, another platform.
#[test]
fn a_download_that_fails_verification_never_runs() {
    let cases = [
        (
            "checksum",
            Release {
                break_checksum: true,
                ..Release::of("9.9.9")
            },
        ),
        (
            "key",
            Release {
                signer: Some(minisign::KeyPair::generate_unencrypted_keypair().unwrap()),
                ..Release::of("9.9.9")
            },
        ),
        (
            "tag",
            Release {
                signed_as: Some("v9.9.8".into()),
                ..Release::of("9.9.9")
            },
        ),
        (
            "platform",
            Release {
                signed_file: Some("gitignore-sync-x86_64-apple-darwin-other.tar.gz".into()),
                ..Release::of("9.9.9")
            },
        ),
    ];
    for (what, release) in cases {
        let sb = Sandbox::new(release);
        let bin = sb.place(CURL);
        let o = run(sb.command(&bin).args(["self-update", "--yes"]));
        assert_eq!(o.status.code(), Some(1), "{what}: {}", out(&o));
        assert!(
            !sb.root.join("home/probe-ran").exists(),
            "{what}: the download ran"
        );
        assert_eq!(
            out(&run(Command::new(&bin).arg("--version"))),
            format!("{VERSION}\n"),
            "{what}"
        );
        let left: Vec<_> = std::fs::read_dir(bin.parent().unwrap()).unwrap().collect();
        assert_eq!(left.len(), 1, "{what}: something was left beside it");
    }
    // And a verified one does run, once, before it replaces anything.
    let sb = Sandbox::new(Release::of("9.9.9"));
    let bin = sb.place(CURL);
    let o = run(sb.command(&bin).args(["self-update", "--yes"]));
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    assert!(sb.root.join("home/probe-ran").exists());
}

#[test]
fn an_update_keeps_a_restrictive_mode() {
    use std::os::unix::fs::PermissionsExt;
    let sb = Sandbox::new(Release::of("9.9.9"));
    let bin = sb.place(CURL);
    std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o700)).unwrap();
    let o = run(sb.command(&bin).args(["self-update", "--yes"]));
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    let mode = std::fs::metadata(&bin).unwrap().permissions().mode() & 0o7777;
    assert_eq!(mode, 0o700);
}

#[test]
fn refuses_to_update_in_a_directory_every_user_may_write() {
    use std::os::unix::fs::PermissionsExt;
    let sb = Sandbox::new(Release::of("9.9.9"));
    let bin = sb.place("shared/gitignore-sync");
    std::fs::set_permissions(
        bin.parent().unwrap(),
        std::fs::Permissions::from_mode(0o1777),
    )
    .unwrap();
    let o = run(sb.command(&bin).args(["self-update", "--yes"]));
    assert_eq!(o.status.code(), Some(1));
    assert!(
        err(&o).contains(
            "can be written by other users, so gitignore-sync will not replace a binary below it."
        ),
        "{}",
        err(&o)
    );
    assert!(!out(&o).contains("download"), "refused before downloading");
    assert!(!sb.root.join("home/probe-ran").exists());
    assert_eq!(
        out(&run(Command::new(&bin).arg("--version"))),
        format!("{VERSION}\n")
    );
}

/// A group-writable directory, or a parent anyone may rename it through,
/// is as open as a world-writable one.
#[test]
fn refuses_to_update_below_a_directory_others_may_write() {
    use std::os::unix::fs::PermissionsExt;
    for (dir, mode) in [("group/bin", 0o775), ("parent/bin", 0o777)] {
        let sb = Sandbox::new(Release::of("9.9.9"));
        let bin = sb.place(&format!("{dir}/gitignore-sync"));
        let open = if mode == 0o775 {
            bin.parent().unwrap().to_path_buf()
        } else {
            bin.parent().unwrap().parent().unwrap().to_path_buf()
        };
        // A group of its own (gid == uid, as root's is) would be allowed:
        // only a shared group counts, so take one that is not the owner's.
        // Changing the group needs root; elsewhere the case is skipped.
        if mode == 0o775 && std::os::unix::fs::chown(&open, None, Some(4242)).is_err() {
            continue;
        }
        std::fs::set_permissions(&open, std::fs::Permissions::from_mode(mode)).unwrap();
        let o = run(sb.command(&bin).args(["self-update", "--yes"]));
        assert_eq!(o.status.code(), Some(1), "{dir}: {}", err(&o));
        assert!(
            err(&o).contains("can be written by other users"),
            "{dir}: {}",
            err(&o)
        );
        assert!(!out(&o).contains("download"), "refused before downloading");
    }
}

/// While this update downloads, something else takes the binary's place —
/// another run's newer release, or anything at all. It is never run to find
/// out which, and nothing is replaced: not rolled back, not overwritten.
#[test]
fn a_target_that_changed_meanwhile_is_neither_run_nor_replaced() {
    let marker = |sb: &Sandbox| sb.root.join("home/changed-ran");
    for there in [
        "#!/bin/sh\n: > \"$HOME/changed-ran\"\necho 9.9.10\n",
        "#!/bin/sh\n: > \"$HOME/changed-ran\"\nexit 3\n",
    ] {
        let sb = Sandbox::new(Release::of("9.9.9"));
        let bin = sb.place(CURL);
        let target = gitignore_sync::release::target().unwrap();
        let (path, other) = (bin.clone(), sb.root.join("other"));
        sb.hooks.lock().unwrap().insert(
            format!("/dl/v9.9.9/gitignore-sync-{target}.tar.gz"),
            Box::new(move || {
                std::fs::write(&other, there).unwrap();
                make_executable(&other);
                std::fs::rename(&other, &path).unwrap();
            }),
        );
        let o = run(sb.command(&bin).args(["self-update", "--yes"]));
        assert_eq!(o.status.code(), Some(1), "{}", out(&o));
        assert!(
            err(&o).contains("changed while this update ran, and it is not the release just verified. It was not run, and nothing was replaced."),
            "{}",
            err(&o)
        );
        assert_eq!(std::fs::read_to_string(&bin).unwrap(), there);
        assert!(!marker(&sb).exists(), "the changed target was run");
    }
}

/// Two updates race and the other one wins: the very release this one
/// verified is already in place, so there is nothing left to do.
#[test]
fn a_slower_update_finds_the_release_already_in_place() {
    let sb = Sandbox::new(Release::of("9.9.9"));
    let bin = sb.place(CURL);
    let target = gitignore_sync::release::target().unwrap();
    let (path, newer) = (bin.clone(), sb.root.join("newer"));
    let release = TARGET_SCRIPT.replace("{VERSION}", "9.9.9");
    let written = release.clone();
    sb.hooks.lock().unwrap().insert(
        format!("/dl/v9.9.9/gitignore-sync-{target}.tar.gz"),
        Box::new(move || {
            std::fs::write(&newer, written).unwrap();
            make_executable(&newer);
            std::fs::rename(&newer, &path).unwrap();
        }),
    );
    let o = run(sb.command(&bin).args(["self-update", "--yes"]));
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    assert!(
        out(&o).contains("was updated to 9.9.9 by another run meanwhile. Nothing was replaced."),
        "{}",
        out(&o)
    );
    assert_eq!(std::fs::read_to_string(&bin).unwrap(), release);
    assert!(
        !sb.root.join("home/probe-ran").exists(),
        "nothing was probed"
    );
}

/// Ctrl+C while the update is staged: the run ends, its staging directory
/// goes with it, and the old binary stays. The probe run presses it here,
/// as the staged binary is the one thing that runs at that moment.
#[test]
fn ctrl_c_during_the_update_cleans_up_and_replaces_nothing() {
    let sb = Sandbox::new(Release {
        script: Some("#!/bin/sh\nkill -INT $PPID\nsleep 2\necho 9.9.9\n".into()),
        ..Release::of("9.9.9")
    });
    let bin = sb.place(CURL);
    let o = run(sb.command(&bin).args(["self-update", "--yes"]));
    assert_eq!(o.status.code(), Some(130), "{}{}", out(&o), err(&o));
    assert!(
        err(&o).contains("Interrupted. Nothing was replaced."),
        "{}",
        err(&o)
    );
    assert_eq!(
        out(&run(Command::new(&bin).arg("--version"))),
        format!("{VERSION}\n")
    );
    let left: Vec<_> = std::fs::read_dir(bin.parent().unwrap())
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(left, ["gitignore-sync"]);
}

/// A manager that answers for another prefix would update another install:
/// nothing runs.
#[test]
fn a_manager_managing_another_prefix_is_not_run() {
    let sb = Sandbox::new(Release::of("9.9.9"));
    let npm = sb.fake("npm");
    sb.manages("npm", &sb.root.join("elsewhere/lib/node_modules"));
    std::fs::create_dir_all(sb.root.join("elsewhere/lib/node_modules")).unwrap();
    let bin = sb.place("prefix/lib/node_modules/@kirchdev/gitignore-sync-x/bin/gitignore-sync");
    let shim =
        sb.wrapper("prefix/lib/node_modules/@kirchdev/gitignore-sync/npm/gitignore-sync.mjs");
    let o = run(sb
        .command(&bin)
        .args(["self-update", "--yes"])
        .env("GITIGNORE_SYNC_NPM_BIN", &shim));
    assert_eq!(o.status.code(), Some(1));
    assert!(
        err(&o).contains("The npm on your PATH manages"),
        "{}",
        err(&o)
    );
    assert!(
        err(&o).ends_with("where this copy lives. Nothing was run.\n"),
        "{}",
        err(&o)
    );
    assert!(!npm.exists(), "npm ran");
}

/// A wrapper path that names no wrapper of this package is a conflicting
/// origin: no manager is guessed from it.
#[test]
fn a_wrapper_path_that_is_no_wrapper_is_not_believed() {
    let sb = Sandbox::new(Release::of("9.9.9"));
    let npm = sb.fake("npm");
    let bin = sb.place("home/.local/bin/gitignore-sync");
    for shim in [
        sb.root
            .join("prefix/lib/node_modules/@kirchdev/gitignore-sync/npm/missing.mjs"),
        sb.wrapper("prefix/lib/node_modules/other/npm/gitignore-sync.mjs"),
    ] {
        let o = run(sb
            .command(&bin)
            .args(["self-update", "--yes"])
            .env("GITIGNORE_SYNC_NPM_BIN", &shim));
        assert_eq!(o.status.code(), Some(1));
        assert!(out(&o).contains("installed via  unknown"), "{}", out(&o));
        assert!(!npm.exists(), "npm ran");
        assert_eq!(
            out(&run(Command::new(&bin).arg("--version"))),
            format!("{VERSION}\n")
        );
    }
}

/// The switch, under a pty: pnpm global, choosing the standalone binary.
#[cfg(target_os = "linux")]
fn switch(sb: &Sandbox, target: &Path, path_before: &[&Path]) -> Option<(Option<i32>, String)> {
    let (bin, shim) = pnpm_global(sb);
    let path: Vec<String> = path_before
        .iter()
        .map(|p| p.display().to_string())
        .chain([
            target.display().to_string(),
            sb.fakebin.display().to_string(),
            "/usr/bin:/bin".into(),
        ])
        .collect();
    let mut cmd = sb.command(&bin);
    cmd.arg("self-update")
        .env("GITIGNORE_SYNC_NPM_BIN", &shim)
        .env("GITIGNORE_SYNC_INSTALL_DIR", target)
        .env("PATH", path.join(":"));
    in_pty(&mut cmd, "\r")
}

/// npm's global prefix at ~/.local puts its own gitignore-sync and gis in
/// ~/.local/bin, the switch's target: uninstalling would take the new
/// binary along. Refused before anything changes.
#[cfg(target_os = "linux")]
#[test]
fn the_switch_refuses_the_managers_own_command_directory() {
    let sb = Sandbox::new(Release::of("9.9.9"));
    let npm = sb.fake("npm");
    let prefix = sb.root.join("home/.local");
    sb.manages("npm", &prefix.join("lib/node_modules"));
    let bin =
        sb.place("home/.local/lib/node_modules/@kirchdev/gitignore-sync-x/bin/gitignore-sync");
    let shim =
        sb.wrapper("home/.local/lib/node_modules/@kirchdev/gitignore-sync/npm/gitignore-sync.mjs");
    let target = prefix.join("bin");
    std::fs::create_dir_all(&target).unwrap();
    std::os::unix::fs::symlink(&shim, target.join("gitignore-sync")).unwrap();
    std::os::unix::fs::symlink(&shim, target.join("gis")).unwrap();
    let mut cmd = sb.command(&bin);
    cmd.arg("self-update")
        .env("GITIGNORE_SYNC_NPM_BIN", target.join("gitignore-sync"))
        .env(
            "PATH",
            format!(
                "{}:{}:/usr/bin:/bin",
                target.display(),
                sb.fakebin.display()
            ),
        );
    let Some((code, screen)) = in_pty(&mut cmd, "\r") else {
        return;
    };
    assert_eq!(code, Some(1), "{screen}");
    assert!(
        screen.contains("is where npm keeps its own gitignore-sync and gis, so removing the npm install would take the new binary with it."),
        "{screen}"
    );
    assert!(screen.contains("Nothing was changed."), "{screen}");
    assert!(!npm.exists(), "npm ran");
    assert!(
        target
            .join("gitignore-sync")
            .symlink_metadata()
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert!(
        !sb.root.join("home/probe-ran").exists(),
        "something was downloaded and run"
    );
}

#[cfg(target_os = "linux")]
#[test]
fn the_switch_never_replaces_a_newer_or_foreign_binary() {
    // An older or newer standalone copy and something else entirely are
    // all just "not this release": none of them is run to find out.
    let ran = "#!/bin/sh\n: > \"$HOME/foreign-ran\"\n";
    for there in [
        format!("{ran}echo 9.9.8\n"),
        format!("{ran}echo 10.0.0\n"),
        format!("{ran}exit 3\n"),
    ] {
        let sb = Sandbox::new(Release::of("9.9.9"));
        let pnpm = sb.fake("pnpm");
        let target = sb.root.join("home/.local/bin");
        std::fs::create_dir_all(&target).unwrap();
        std::fs::write(target.join("gitignore-sync"), &there).unwrap();
        make_executable(&target.join("gitignore-sync"));
        let Some((code, screen)) = switch(&sb, &target, &[]) else {
            return;
        };
        assert_eq!(code, Some(1), "{screen}");
        assert!(
            screen.contains("holds something other than gitignore-sync 9.9.9. It was not run"),
            "{screen}"
        );
        assert_eq!(
            std::fs::read_to_string(target.join("gitignore-sync")).unwrap(),
            there
        );
        assert!(!pnpm.exists(), "pnpm ran");
        assert!(!sb.root.join("home/foreign-ran").exists(), "it was run");
    }
}

/// A link at the target — into the platform package the removal is about
/// to delete, say — is refused even when it leads to the very release.
#[cfg(target_os = "linux")]
#[test]
fn the_switch_refuses_a_link_at_the_target() {
    let sb = Sandbox::new(Release::of("9.9.9"));
    let pnpm = sb.fake("pnpm");
    let target = sb.root.join("home/.local/bin");
    std::fs::create_dir_all(&target).unwrap();
    let elsewhere = sb.root.join("elsewhere");
    std::fs::write(&elsewhere, TARGET_SCRIPT.replace("{VERSION}", "9.9.9")).unwrap();
    std::os::unix::fs::symlink(&elsewhere, target.join("gitignore-sync")).unwrap();
    let Some((code, screen)) = switch(&sb, &target, &[]) else {
        return;
    };
    assert_eq!(code, Some(1), "{screen}");
    assert!(
        screen.contains("is taken by something that is not a plain file"),
        "{screen}"
    );
    assert!(!pnpm.exists(), "pnpm ran");
}

#[cfg(target_os = "linux")]
#[test]
fn the_switch_refuses_when_another_copy_comes_first_on_the_path() {
    let sb = Sandbox::new(Release::of("9.9.9"));
    let pnpm = sb.fake("pnpm");
    let target = sb.root.join("home/.local/bin");
    let earlier = sb.root.join("opt/bin");
    std::fs::create_dir_all(&earlier).unwrap();
    std::fs::write(earlier.join("gitignore-sync"), "#!/bin/sh\necho 1.0.0\n").unwrap();
    make_executable(&earlier.join("gitignore-sync"));
    let Some((code, screen)) = switch(&sb, &target, &[&earlier]) else {
        return;
    };
    assert_eq!(code, Some(1), "{screen}");
    assert!(
        screen.contains("comes before") && screen.contains("would still run after the switch"),
        "{screen}"
    );
    assert!(!target.join("gitignore-sync").exists());
    assert!(!pnpm.exists(), "pnpm ran");
}

/// A switch whose uninstall failed is picked up by the next run: the
/// standalone binary is already there, so only the removal is left.
#[cfg(target_os = "linux")]
#[test]
fn a_switch_resumes_after_a_failed_uninstall() {
    let sb = Sandbox::new(Release::of("9.9.9"));
    let pnpm = sb.fake("pnpm");
    let target = sb.root.join("home/.local/bin");
    std::fs::create_dir_all(&target).unwrap();
    std::fs::write(
        target.join("gitignore-sync"),
        TARGET_SCRIPT.replace("{VERSION}", "9.9.9"),
    )
    .unwrap();
    make_executable(&target.join("gitignore-sync"));
    let Some((code, screen)) = switch(&sb, &target, &[]) else {
        return;
    };
    assert_eq!(code, Some(0), "{screen}");
    // Told by its bytes against the verified release, not by running it.
    assert!(
        screen.contains("~/.local/bin/gitignore-sync already holds 9.9.9"),
        "{screen}"
    );
    assert!(!sb.root.join("home/probe-ran").exists(), "it was run");
    assert_eq!(
        std::fs::read_to_string(pnpm).unwrap(),
        "remove -g @kirchdev/gitignore-sync\n"
    );
    assert!(
        screen.contains("✔ Switched to the standalone binary, version 9.9.9."),
        "{screen}"
    );
}

/// Only the package's own `gis` goes with it. Another package's `gis` in
/// the same node_modules stays reachable: no alias is put in front of it.
#[cfg(target_os = "linux")]
#[test]
fn the_switch_does_not_cover_another_packages_gis() {
    let sb = Sandbox::new(Release::of("9.9.9"));
    sb.fake("pnpm");
    let target = sb.root.join("home/.local/bin");
    let others = sb
        .root
        .join("pnpm/global/v11/abc/node_modules/other-gis/bin");
    std::fs::create_dir_all(&others).unwrap();
    std::fs::write(others.join("gis"), "#!/bin/sh\necho other\n").unwrap();
    make_executable(&others.join("gis"));
    let Some((code, screen)) = switch(&sb, &target, &[&others]) else {
        return;
    };
    assert_eq!(code, Some(0), "{screen}");
    assert!(
        screen.contains("skipped: 'gis' is already taken"),
        "{screen}"
    );
    assert!(target.join("gis").symlink_metadata().is_err());
}

/// pnpm's own `gis` shim goes with the package, so the alias may take its
/// place — unless a foreign `gis` behind it on the PATH would then run, or
/// the file only mentions the package and is no shim of it. A file without
/// the execute bit is no command and takes no name.
#[cfg(target_os = "linux")]
#[test]
fn the_switch_weighs_every_gis_on_the_path() {
    let launcher = "node_modules/@kirchdev/gitignore-sync/npm/gitignore-sync.mjs";
    let pnpm_shim = format!(
        "#!/bin/sh\nbasedir=$(dirname \"$0\")\nexec node \"$basedir/../global/v11/abc/{launcher}\" \"$@\"\n"
    );
    let commented = format!(
        "#!/bin/sh\n# exec node \"$basedir/../global/v11/abc/{launcher}\" \"$@\"\nexec other-tool \"$@\"\n"
    );
    let foreign = "#!/bin/sh\necho other\n";
    // (first gis, later gis and whether it may run, alias expected)
    for (first, later, alias) in [
        (pnpm_shim.as_str(), None, true),
        (pnpm_shim.as_str(), Some((foreign, true)), false),
        (pnpm_shim.as_str(), Some((foreign, false)), true),
        (
            "see node_modules/@kirchdev/gitignore-sync/ for help\n",
            None,
            false,
        ),
        (commented.as_str(), None, false),
    ] {
        let sb = Sandbox::new(Release::of("9.9.9"));
        sb.fake("pnpm");
        let target = sb.root.join("home/.local/bin");
        let pnpm_bin = sb.root.join("pnpm/bin");
        std::fs::create_dir_all(&pnpm_bin).unwrap();
        std::fs::write(pnpm_bin.join("gis"), first).unwrap();
        make_executable(&pnpm_bin.join("gis"));
        if let Some((text, runs)) = later {
            // fakebin comes after the target on the PATH.
            std::fs::write(sb.fakebin.join("gis"), text).unwrap();
            if runs {
                make_executable(&sb.fakebin.join("gis"));
            }
        }
        let Some((code, screen)) = switch(&sb, &target, &[&pnpm_bin]) else {
            return;
        };
        assert_eq!(code, Some(0), "{screen}");
        assert_eq!(
            target.join("gis").symlink_metadata().is_ok(),
            alias,
            "{first:?}, later: {later:?}\n{screen}"
        );
        if !alias {
            assert!(
                screen.contains("skipped: 'gis' is already taken"),
                "{screen}"
            );
        }
    }
}

/// `--format yaml` says what `--json` says, read back.
#[test]
fn self_update_reports_the_same_in_yaml() {
    let sb = Sandbox::new(Release::of("9.9.9"));
    let bin = sb.place(CURL);
    let json = run(sb.command(&bin).args(["self-update", "--json"]));
    let yaml = run(sb.command(&bin).args(["self-update", "--format", "yaml"]));
    assert_eq!(json.status.code(), Some(1));
    assert_eq!(yaml.status.code(), Some(1));
    let json: serde_json::Value = serde_json::from_slice(&json.stdout).unwrap();
    let yaml: serde_json::Value = serde_saphyr::from_str(&out(&yaml)).unwrap();
    assert_eq!(yaml, json);
    assert_eq!(yaml["latest"], "9.9.9");
}
