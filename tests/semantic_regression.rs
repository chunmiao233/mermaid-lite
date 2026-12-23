mod support;

use support::*;

#[test]
fn tabs_preserve_alias_control_frames_and_batch_cache() {
    let temp = tmp();
    let root = temp.path();
    let source = "sequenceDiagram\nparticipant\tWeb\tas\tWeb App\nactor\tUser\nloop\tretry\nWeb->>User: Ping\nalt\tok\nUser-->>Web: Good\nelse\tfail\nUser-->>Web: Bad\nend\nend\n";
    put(&root.join("tabseq.mmd"), source);
    run(root, &["render", "tabseq.mmd", "-o", "seq.svg"]).ok();
    let svg = text(&root.join("seq.svg"));
    for needle in ["Web App", "retry", "ok", "fail", "Good", "Bad", "Ping"] {
        assert!(svg.contains(needle), "missing {needle}");
    }

    let document = format!(
        "```mermaid\n{source}```\n\n```mermaid\nflowchart LR\nA[(Store)] --> B[Use]\n```\n"
    );
    put(&root.join("docs/tab.md"), document);
    run(root, &["build", "docs", "-o", "assets"])
        .ok()
        .sum("files=1 blocks=2 written=2 cached=0 stale=0 failed=0 updated=0 issues=0");
    run(root, &["build", "docs", "-o", "assets", "--check"])
        .ok()
        .sum("files=1 blocks=2 written=0 cached=2 stale=0 failed=0 updated=0 issues=0");
    let cylinder = text(&root.join("assets/tab.md.002.light.svg"));
    assert!(cylinder.contains("Store") && cylinder.contains("Use"));
}

#[test]
fn class_cardinality_and_relation_label_render() {
    let temp = tmp();
    let root = temp.path();
    put(
        &root.join("class-card.mmd"),
        "classDiagram\nclass Animal\nclass Dog\nAnimal \"1\" <|-- \"*\" Dog : owns\n",
    );
    run(root, &["render", "class-card.mmd", "-o", "class-card.svg"]).ok();
    let svg = text(&root.join("class-card.svg"));
    for needle in ["Animal", "Dog", "owns"] {
        assert!(svg.contains(needle), "missing {needle}");
    }
}
