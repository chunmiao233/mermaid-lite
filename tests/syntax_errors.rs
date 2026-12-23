mod support;

use support::*;

#[test]
fn first_error_wins_and_maps_markdown_lines() {
    let temp = tmp();
    let root = temp.path();
    put(
        &root.join("flow.mmd"),
        "flowchart TD\nA -->\n%%{init: x}%%\n",
    );
    let output = run(root, &["render", "flow.mmd", "-o", "out.svg"])
        .diag(
            1,
            "flow.mmd:2: [E_SYNTAX] block=1 missing target after -->",
        )
        .sum("files=1 blocks=1 written=0 cached=0 stale=0 failed=1 updated=0 issues=1");
    assert!(!output.stderr.contains("configuration"));
    put(
        &root.join("doc.md"),
        "# t\n\n```mermaid\nflowchart TD\nA -->\n%%{init: x}%%\n```\n",
    );
    run(root, &["render", "doc.md", "-o", "doc.svg"])
        .diag(
            1,
            "doc.md:5: [E_SYNTAX] block=1 missing target after -->",
        )
        .sum("files=1 blocks=1 written=0 cached=0 stale=0 failed=1 updated=0 issues=1");
}

#[test]
fn documented_syntax_failures_report_codes_and_lines() {
    let temp = tmp();
    let root = temp.path();
    let cases = [
        ("pie.mmd", "pie\n", "[E_TYPE]", "pie.mmd:1:"),
        ("gantt.mmd", "gantt\n", "[E_TYPE]", "gantt.mmd:1:"),
        (
            "empty.md",
            "```mermaid\n```\n",
            "[E_SYNTAX]",
            "empty.md:1:",
        ),
        (
            "fence.md",
            "```mermaid\nflowchart TD\nA\n",
            "[E_FENCE]",
            "fence.md:1:",
        ),
        (
            "sequence.mmd",
            "sequenceDiagram\nparticipant A\nB->>A: hi\n",
            "[E_SYNTAX]",
            "sequence.mmd:3:",
        ),
        (
            "class.mmd",
            "classDiagram\nclass A {\n",
            "[E_SYNTAX]",
            "class.mmd:2:",
        ),
        (
            "chain.mmd",
            "flowchart LR\nA --> B --> C\n",
            "[E_SYNTAX]",
            "chain.mmd:2:",
        ),
    ];
    for (name, source, code, location) in cases {
        put(&root.join(name), source);
        let output = run(root, &["render", name, "-o", "out.svg"]).diag(1, code);
        assert!(
            output.stderr.contains(location),
            "stderr:\n{}",
            output.stderr
        );
    }
}

#[test]
fn block_selection_preserves_existing_output() {
    let temp = tmp();
    let root = temp.path();
    docs_fixture(root);
    run(
        root,
        &["render", "docs/README.md", "--block", "2", "-o", "preview.svg"],
    )
    .ok()
    .sum("files=1 blocks=1 written=1 cached=0 stale=0 failed=0 updated=0 issues=0");
    let before = text(&root.join("preview.svg"));
    run(
        root,
        &["render", "docs/README.md", "--block", "3", "-o", "preview.svg"],
    )
    .diag(1, "[E_BLOCK]");
    assert_eq!(text(&root.join("preview.svg")), before);
}
