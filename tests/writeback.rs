mod support;

use std::fs;

use support::*;

#[test]
fn writeback_links_are_idempotent_and_check_read_only() {
    let temp = tmp();
    let root = temp.path();
    docs_fixture(root);
    let docs = root.join("docs");
    let args = [
        "build",
        "docs",
        "-o",
        "assets",
        "--theme",
        "both",
        "--write",
    ];
    run(root, &args)
        .ok()
        .sum("files=3 blocks=3 written=6 cached=0 stale=0 failed=0 updated=2 issues=0");
    let readme = text(&docs.join("README.md"));
    assert!(readme.contains("<!-- mermaid-lite:begin -->"));
    assert!(readme.contains("../assets/README.md.001.light.svg"));
    assert!(readme.contains("../assets/README.md.002.dark.svg"));
    let model = text(&docs.join("guide/model.markdown"));
    assert!(model.contains("../../assets/guide/model.markdown.001.light.svg"));
    assert!(model.contains("flowchart LR") || model.contains("classDiagram"));

    let good_readme = text(&docs.join("README.md"));
    let before = snap(&docs);
    run(root, &args)
        .ok()
        .sum("files=3 blocks=3 written=0 cached=6 stale=0 failed=0 updated=0 issues=0");
    assert_eq!(snap(&docs), before);

    let image = "![Mermaid 1 (light)](../assets/README.md.001.light.svg)\n";
    assert!(good_readme.contains(image));
    put(
        &docs.join("README.md"),
        good_readme.replace(image, ""),
    );
    let before = snap(&docs);
    let mut write_check = args.to_vec();
    write_check.push("--check");
    run(root, &write_check)
        .diag(1, "[E_REF]")
        .sum("files=3 blocks=3 written=0 cached=6 stale=0 failed=0 updated=0 issues=1");
    assert_eq!(snap(&docs), before);

    run(root, &args)
        .ok()
        .sum("files=3 blocks=3 written=0 cached=6 stale=0 failed=0 updated=1 issues=0");
    assert_eq!(text(&docs.join("README.md")), good_readme);
}

#[test]
fn crlf_bom_no_final_newline_and_encoded_path() {
    let temp = tmp();
    let root = temp.path();
    let source = "\u{feff}# T\r\n\r\n```mermaid\r\nflowchart LR\r\nA[开始] --> B[结束]\r\n```";
    put(&root.join("docs/空 格.md"), source.as_bytes());
    run(root, &["build", "docs", "-o", "assets", "--write"])
        .ok()
        .sum("files=1 blocks=1 written=1 cached=0 stale=0 failed=0 updated=1 issues=0");
    let updated = fs::read(root.join("docs/空 格.md")).unwrap();
    assert!(updated.starts_with(&[0xef, 0xbb, 0xbf]));
    let updated_text = String::from_utf8(updated).unwrap();
    assert!(updated_text.ends_with("<!-- mermaid-lite:end -->"));
    assert!(!updated_text.replace("\r\n", "").contains('\n'));
    assert!(updated_text.contains(
        "![Mermaid 1 (light)](../assets/%E7%A9%BA%20%E6%A0%BC.md.001.light.svg)"
    ));
    let saved = fs::read(root.join("docs/空 格.md")).unwrap();
    run(root, &["build", "docs", "-o", "assets", "--write"])
        .ok()
        .sum("files=1 blocks=1 written=0 cached=1 stale=0 failed=0 updated=0 issues=0");
    assert_eq!(fs::read(root.join("docs/空 格.md")).unwrap(), saved);
}

#[test]
fn unterminated_managed_marker_aborts_document_rewrite() {
    let temp = tmp();
    let root = temp.path();
    let source = "# x\n\n```mermaid\nflowchart LR\nA\n```\n<!-- mermaid-lite:begin -->";
    put(&root.join("docs/marked.md"), source);
    run(root, &["build", "docs", "-o", "assets", "--write"])
        .diag(1, "[E_MARKER]")
        .sum("files=1 blocks=1 written=1 cached=0 stale=0 failed=0 updated=0 issues=1");
    assert_eq!(text(&root.join("docs/marked.md")), source);
}
