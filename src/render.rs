use std::{fs, path::{Path, PathBuf}, process::{Command, Output}, sync::atomic::{AtomicU64, Ordering}};
static COUNTER: AtomicU64 = AtomicU64::new(0);
fn temp_dir(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("mermaid-lite-{name}-{}-{}", std::process::id(), COUNTER.fetch_add(1, Ordering::Relaxed)));
    fs::create_dir_all(&path).unwrap(); path
}
fn run(root: &Path, args: &[&str]) -> Output { Command::new(env!("CARGO_BIN_EXE_mermaid-lite")).current_dir(root).args(args).output().unwrap() }
fn stdout(output: &Output) -> String { String::from_utf8_lossy(&output.stdout).into_owned() }
fn stderr(output: &Output) -> String { String::from_utf8_lossy(&output.stderr).into_owned() }
fn png_size(path: &Path) -> (u32, u32) {
    let bytes = fs::read(path).unwrap(); assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
    (u32::from_be_bytes(bytes[16..20].try_into().unwrap()), u32::from_be_bytes(bytes[20..24].try_into().unwrap()))
}
#[test]
fn renders_diagrams_and_png() {
    let root = temp_dir("examples");
    fs::write(root.join("flow.mmd"), "flowchart LR\n    A[Start] --> B{Ready}\n    B -->|yes| C[Ship]\n    B -->|no| D[Wait]\n").unwrap();
    fs::write(root.join("sequence.mmd"), "sequenceDiagram\n    participant Client\n    participant Server\n    Client->>Server: Request\n    Server-->>Client: Response\n").unwrap();
    fs::write(root.join("class.mmd"), "classDiagram\n    class Animal {\n        +String name\n        +speak()\n    }\n    class Dog\n    Animal <|-- Dog\n").unwrap();
    let output = run(&root, &["render", "flow.mmd", "-o", "out/flow.svg"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let flow = fs::read_to_string(root.join("out/flow.svg")).unwrap();
    for text in ["Start", "Ready", "Ship", "Wait", "yes", "no"] { assert!(flow.contains(text)); }
    let output = run(&root, &["render", "sequence.mmd", "-o", "out/sequence.svg", "--theme", "dark"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let sequence = fs::read_to_string(root.join("out/sequence.svg")).unwrap();
    assert!(sequence.contains("Request") && sequence.contains("Response") && sequence.contains("#1f2020"));
    let output = run(&root, &["render", "class.mmd", "-o", "out/class.svg", "--width", "640"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let class = fs::read_to_string(root.join("out/class.svg")).unwrap();
    assert!(class.contains("width=\"640\"") && class.contains("Animal") && class.contains("speak"));
    let output = run(&root, &["render", "flow.mmd", "-o", "out/flow.png", "--width", "400", "--height", "300", "--scale", "2", "--background", "transparent"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(png_size(&root.join("out/flow.png")), (800, 600));
    let _ = fs::remove_dir_all(root);
}
#[test]
fn build_cache_check_and_writeback() {
    let root = temp_dir("build");
    fs::create_dir_all(root.join("docs/guide")).unwrap();
    fs::write(root.join("docs/README.md"), "# Release\n\nintro\n\n```mermaid\nflowchart LR\n    A[Start] --> B[Done]\n```\n\n```bash\necho ok\n```\n\n```mermaid\nsequenceDiagram\n    A->>B: Request\n    B-->>A: Response\n```\n").unwrap();
    fs::write(root.join("docs/guide/model.markdown"), "# Model\n\n~~~ MeRmAid title\nclassDiagram\n    class Animal\n    class Dog\n    Animal <|-- Dog\n~~~\n").unwrap();
    fs::write(root.join("docs/guide/faq.md"), "# FAQ\n\n````text\n```mermaid\nflowchart LR\nA\n```\n````\n").unwrap();
    fs::write(root.join("docs/guide/raw.mmd"), "flowchart LR\nA\n").unwrap();
    let base = ["build", "docs", "-o", "assets", "--theme", "both"];
    let output = run(&root, &base);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(stdout(&output).trim(), "files=3 blocks=3 written=6 cached=0 stale=0 failed=0 updated=0 issues=0");
    let manifest = fs::read_to_string(root.join("assets/.mermaid-lite.json")).unwrap();
    assert_eq!(manifest.matches("\"key\"").count(), 6);
    let output = run(&root, &base);
    assert_eq!(output.status.code(), Some(0));
    assert!(stdout(&output).contains("written=0 cached=6 stale=0"));
    let readme_path = root.join("docs/README.md");
    let original = fs::read_to_string(&readme_path).unwrap();
    fs::write(&readme_path, original.replace("intro", "description")).unwrap();
    let output = run(&root, &base);
    assert!(stdout(&output).contains("written=0 cached=6"));
    let original = fs::read_to_string(&readme_path).unwrap();
    fs::write(&readme_path, original.replace("Start", "Begin")).unwrap();
    let output = run(&root, &base);
    assert!(stdout(&output).contains("written=2 cached=4"));
    let mut with_write = base.to_vec(); with_write.push("--write");
    let output = run(&root, &with_write);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert!(stdout(&output).contains("cached=6") && stdout(&output).contains("updated=2"));
    let readme = fs::read_to_string(&readme_path).unwrap();
    assert!(readme.contains("<!-- mermaid-lite:begin -->") && readme.contains("../assets/README.md.001.light.svg"));
    let model = fs::read_to_string(root.join("docs/guide/model.markdown")).unwrap();
    assert!(model.contains("../../assets/guide/model.markdown.001.light.svg"));
    let output = run(&root, &with_write);
    assert!(stdout(&output).contains("updated=0"));
    let mut write_check = with_write.clone(); write_check.push("--check");
    let output = run(&root, &write_check);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    fs::write(&readme_path, readme.replace("Begin", "Start")).unwrap();
    let mut check = base.to_vec(); check.push("--check");
    let output = run(&root, &check);
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("E_STALE"));
    let _ = fs::remove_dir_all(root);
}
#[test]
fn failures_isolation_and_cli_errors() {
    let root = temp_dir("failures");
    fs::write(root.join("bad.md"), "# bad\n\n```mermaid\nflowchart TD\nA -->\n```\n\n```mermaid\nclassDiagram\nclass Ok\n```\n").unwrap();
    fs::write(root.join("good.md"), "# good\n\n```mermaid\nsequenceDiagram\n    A->>B: Hi\n```\n").unwrap();
    let output = run(&root, &["build", ".", "-o", "out", "--write"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("bad.md:5: [E_SYNTAX] block=1"));
    let summary = stdout(&output);
    assert!(summary.contains("written=2") && summary.contains("failed=1") && summary.contains("updated=1"));
    assert_eq!(fs::read_to_string(root.join("bad.md")).unwrap(), "# bad\n\n```mermaid\nflowchart TD\nA -->\n```\n\n```mermaid\nclassDiagram\nclass Ok\n```\n");
    assert!(fs::read_to_string(root.join("good.md")).unwrap().contains("<!-- mermaid-lite:begin -->"));
    fs::write(root.join("flow.mmd"), "flowchart LR\nA\n").unwrap();
    assert_eq!(run(&root, &["render", "flow.mmd", "-o", "x.svg", "-f", "png"]).status.code(), Some(2));
    assert_eq!(run(&root, &["render", "flow.mmd", "-o", "x.svg", "--scale", "0"]).status.code(), Some(2));
    assert_eq!(run(&root, &["render", "flow.mmd", "-o", "x.svg", "--theme", "both"]).status.code(), Some(2));
    assert_eq!(run(&root, &["build", "missing", "-o", "out"]).status.code(), Some(3));
    assert_eq!(run(&root, &["render", "flow.mmd", "-o", "big.svg", "--width", "16384", "--height", "16384"]).status.code(), Some(1));
    fs::create_dir_all(root.join("empty")).unwrap();
    let output = run(&root, &["build", "empty", "-o", "empty-out"]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(stdout(&output).trim(), "files=0 blocks=0 written=0 cached=0 stale=0 failed=0 updated=0 issues=0");
    assert!(!root.join("empty-out").exists());
    let _ = fs::remove_dir_all(root);
}
