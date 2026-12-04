//! The npm wrapper, run by Node over a hand-built node_modules. Skipped where
//! no `node` is on the PATH.

use std::path::Path;
use std::process::Command;

use gitignore_sync::VERSION;

fn node_key() -> String {
    let os = match std::env::consts::OS {
        "macos" => "darwin",
        other => other,
    };
    let cpu = match std::env::consts::ARCH {
        "x86_64" => "x64",
        "aarch64" => "arm64",
        other => other,
    };
    format!("{os}-{cpu}")
}

fn has_node() -> bool {
    Command::new("node").arg("--version").output().is_ok()
}

/// A project with the wrapper at `wrapper_version` and the platform package
/// at `platform_version`, side by side as a flat layout puts them.
fn project(root: &Path, wrapper_version: &str, platform_version: &str) -> std::path::PathBuf {
    let scope = root.join("node_modules/@kirchdev");
    let wrapper = scope.join("gitignore-sync");
    std::fs::create_dir_all(wrapper.join("bin")).unwrap();
    std::fs::write(
        wrapper.join("package.json"),
        format!(
            r#"{{"name":"@kirchdev/gitignore-sync","version":"{wrapper_version}","type":"module"}}"#
        ),
    )
    .unwrap();
    let shim = wrapper.join("bin/gitignore-sync.mjs");
    std::fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("npm/gitignore-sync.mjs"),
        &shim,
    )
    .unwrap();
    let name = format!("gitignore-sync-{}", node_key());
    let platform = scope.join(&name);
    std::fs::create_dir_all(platform.join("bin")).unwrap();
    std::fs::write(
        platform.join("package.json"),
        format!(r#"{{"name":"@kirchdev/{name}","version":"{platform_version}"}}"#),
    )
    .unwrap();
    std::fs::copy(
        env!("CARGO_BIN_EXE_gitignore-sync"),
        platform.join("bin/gitignore-sync"),
    )
    .unwrap();
    shim
}

fn run(shim: &Path) -> std::process::Output {
    for _ in 0..50 {
        match Command::new("node")
            .arg(shim)
            .arg("--version")
            .env("GITIGNORE_SYNC_NO_UPDATE_CHECK", "1")
            .output()
        {
            Ok(out) if String::from_utf8_lossy(&out.stderr).contains("ETXTBSY") => {
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            other => return other.unwrap(),
        }
    }
    panic!("the binary stayed busy");
}

#[test]
fn runs_the_platform_binary_of_its_own_version() {
    if !has_node() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let shim = project(dir.path(), VERSION, VERSION);
    let out = run(&shim);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout), format!("{VERSION}\n"));
}

#[test]
fn refuses_a_platform_package_of_another_version() {
    if !has_node() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let shim = project(dir.path(), "0.7.0", "0.6.0");
    let out = run(&shim);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(String::from_utf8_lossy(&out.stdout), "");
    let key = node_key();
    assert_eq!(
        String::from_utf8_lossy(&out.stderr),
        format!(
            "✖ @kirchdev/gitignore-sync@0.7.0 found @kirchdev/gitignore-sync-{key}@0.6.0 instead of @kirchdev/gitignore-sync-{key}@0.7.0. Reinstall @kirchdev/gitignore-sync so the two match.\n"
        )
    );
}
