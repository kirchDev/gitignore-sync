use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use gitignore_sync::discover::{
    Options, find_gitignores, ignored_directories, is_directory_keeper, skip_directories,
};

fn fresh() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
}

fn write(root: &Path, rel: &str, text: &str) {
    let dir = root.join(rel);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join(".gitignore"), text).unwrap();
}

fn kinds(root: &Path, recursive: bool) -> BTreeMap<String, &'static str> {
    find_gitignores(
        root.to_str().unwrap(),
        &Options {
            recursive,
            ..Options::default()
        },
    )
    .into_iter()
    .map(|f| (f.relative, f.kind.as_str()))
    .collect()
}

fn found(root: &Path) -> Vec<String> {
    find_gitignores(
        root.to_str().unwrap(),
        &Options {
            recursive: true,
            ..Options::default()
        },
    )
    .into_iter()
    .map(|f| f.relative)
    .collect()
}

#[test]
fn recognises_directory_keepers_by_content() {
    assert!(is_directory_keeper("*\n!.gitignore\n"));
    assert!(is_directory_keeper("*\n!.gitignore\n!logo.png\n"));
    assert!(is_directory_keeper("# keep this dir\n\n*\n\n!.gitignore\n"));
    assert!(!is_directory_keeper("*\n"));
    assert!(!is_directory_keeper("node_modules\n*.log\n"));
    assert!(!is_directory_keeper(""));
}

#[test]
fn derives_the_skip_list_from_the_templates() {
    let skip = skip_directories();
    for dir in [
        "node_modules",
        "vendor",
        "dist",
        "coverage",
        "build",
        ".git",
    ] {
        assert!(skip.contains(dir), "{dir}");
    }
    // Never the last segment of a path pattern.
    for dir in ["storage", "hot", "ssr", "schemas"] {
        assert!(!skip.contains(dir), "{dir}");
    }
}

#[test]
fn reads_plain_directory_names_out_of_a_gitignore() {
    let mut skip: Vec<String> = ignored_directories("node_modules\n/.stryker-tmp/\ndist\n")
        .into_iter()
        .collect();
    skip.sort();
    assert_eq!(skip, [".stryker-tmp", "dist", "node_modules"]);
    assert!(
        ignored_directories("# a note\n*.log\n!keep\n/public/build\n[Dd]esktop.ini\n").is_empty()
    );
}

#[test]
fn returns_only_the_root_file_when_not_recursive() {
    let root = fresh();
    write(root.path(), ".", "node_modules\n");
    write(root.path(), "apps/web", "dist\n");
    assert_eq!(
        kinds(root.path(), false),
        BTreeMap::from([(".gitignore".into(), "plain")])
    );
}

#[test]
fn labels_managed_keeper_and_framework_files() {
    let root = fresh();
    write(
        root.path(),
        ".",
        "# region gitignore-sync\n# stacks: core\n# endregion\n",
    );
    write(root.path(), "some/deep/place", "*\n!.gitignore\n");
    write(
        root.path(),
        "storage/framework",
        "compiled.php\nconfig.php\n",
    );
    write(
        root.path(),
        "services/core/storage/framework",
        "compiled.php\n",
    );
    write(root.path(), "database", "*.sqlite*\n");
    write(root.path(), "services/core/database", "*.sqlite*\n");
    write(root.path(), "other", "*.sqlite*\n");
    let k = kinds(root.path(), true);
    assert_eq!(k[".gitignore"], "managed");
    assert_eq!(k["some/deep/place/.gitignore"], "keeper");
    assert_eq!(k["storage/framework/.gitignore"], "framework");
    assert_eq!(k["services/core/storage/framework/.gitignore"], "framework");
    assert_eq!(k["database/.gitignore"], "framework");
    assert_eq!(k["services/core/database/.gitignore"], "framework");
    assert_eq!(k["other/.gitignore"], "plain");
}

#[test]
fn keeps_a_hand_written_database_gitignore_plain() {
    let root = fresh();
    write(root.path(), ".", "node_modules\n");
    write(root.path(), "database", "*.sqlite*\ndumps/\n");
    assert_eq!(kinds(root.path(), true)["database/.gitignore"], "plain");
}

#[test]
fn never_descends_into_dependency_or_build_output() {
    let root = fresh();
    write(root.path(), ".", "node_modules\n");
    write(root.path(), "node_modules/pkg", "whatever\n");
    write(root.path(), "dist", "whatever\n");
    write(root.path(), "vendor/lib", "whatever\n");
    assert_eq!(found(root.path()), [".gitignore"]);
}

#[test]
fn never_descends_into_a_nested_repository() {
    let root = fresh();
    write(root.path(), ".", "node_modules\n");
    write(root.path(), "worktrees/copy", "node_modules\n");
    fs::create_dir_all(root.path().join("worktrees/copy/.git")).unwrap();
    assert_eq!(found(root.path()), [".gitignore"]);
}

#[test]
fn never_descends_into_a_directory_the_repo_itself_ignores() {
    let root = fresh();
    write(root.path(), ".", "node_modules\n/.stryker-tmp/\n");
    write(root.path(), ".stryker-tmp/sandbox-1", "node_modules\n");
    assert_eq!(found(root.path()), [".gitignore"]);
}

#[test]
fn carries_a_subdirectorys_own_ignores_down_with_it() {
    let root = fresh();
    write(root.path(), ".", "node_modules\n");
    write(root.path(), "apps/web", "dist\n.generated\n");
    write(root.path(), "apps/web/.generated/x", "whatever\n");
    assert_eq!(found(root.path()), [".gitignore", "apps/web/.gitignore"]);
}

#[test]
fn recognises_a_region_in_a_cr_only_file_as_managed() {
    let root = fresh();
    write(root.path(), "", "node_modules\n");
    write(
        root.path(),
        "app",
        "# region gitignore-sync\r# stacks: core\r# endregion\r",
    );
    let kinds = kinds(root.path(), true);
    assert_eq!(kinds.get("app/.gitignore"), Some(&"managed"));
}

#[cfg(target_os = "linux")]
#[test]
fn reaches_a_name_that_is_not_utf8_by_its_raw_path_and_marks_it() {
    use std::os::unix::ffi::OsStrExt;
    let root = fresh();
    let raw = root.path().join(std::ffi::OsStr::from_bytes(b"pkg-\xff"));
    fs::create_dir_all(&raw).unwrap();
    fs::write(raw.join(".gitignore"), "# region gitignore-sync\n").unwrap();
    // The lossy spelling of the raw name, a plain file of its own.
    write(root.path(), "pkg-\u{FFFD}", "*.log\n");
    let found: Vec<_> = find_gitignores(
        root.path().to_str().unwrap(),
        &Options {
            recursive: true,
            read_unspellable: true,
            ..Options::default()
        },
    )
    .into_iter()
    .map(|f| (f.relative, f.kind.as_str(), f.unspellable))
    .collect();
    assert_eq!(
        found,
        [
            ("pkg-\\xFF/.gitignore".to_owned(), "managed", true),
            ("pkg-\u{FFFD}/.gitignore".to_owned(), "plain", false),
        ]
    );
}

/// Unread unless asked: what a file below such a name holds cannot change
/// how it is listed.
#[cfg(target_os = "linux")]
#[test]
fn reads_a_file_below_a_name_that_is_not_utf8_only_when_asked() {
    use std::os::unix::ffi::OsStrExt;
    let root = fresh();
    let raw = root.path().join(std::ffi::OsStr::from_bytes(b"pkg-\xff"));
    fs::create_dir_all(&raw).unwrap();
    fs::write(raw.join(".gitignore"), "# region gitignore-sync\n").unwrap();
    let kind = |read_unspellable| {
        find_gitignores(
            root.path().to_str().unwrap(),
            &Options {
                recursive: true,
                read_unspellable,
                ..Options::default()
            },
        )
        .into_iter()
        .map(|f| (f.relative, f.kind.as_str(), f.unspellable))
        .collect::<Vec<_>>()
    };
    assert_eq!(
        kind(false),
        [("pkg-\\xFF/.gitignore".to_owned(), "plain", true)]
    );
    assert_eq!(
        kind(true),
        [("pkg-\\xFF/.gitignore".to_owned(), "managed", true)]
    );
}

/// A refused file is read only for its managed marker: without one it stays
/// plain, whatever it holds and wherever it lies.
#[cfg(target_os = "linux")]
#[test]
fn a_refused_file_without_a_marker_stays_plain_whatever_it_holds() {
    use std::os::unix::ffi::OsStrExt;
    let root = fresh();
    let raw = root.path().join(std::ffi::OsStr::from_bytes(b"pkg-\xff"));
    fs::create_dir_all(&raw).unwrap();
    fs::write(raw.join(".gitignore"), "*\n!.gitignore\n").unwrap();
    write(&raw, "storage/framework", "compiled.php\n");
    write(&raw, "database", "*.sqlite*\n");
    let found: Vec<_> = find_gitignores(
        root.path().to_str().unwrap(),
        &Options {
            recursive: true,
            read_unspellable: true,
            ..Options::default()
        },
    )
    .into_iter()
    .map(|f| (f.relative, f.kind.as_str(), f.unspellable))
    .collect();
    assert_eq!(
        found,
        [
            ("pkg-\\xFF/.gitignore".to_owned(), "plain", true),
            ("pkg-\\xFF/database/.gitignore".to_owned(), "plain", true),
            (
                "pkg-\\xFF/storage/framework/.gitignore".to_owned(),
                "plain",
                true
            ),
        ]
    );
}
