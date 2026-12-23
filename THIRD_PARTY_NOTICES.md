# Third-Party Notices

`mermaid-lite` is distributed under the terms of its own repository license. This file summarizes the third-party components used by the project and the licenses under which they are made available. Exact resolved versions are recorded in `Cargo.lock`.

## Direct Rust dependencies

| Component | Version / constraint | License | Notes |
| --- | --- | --- | --- |
| `mermaid-rs-renderer` | `=0.3.1` | MIT | Locked to 0.3.1; default features disabled; upstream `cli` and `png` features are not enabled. |
| `resvg` | `=0.47.0` | MPL-2.0 | Locked to 0.47.0; default features disabled; only `text` feature enabled. Used unmodified as a dependency; corresponding source is available from the published crate and upstream project. |
| `clap` | `4.5` (resolved in `Cargo.lock`) | MIT OR Apache-2.0 | CLI parsing. |
| `regex` | `1` (resolved in `Cargo.lock`) | MIT OR Apache-2.0 | Regular-expression support. |
| `serde` | `1` (resolved in `Cargo.lock`) | MIT OR Apache-2.0 | Serialization framework. |
| `serde_json` | `1` (resolved in `Cargo.lock`) | MIT OR Apache-2.0 | JSON serialization and parsing. |
| `sha2` | `0.10` (resolved in `Cargo.lock`) | MIT OR Apache-2.0 | SHA-256 hashing. |
| `tempfile` | `3` (resolved in `Cargo.lock`) | MIT OR Apache-2.0 | Temporary-file handling. |
| `tiny-skia` | `0.11` (resolved in `Cargo.lock`) | BSD-3-Clause | Raster canvas allocation and PNG encoding. |
| `walkdir` | `2` (resolved in `Cargo.lock`) | Unlicense OR MIT | Recursive directory traversal. |

## Transitive dependencies

The complete set of transitive dependencies, including their resolved versions, is recorded in `Cargo.lock`. License expressions for all direct and transitive packages can be inspected with:

```sh
cargo metadata --format-version 1 --locked
```

Redistributions of binaries must preserve all notices and license texts required by the applicable third-party licenses.

## Embedded font

| Component | Version | License | Location |
| --- | --- | --- | --- |
| Noto Sans SC variable font (`NotoSansSC[wght].ttf`) | Google Fonts Noto Sans SC variable font | SIL Open Font License 1.1 | `assets/fonts/NotoSansSC[wght].ttf` |

The full license text is shipped at `assets/fonts/OFL.txt`. The font is embedded in the compiled binary for SVG/PNG text rendering. Its SHA-256 is:

```text
a3041811a78c361b1de50f953c805e0244951c21c5bd412f7232ef0d899af0da
```

## Notes on use

- `mermaid-rs-renderer` is used only through its Rust library interface.
- `resvg` and `tiny-skia` are used programmatically. The project does not invoke external renderers, browsers, Node.js, or command-line converters.
- This notice is provided for attribution and license-compliance convenience and does not replace the full license texts distributed with the respective packages.
