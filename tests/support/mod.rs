#![allow(dead_code, unused_imports)]

use std::{
    fs,
    path::Path,
    process::Command,
    time::SystemTime,
};

pub struct Cli {
    status: i32,
    pub stdout: String,
    pub stderr: String,
}

pub fn tmp() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
}

pub fn run(root: &Path, args: &[&str]) -> Cli {
    let output = Command::new(env!("CARGO_BIN_EXE_mermaid-lite"))
        .current_dir(root)
        .args(args)
        .output()
        .unwrap();
    Cli {
        status: output.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
    }
}

impl Cli {
    pub fn code(self, expected: i32) -> Self {
        assert_eq!(
            self.status, expected,
            "stdout:\n{}\nstderr:\n{}",
            self.stdout, self.stderr
        );
        self
    }

    pub fn ok(self) -> Self {
        self.code(0)
    }

    pub fn sum(self, expected: &str) -> Self {
        assert_eq!(
            self.stdout.trim(),
            expected,
            "stderr:\n{}",
            self.stderr
        );
        self
    }

    pub fn count(self, needle: &str, count: usize) -> Self {
        assert_eq!(
            self.stderr.matches(needle).count(),
            count,
            "stderr:\n{}",
            self.stderr
        );
        self
    }

    pub fn diag(&self, expected: i32, needle: &str) -> Self {
        let output = Self {
            status: self.status,
            stdout: self.stdout.clone(),
            stderr: self.stderr.clone(),
        }
        .code(expected);
        assert!(
            output.stderr.contains(needle),
            "stderr:\n{}",
            output.stderr
        );
        output
    }
}

pub fn put(path: &Path, data: impl AsRef<[u8]>) {
    if let Some(parent) = path.parent().filter(|parent| !parent.as_os_str().is_empty()) {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, data).unwrap();
}

pub fn text(path: &Path) -> String {
    fs::read_to_string(path).unwrap()
}

pub fn png_size(path: &Path) -> (u32, u32) {
    let bytes = fs::read(path).unwrap();
    assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
    (
        u32::from_be_bytes(bytes[16..20].try_into().unwrap()),
        u32::from_be_bytes(bytes[20..24].try_into().unwrap()),
    )
}

pub fn snap(root: &Path) -> Vec<(String, bool, Vec<u8>, Option<SystemTime>)> {
    fn walk(
        base: &Path,
        dir: &Path,
        output: &mut Vec<(String, bool, Vec<u8>, Option<SystemTime>)>,
    ) {
        for entry in fs::read_dir(dir).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            let rel = path
                .strip_prefix(base)
                .unwrap()
                .to_string_lossy()
                .replace(std::path::MAIN_SEPARATOR, "/");
            let metadata = entry.metadata().unwrap();
            let modified = metadata.modified().ok();
            if metadata.is_dir() {
                // Directory mtimes are not a reliable read-only signal on
                // Windows (NTFS bumps them without any entry changing), so
                // only file contents/mtimes are compared for directories'
                // entries; the directory set itself is still compared.
                output.push((rel, true, Vec::new(), None));
                walk(base, &path, output);
            } else {
                output.push((rel, false, fs::read(&path).unwrap(), modified));
            }
        }
    }
    let mut output = Vec::new();
    walk(root, root, &mut output);
    output.sort_by(|left, right| left.0.cmp(&right.0));
    output
}

pub fn docs_fixture(root: &Path) {
    put(
        &root.join("docs/README.md"),
        r#"# Release flow

Run the diagrams below.

```mermaid
flowchart LR
    A[Start] --> B{Ready}
    B -->|yes| C[Ship]
    B -->|no| D[Wait]
```

```bash
echo ok
```

```mermaid
sequenceDiagram
    participant Client
    participant Server
    Client->>Server: Request
    Server-->>Client: Response
```
"#,
    );
    put(
        &root.join("docs/guide/model.markdown"),
        r#"# Model

~~~ MeRmAId title="model"
classDiagram
    class Animal {
        +String name
        +speak()
    }
    class Dog
    Animal <|-- Dog
~~~
"#,
    );
    put(
        &root.join("docs/guide/faq.md"),
        r#"# FAQ

````text
```mermaid
flowchart LR
    A[Example] --> B[Ignored]
```
````
"#,
    );
    put(&root.join("docs/guide/raw.mmd"), "flowchart LR\nA\n");
}
