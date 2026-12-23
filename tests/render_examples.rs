mod support;

use support::*;

#[test]
fn renders_three_diagram_types_and_png_canvas() {
    let temp = tmp();
    let root = temp.path();
    put(
        &root.join("flow.mmd"),
        "flowchart LR\n    A[Start] --> B{Ready}\n    B -->|yes| C[Ship]\n    B -->|no| D[Wait]\n",
    );
    put(
        &root.join("sequence.mmd"),
        "sequenceDiagram\n    participant Client\n    participant Server\n    Client->>Server: Request\n    Server-->>Client: Response\n",
    );
    put(
        &root.join("class.mmd"),
        "classDiagram\n    class Animal {\n        +String name\n        +speak()\n    }\n    class Dog\n    Animal <|-- Dog\n",
    );
    run(root, &["render", "flow.mmd", "-o", "out/flow.svg"]).ok();
    let flow = text(&root.join("out/flow.svg"));
    assert!(flow.contains("<svg"));
    for needle in ["Start", "Ready", "Ship", "Wait", "yes", "no"] {
        assert!(flow.contains(needle));
    }
    run(
        root,
        &[
            "render",
            "sequence.mmd",
            "-o",
            "out/sequence.svg",
            "--theme",
            "dark",
        ],
    )
    .ok();
    let sequence = text(&root.join("out/sequence.svg"));
    assert!(sequence.contains("#1f2020"));
    assert!(sequence.contains("Request") && sequence.contains("Response"));
    run(
        root,
        &["render", "class.mmd", "-o", "out/class.svg", "--width", "640"],
    )
    .ok();
    let class = text(&root.join("out/class.svg"));
    assert!(class.contains("width=\"640\""));
    for needle in ["Animal", "Dog", "name", "speak"] {
        assert!(class.contains(needle));
    }

    run(
        root,
        &[
            "render",
            "flow.mmd",
            "-o",
            "out/flow.png",
            "--width",
            "400",
            "--height",
            "300",
            "--scale",
            "2",
            "--background",
            "transparent",
        ],
    )
    .ok();
    assert_eq!(png_size(&root.join("out/flow.png")), (800, 600));

    run(
        root,
        &[
            "render",
            "flow.mmd",
            "-o",
            "out/bg.svg",
            "--width",
            "400",
            "--height",
            "300",
            "--scale",
            "2",
            "--background",
            "#123456",
        ],
    )
    .ok();
    let bg = text(&root.join("out/bg.svg"));
    assert!(bg.contains("width=\"800\"") && bg.contains("height=\"600\""));
    assert!(bg.contains("fill=\"#123456\""));
}
