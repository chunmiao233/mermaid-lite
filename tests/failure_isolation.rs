mod support;

use std::fs;

use support::*;

#[test]
fn failure_isolation_rewrite_and_empty_directory() {
    let temp = tmp();
    let root = temp.path();
    let bad_source = concat!(
        "# bad\n\n",
        "```mermaid\nflowchart TD\nA -->\n```\n\n",
        "```mermaid\nclassDiagram\nclass Ok\n```\n"
    );
    put(&root.join("bad.md"), bad_source);
    put(
        &root.join("good.md"),
        "# good\n\n```mermaid\nsequenceDiagram\n    A->>B: Hi\n```\n",
    );
    let output = run(root, &["build", ".", "-o", "out", "--write"]);
    output
        .diag(1, "[E_SYNTAX]")
        .count("[E_SYNTAX]", 1)
        .sum("files=2 blocks=3 written=2 cached=0 stale=0 failed=1 updated=1 issues=1");
    assert!(output.stderr.contains("bad.md:5: [E_SYNTAX] block=1"));
    assert_eq!(text(&root.join("bad.md")), bad_source);
    assert!(text(&root.join("good.md")).contains("<!-- mermaid-lite:begin -->"));

    put(&root.join("bad.md"), bad_source.replace("A -->", "A --> B"));
    run(root, &["build", ".", "-o", "out", "--write"])
        .ok()
        .sum("files=2 blocks=3 written=1 cached=2 stale=0 failed=0 updated=1 issues=0");
    run(root, &["build", ".", "-o", "out", "--write", "--check"])
        .ok()
        .sum("files=2 blocks=3 written=0 cached=3 stale=0 failed=0 updated=0 issues=0");

    fs::create_dir_all(root.join("empty")).unwrap();
    run(root, &["build", "empty", "-o", "empty-out"])
        .ok()
        .sum("files=0 blocks=0 written=0 cached=0 stale=0 failed=0 updated=0 issues=0");
    assert!(!root.join("empty-out").exists());
}

#[test]
fn render_errors_and_usage_boundaries() {
    let temp = tmp();
    let root = temp.path();
    put(&root.join("flow.mmd"), "flowchart LR\nA\n");
    fs::create_dir_all(root.join("x.svg")).unwrap();
    run(root, &["render", "flow.mmd", "-o", "x.svg"])
        .diag(3, "[E_IO]")
        .sum("files=1 blocks=1 written=0 cached=0 stale=0 failed=0 updated=0 issues=1");

    run(root, &["render", "flow.mmd", "-o", "y.svg", "-f", "png"]).code(2);
    run(root, &["render", "flow.mmd", "-o", "y.svg", "--scale", "0"]).code(2);
    run(root, &["render", "flow.mmd", "-o", "y.svg", "--theme", "both"]).code(2);
    run(root, &["build", "missing", "-o", "out"]).code(3);
    put(&root.join("plain.txt"), "x");
    run(root, &["build", "plain.txt", "-o", "out"]).code(3);
    fs::create_dir_all(root.join("docs")).unwrap();
    run(root, &["build", "docs", "-o", "docs"]).code(2);
    run(
        root,
        &[
            "render",
            "flow.mmd",
            "-o",
            "big.svg",
            "--width",
            "16384",
            "--height",
            "16384",
        ],
    )
    .diag(1, "[E_SIZE]");
    assert!(!root.join("big.svg").exists());

    run(root, &["render", "flow.mmd", "-o", "preserve.svg"])
        .ok();
    let before = fs::read(root.join("preserve.svg")).unwrap();
    put(&root.join("preserve-flow.mmd"), "flowchart LR\nA -->\n");
    run(
        root,
        &["render", "preserve-flow.mmd", "-o", "preserve.svg"],
    )
    .diag(1, "[E_SYNTAX]");
    assert_eq!(fs::read(root.join("preserve.svg")).unwrap(), before);
}
