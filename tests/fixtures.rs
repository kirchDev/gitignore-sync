//! Fixture pairs (`<name>.in` / `<name>.out`): every pair must render byte
//! for byte, and rendering the output again must change nothing.

mod common;

use std::fs;

#[test]
fn every_fixture_pair_renders_and_is_idempotent() {
    let dir = common::shared("fixtures");
    let mut names: Vec<String> = fs::read_dir(&dir)
        .expect("fixtures dir")
        .flatten()
        .filter_map(|e| {
            e.file_name()
                .to_str()?
                .strip_suffix(".in")
                .map(str::to_owned)
        })
        .collect();
    names.sort();
    assert!(!names.is_empty(), "has fixtures to run");

    let mut failures = Vec::new();
    for name in &names {
        let input = fs::read_to_string(dir.join(format!("{name}.in"))).unwrap();
        let expected = fs::read_to_string(dir.join(format!("{name}.out"))).unwrap();
        let once = common::run(&input);
        if once != expected {
            failures.push(format!(
                "{name}: renders\n--- expected\n{expected}--- got\n{once}"
            ));
        }
        if common::run(&once) != once {
            failures.push(format!("{name}: is not idempotent"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
