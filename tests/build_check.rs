mod support;

use std::fs;

use support::*;

#[test]
fn theme_both_cache_check_and_source_staleness() {
    let temp = tmp();
    let root = temp.path();
    docs_fixture(root);
    let assets = root.join("assets");
    let args = ["build", "docs", "-o", "assets", "--theme", "both"];
    run(root, &args)
        .ok()
        .sum("files=3 blocks=3 written=6 cached=0 stale=0 failed=0 updated=0 issues=0");
    let manifest = text(&assets.join(".mermaid-lite.json"));
    assert_eq!(manifest.matches("\"key\"").count(), 6);
    let before = snap(&assets);
    run(root, &args)
        .ok()
        .sum("files=3 blocks=3 written=0 cached=6 stale=0 failed=0 updated=0 issues=0");
    assert_eq!(snap(&assets), before);

    let mut check = args.to_vec();
    check.push("--check");
    let before_check = snap(root);
    run(root, &check)
        .ok()
        .sum("files=3 blocks=3 written=0 cached=6 stale=0 failed=0 updated=0 issues=0");
    assert_eq!(snap(root), before_check);

    let readme = root.join("docs/README.md");
    let original = text(&readme);
    put(&readme, original.replace("A[Start]", "A[Begin]"));
    let before_check = snap(root);
    let output = run(root, &check)
        .diag(1, "[E_STALE]")
        .count("[E_STALE]", 2)
        .sum("files=3 blocks=3 written=0 cached=4 stale=2 failed=0 updated=0 issues=2");
    assert_eq!(snap(root), before_check);
    assert!(output.stderr.contains("README.md:5: [E_STALE] block=1 theme=light"));
    assert!(output.stderr.contains("README.md.001.dark.svg"));

    run(root, &args)
        .ok()
        .sum("files=3 blocks=3 written=2 cached=4 stale=0 failed=0 updated=0 issues=0");

    let mut scaled = check.clone();
    scaled.extend(["--scale", "2"]);
    run(root, &scaled)
        .diag(1, "[E_STALE]")
        .count("[E_STALE]", 6)
        .sum("files=3 blocks=3 written=0 cached=0 stale=6 failed=0 updated=0 issues=6");
}

#[test]
fn manifest_and_export_failures_are_read_only_in_check() {
    let temp = tmp();
    let root = temp.path();
    docs_fixture(root);
    let assets = root.join("assets");
    let build = ["build", "docs", "-o", "assets"];
    let check = ["build", "docs", "-o", "assets", "--check"];
    run(root, &build)
        .ok()
        .sum("files=3 blocks=3 written=3 cached=0 stale=0 failed=0 updated=0 issues=0");

    fs::remove_file(assets.join(".mermaid-lite.json")).unwrap();
    let before = snap(root);
    let output = run(root, &check);
    assert_eq!(snap(root), before);
    output
        .diag(1, "[E_MANIFEST]")
        .count("[E_UNTRACKED]", 3)
        .sum("files=3 blocks=3 written=0 cached=0 stale=3 failed=0 updated=0 issues=4");
    run(root, &build).ok();
    run(root, &check).ok();

    put(&assets.join(".mermaid-lite.json"), b"not json\n");
    let before = snap(root);
    run(root, &check)
        .diag(1, "[E_MANIFEST]")
        .count("[E_UNTRACKED]", 3)
        .sum("files=3 blocks=3 written=0 cached=0 stale=3 failed=0 updated=0 issues=4");
    assert_eq!(snap(root), before);
    let output = run(root, &build)
        .ok()
        .sum("files=3 blocks=3 written=3 cached=0 stale=0 failed=0 updated=0 issues=0");
    assert!(output.stderr.contains("W_MANIFEST"));
    run(root, &check).ok();

    let first = assets.join("README.md.001.light.svg");
    let mut bytes = fs::read(&first).unwrap();
    bytes.push(b' ');
    fs::write(&first, bytes).unwrap();
    fs::remove_file(assets.join("README.md.002.light.svg")).unwrap();
    let before = snap(root);
    run(root, &check)
        .diag(1, "[E_MODIFIED]")
        .count("[E_MISSING]", 1)
        .sum("files=3 blocks=3 written=0 cached=1 stale=2 failed=0 updated=0 issues=2");
    assert_eq!(snap(root), before);

    fs::remove_dir_all(&assets).unwrap();
    let before = snap(root);
    run(root, &check)
        .diag(1, "[E_MANIFEST]")
        .count("[E_MISSING]", 3)
        .sum("files=3 blocks=3 written=0 cached=0 stale=3 failed=0 updated=0 issues=4");
    assert_eq!(snap(root), before);
    assert!(!assets.exists());
}

#[test]
fn check_reports_source_error_without_export_cascades() {
    let temp = tmp();
    let root = temp.path();
    docs_fixture(root);
    let build = ["build", "docs", "-o", "assets"];
    let check = ["build", "docs", "-o", "assets", "--check"];
    run(root, &build).ok();
    let readme = root.join("docs/README.md");
    let original = text(&readme);
    put(
        &readme,
        original.replace("A[Start] --> B{Ready}", "A -->"),
    );
    let before = snap(root);
    let output = run(root, &check)
        .diag(1, "[E_SYNTAX]")
        .sum("files=3 blocks=3 written=0 cached=2 stale=0 failed=1 updated=0 issues=1");
    assert_eq!(snap(root), before);
    assert!(output
        .stderr
        .contains("README.md:7: [E_SYNTAX] block=1 missing target after -->"));
}
