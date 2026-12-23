mod support;

use std::fs;

use support::*;

const FLOW_BLOCK: &str = "```mermaid\nflowchart LR\n    A --> B\n```\n";

#[test]
fn paths_conflicts_and_png_subtree() {
    let temp = tmp();
    let root = temp.path();
    put(&root.join("docs/a.md"), FLOW_BLOCK);
    put(&root.join("docs/b.md"), FLOW_BLOCK);
    fs::create_dir_all(root.join("assets/a.md.001.light.svg")).unwrap();
    run(root, &["build", "docs", "-o", "assets"])
        .diag(3, "[E_IO]")
        .count("[E_IO]", 1)
        .sum("files=2 blocks=2 written=1 cached=0 stale=0 failed=0 updated=0 issues=1");
    assert!(root.join("assets/a.md.001.light.svg").is_dir());
    assert!(root.join("assets/b.md.001.light.svg").is_file());

    let temp = tmp();
    let root = temp.path();
    put(&root.join("docs/A.md"), FLOW_BLOCK);
    put(&root.join("docs/a.md"), FLOW_BLOCK);
    // On case-insensitive filesystems (default APFS/NTFS) A.md and a.md are
    // the same file, so this two-source collision fixture cannot be staged;
    // only run the scenario where the filesystem keeps them distinct.
    let staged = fs::read_dir(root.join("docs")).unwrap().count();
    if staged == 2 {
        run(root, &["build", "docs", "-o", "assets"])
            .diag(3, "[E_COLLISION]")
            .count("[E_COLLISION]", 2)
            .sum("files=2 blocks=2 written=0 cached=0 stale=0 failed=0 updated=0 issues=2");
        assert!(!root.join("assets").exists());
    }

    let temp = tmp();
    let root = temp.path();
    docs_fixture(root);
    let args = ["build", "docs", "-o", "docs/generated", "-f", "png"];
    run(root, &args)
        .ok()
        .sum("files=3 blocks=3 written=3 cached=0 stale=0 failed=0 updated=0 issues=0");
    run(root, &args)
        .ok()
        .sum("files=3 blocks=3 written=0 cached=3 stale=0 failed=0 updated=0 issues=0");
    put(
        &root.join("docs/generated/bad.md"),
        "```mermaid\nflowchart LR\n    A --> B\n",
    );
    run(root, &args)
        .ok()
        .sum("files=3 blocks=3 written=0 cached=3 stale=0 failed=0 updated=0 issues=0");
}
