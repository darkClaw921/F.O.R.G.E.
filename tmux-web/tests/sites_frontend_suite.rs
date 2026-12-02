//! Keep the managed Sites UI's behavior checks in the normal Cargo test gate.
use std::process::Command;

#[test]
fn sites_frontend_behavior() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files: Vec<_> = std::fs::read_dir(root.join("tests/frontend"))
        .expect("frontend tests directory")
        .map(|entry| entry.expect("test entry").path())
        .filter(|path| {
            path.file_name()
                .and_then(|s| s.to_str())
                .is_some_and(|s| s.starts_with("sites_") && s.ends_with(".test.mjs"))
        })
        .collect();
    files.sort();
    assert!(files.len() >= 3, "Sites behavior suites are missing");
    for file in files {
        let output = Command::new("node")
            .arg(&file)
            .current_dir(root)
            .output()
            .expect("Node is required for Sites frontend verification");
        assert!(
            output.status.success(),
            "{}\n{}\n{}",
            file.display(),
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }
}
