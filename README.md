# mermaid-lite

**Render Mermaid diagrams without a browser. No Node. No Chromium.**

`mermaid-lite` is a single-binary Rust CLI for READMEs, technical documentation, and CI. It renders a deliberately bounded Mermaid subset to SVG or PNG, builds whole Markdown trees incrementally, verifies committed exports read-only, and can maintain image references next to source fences.

Only three diagram families and a bounded, single-level grammar are supported; this is not full Mermaid compatibility. See [Supported subset and unsupported syntax](#supported-subset-and-unsupported-syntax).

| | mermaid-lite v1 | Browser/Node Mermaid tooling |
| --- | --- | --- |
| Runtime | One native binary; no external process | Node, browser, or Chromium stack |
| Directory build | Recursive, per-block, dual theme, manifest-backed | Usually one diagram at a time |
| CI | Read-only `--check`; hits skip layout and rasterization | Re-render/compare or custom scripts |
| Compatibility | Strict `flowchart`/`graph`, `sequenceDiagram`, and `classDiagram` subset; see [Supported subset and unsupported syntax](#supported-subset-and-unsupported-syntax) | Broader Mermaid surface |

- **No silent fallback for unsupported syntax.** Unsupported diagram types and out-of-subset grammar are rejected with line-accurate diagnostics.
- **Incremental by content and parameters.** A committed manifest records a normalized-source/parameter key and the final image SHA-256. Hits do not run layout or write files.
- **Read-only CI verification.** `--check` reports missing, untracked, stale, or modified exports without creating directories, caches, or temporary files.
- **Repeatable managed writeback.** `--write` refreshes image references immediately after Mermaid fences while preserving the rest of the Markdown bytes.

## Install

Prebuilt archives are named `mermaid-lite-<version>-<target>.tar.gz` on Unix and `mermaid-lite-<version>-<target>.zip` on Windows, with matching `.sha256` files.

One-line prebuilt installation with `cargo-binstall`:

```sh
cargo binstall --locked mermaid-lite
```

Alternatively, download the archive for `x86_64-unknown-linux-gnu`, `aarch64-apple-darwin`, or `x86_64-pc-windows-msvc` from GitHub Releases and place `mermaid-lite` on `PATH`. To build from source with stable Rust supporting the 2024 edition:

```sh
cargo build --release --locked
```

The `Cargo.lock` is committed; use `--locked` for reproducible builds.

## Quick start

```sh
# Single diagram to SVG
mermaid-lite render flow.mmd -o out/flow.svg

# Single diagram to PNG: 400x300 CSS px, scale 2 -> 800x600 RGBA, transparent
mermaid-lite render flow.mmd -o out/flow.png --width 400 --height 300 --scale 2 --background transparent

# Build all Markdown under docs with light and dark exports
mermaid-lite build docs -o assets --theme both

# Update managed Markdown image references, then verify them in CI
mermaid-lite build docs -o assets --theme both --write
mermaid-lite build docs -o assets --theme both --check --write
```

### Supported subset and unsupported syntax

Only `flowchart`/`graph`, `sequenceDiagram`, and `classDiagram` are supported. The three-row table below is a quick comparison; each row links to the full whitelist in [Supported syntax boundary](#supported-syntax-boundary).

| Diagram | Supported forms | Copyable short example | Common rejections |
| --- | --- | --- | --- |
| Flowchart | `flowchart`/`graph` (`TD`, `TB`, `BT`, `LR`, `RL`); nodes and two-endpoint edges; `-->` edge labels; flat `subgraph ID` ... `end`; cylinder `ID[(TEXT)]`. [Full rules](#flowchart) | <code>flowchart LR<br>A[Start] --&gt; B{Ready}<br>subgraph Backend<br>C[(Database)]<br>end</code> | Nested subgraphs; titled or directed subgraphs; groups used as edge endpoints; chains or bidirectional edges; icons and other shapes. |
| Sequence | `participant ID`, `participant ID as TEXT`, `actor ID`; `A->>B: TEXT` and `B-->>A: TEXT`; flat `alt`/`else` and `loop` blocks. [Full rules](#sequence) | <code>sequenceDiagram<br>participant API as Web App<br>actor User<br>User-&gt;&gt;API: Request<br>alt ready<br>API--&gt;&gt;User: OK<br>else retry<br>API--&gt;&gt;User: Wait<br>end</code> | `actor ID as TEXT`; quoted or empty aliases; declarations after messages or blocks; nested blocks; `opt`, `par`, or `critical`; multiple `else`; empty branches; notes, activation, `autonumber`, and other arrows. |
| Class | `class ID` declarations and bodies; <code>A &lt;&#124;-- B</code>, <code>A --&gt; B</code>, <code>A *-- B</code>, <code>A o-- B</code>, optional `: TEXT`; two-ended quoted cardinality on `-->` only. [Full rules](#class) | <code>classDiagram<br>class Animal {<br>+String name<br>+speak()<br>}<br>class Dog<br>Owner "1" --&gt; "*" Animal : owns<br>Animal &lt;&#124;-- Dog</code> | One-sided, unquoted, or out-of-set cardinality; cardinality on inheritance, composition, or aggregation; new relation symbols; generics, parameterized methods, return types; nested classes or namespaces. |

Only these three diagram families are accepted; every other diagram header reports `E_TYPE`. Grouping and control constructs are single-level: flowchart `subgraph` blocks may be flat siblings but may not nest; sequence `alt`/`else`/`loop` blocks may be sequential but may not nest, and each `alt` has at most one `else`; class bodies do not nest.

`participant ID as TEXT` assigns a display alias to the lifeline identified by `ID`. Message endpoints use only `ID`, never the alias, so an alias never creates an additional lifeline. `actor ID` has no alias form; actor and participant declarations share one case-sensitive ID set and declaration order. `actor` uses the pinned renderer's native actor-box appearance; no separate stick-figure glyph is required.

In class diagrams, multiplicity is accepted only in the two-ended form `A "M" --> "N" B`, optionally followed by `: TEXT`. Both ends must use ASCII double quotes, and each value must be exactly `1`, `*`, `0..1`, `0..*`, or `1..*`. The left value applies to `A`, the right value to `B`, and whitespace is required between a class name and its adjacent quote. One-sided, unquoted, or other values, and cardinalities on inheritance, composition, or aggregation, are rejected.

A rejection that names the unsupported construct and its correction scope looks like this:

```text
bad.mmd:3: [E_SYNTAX] block=1 unsupported sequence construct 'opt': only alt and loop blocks are supported
```

For the source line `opt ready`, replace it with `alt ready` (or `loop ready`) and keep the closing `end`. If an alternative branch is needed, add exactly one `else TEXT` followed by at least one message.

### Single diagram

`render` accepts one ordinary `.mmd`, `.md`, or `.markdown` file (ASCII case-insensitive). A `.mmd` file is one diagram; a Markdown file uses `--block N` (default `1`) to choose one Mermaid fence. It does not read or write the batch manifest and does not modify the source.

```mermaid
flowchart LR
    A[Start] --> B{Ready}
    B -->|yes| C[Ship]
    B -->|no| D[Wait]
```

### Directory build

`build` recursively selects ordinary `.md` and `.markdown` files under `ROOT` (case-insensitive extensions), skips symlinks and directories named `.git`, `node_modules`, and `target`, and skips the output subtree. Hidden files are processed normally; `.gitignore` is not consulted. `.mmd` files are not read in directory mode.

Output paths are:

```text
DIR/<source relative parent>/<full filename>.<block>.<theme>.<format>
```

For example, `docs/guide/api.md` block 2 with both themes produces `assets/guide/api.md.002.light.svg` and `assets/guide/api.md.002.dark.svg`. Block numbers are one-based, include empty or invalid Mermaid blocks, and are left-padded to at least three digits. Old files with no current source are not deleted.

A build with no selected Markdown or no Mermaid blocks succeeds with a zero-block summary and does not create an output directory. A single failed diagram or theme does not stop later blocks or other documents.

### Writeback before and after

With `--write`, the original Mermaid fence and source are preserved. A managed section is inserted immediately after the closing fence. For `docs/guide/api.md`, output root `assets`, and dual theme:

Before:

````markdown
```mermaid
flowchart LR
    A[Start] --> B[Ship]
```
````

After:

````markdown
```mermaid
flowchart LR
    A[Start] --> B[Ship]
```

<!-- mermaid-lite:begin -->

![Mermaid 1 (light)](../../assets/guide/api.md.001.light.svg)

![Mermaid 1 (dark)](../../assets/guide/api.md.001.dark.svg)

<!-- mermaid-lite:end -->
````

The marker lines are top-level and must form a complete section immediately adjacent to the closing fence. A single-theme build keeps only the corresponding image line. Re-running replaces the whole managed section in place and preserves all other bytes, BOM, and whether the file ended with a newline. Image paths are relative from the source file's parent directory, use `/`, and percent-encode path components except ASCII letters, digits, `.`, `_`, `-`, and `~`; `..` is preserved. An isolated, nested, or incomplete marker section reports `E_MARKER` and the document is not modified. A document is not rewritten at all if any of its diagrams or themes fail.

### Commit the manifest with the images

The only project cache is `DIR/.mermaid-lite.json`, alongside the images. Commit it with the generated images. Do not commit temporary files or per-machine caches.

The manifest contains `schema` (`1`) and `entries`, sorted by output-relative path. Each entry records:

- `key`: SHA-256 of a compact JSON array containing, in order, schema `1`, the CLI package version, engine version `0.3.1`, `resvg` version `0.47.0`, the embedded font SHA-256, the normalized source text, format, the actual single theme, width or `0`, height or `0`, `scale * 1000` as an integer, and the lower-case background value (`transparent` or `#rrggbb`).
- `sha256`: SHA-256 of the final image bytes.

Source normalization removes a leading BOM, normalizes CRLF to LF, applies fence indentation removal, and removes exactly one trailing LF. Comments, blank lines, and other whitespace are retained. Paths and block numbers are not part of the key.

An output is a cache hit only when the target exists, a manifest record exists, the key matches, and the on-disk image hash matches. Timestamps never trigger a rebuild. Normal builds keep unrelated manifest records, remove the record for a failed target while leaving any old image untouched, update the record after a successful atomic replacement, and write the manifest once at the end only if its bytes changed.

## CI

Commit every expected image and `.mermaid-lite.json` in the output directory. CI does not need to run a normal build first:

```sh
mermaid-lite build docs -o assets --check
```

If `--write` managed references are part of the contract, also verify them:

```sh
mermaid-lite build docs -o assets --check --write
```

`--check` is strictly read-only: it never creates the output directory, temporary files, cache files, or Markdown references. For each expected target it reports the first failure in order:

- `E_MISSING` — file does not exist.
- `E_UNTRACKED` — no trustworthy manifest record.
- `E_STALE` — key does not match current source/parameters/version.
- `E_MODIFIED` — disk bytes do not match the recorded SHA-256.

A missing, unparsable, invalid, or unsupported manifest is treated as empty and reported once as `E_MANIFEST` when expected targets exist. A source syntax error reports only the source problem and does not cascade into export errors. With `--write`, missing or mismatched managed references report `E_REF` and are not repaired. All issues are listed before exit.

CI proves that the current source passes syntax validation and that committed images match the successful compilation record for the same version and parameters. It does not re-run layout and does not defend against someone forging both an image and its manifest entry.

## CLI reference

| Argument | Commands | Behavior |
| --- | --- | --- |
| `INPUT` | `render` | Required ordinary file with `.mmd`, `.md`, or `.markdown` suffix. |
| `ROOT` | `build` | Required existing directory. `.mmd` is ignored. |
| `-o, --output PATH` | both | Required. Single output file for `render` (must end in `.svg` or `.png`); output directory for `build`. |
| `--block N` | `render` | Markdown only; one-based decimal integer, default `1`. Missing or out-of-range block reports `E_BLOCK`; invalid for `.mmd`. |
| `-f, --format svg\|png` | both | `render` defaults from the output suffix and rejects a mismatch; `build` defaults to `svg`. One format per build. |
| `--theme light\|dark\|both` | both | Default `light`. `both` is valid only for `build` and emits light then dark. |
| `--width W` | both | Optional CSS px, decimal integer `1`–`16384`. |
| `--height H` | both | Optional CSS px, decimal integer `1`–`16384`; may be combined with width. |
| `--scale S` | both | Default `1`; range `0.1`–`8`; decimal with at most three fractional digits; no exponent, `NaN`, or infinity. |
| `--background COLOR` | both | `transparent` or `#RRGGBB`; default is the selected theme background. |
| `--write` | `build` | Default off. Updates managed Markdown references. With `--check`, verifies them only. |
| `--check` | `build` | Default off. Read-only verification; creates nothing. |
| `-h, --help` | root/subcommands | Prints English help to stdout and exits `0`. |
| `-V, --version` | root | Prints the name and package version to stdout and exits `0`. |

Option names and enum values are case-sensitive. Unknown, duplicate, or extra arguments, missing required arguments, invalid combinations, and unsupported input suffixes exit `2` without creating files. Paths are resolved relative to the process working directory and absolute paths are accepted. There is no stdin/stdout image stream, config file, or environment override.

## Output, sizes, themes, and backgrounds

- Light theme uses the modern theme with default canvas `#ffffff`; dark uses the dark theme with default canvas `#1f2020`.
- `--background` overrides only the root background rectangle. `transparent` uses `fill="none"` and keeps node fills and text colors.
- If neither width nor height is given, use the renderer's positive finite viewBox width and height. If one side is given, derive the other from the original aspect ratio. If both are given, fit the complete content proportionally and center it in the specified canvas.
- Multiply the canvas dimensions by `--scale`, round to integers, and clamp each side to at least `1`. A side over `16384` or a total pixel count over `33554432` reports `E_SIZE` before allocation.
- SVG and PNG follow the same size rules. SVG writes unitless integer root width/height, preserves the drawing coordinates, expands the viewBox around the original center to the final aspect ratio, and synchronizes the background rectangle. Conflicting root `max-width` and `aspect-ratio` styles are removed. PNG rasterizes the final SVG at the target size 1:1 through `resvg`/`usvg`/`tiny-skia`; scale is not applied twice.

## Supported syntax boundary

Only these three diagram families are accepted. This is a bounded whitelist, not general Mermaid compatibility; syntax outside it is rejected even if the pinned engine can parse it. Other diagram headers (including `pie`, `gantt`, `stateDiagram`, `erDiagram`, and the other kinds exposed by the upstream enum) report `E_TYPE`. The quick comparison is in [Supported subset and unsupported syntax](#supported-subset-and-unsupported-syntax).

### Flowchart

`flowchart DIR` or `graph DIR`, where `DIR` is `TD`, `TB`, `BT`, `LR`, or `RL`. Nodes may appear alone or at either endpoint of an edge. Supported node forms are `ID`, `ID[TEXT]`, `ID(TEXT)`, `ID{TEXT}`, and the cylinder `ID[(TEXT)]`. Each line contains one node or one edge between two nodes using `-->`, `---`, or `-.->`. Only `-->` may carry an edge label in the form `|TEXT|` immediately after the arrow. At least one node is required. An ID may be referenced repeatedly but may have only one explicit shape/label declaration graph-wide.

Flat grouping is supported: `subgraph ID` starts a sibling group, contains at least one ordinary node or edge line, and is closed by a line containing only `end`. Multiple sibling groups are allowed, but they may not nest. A group name must be unique and must not collide with any node ID. Nodes and edge endpoints used inside a group belong to that group; the same node may also be declared or referenced outside, but it cannot belong to two groups. The group is drawn as a visible border titled with its ID.

Chains, bidirectional edges, icons, other shapes, nested subgraphs, `subgraph ID [title]`, directions inside groups, and groups used as edge endpoints are rejected.

### Sequence

`sequenceDiagram` may be followed by zero or more declarations in the forms `participant ID`, `participant ID as TEXT`, and `actor ID`. All declarations must appear before the first message or first control block. Participant and actor declarations share one unique ID set; they occupy lifelines from left to right in declaration order. `participant ID as TEXT` displays the non-empty alias `TEXT`, while participants without an alias and actors display their ID. Message endpoints resolve only by ID, so an alias never creates another lifeline. `actor ID as TEXT` is not accepted, and `actor` uses the pinned renderer's native actor-box appearance rather than requiring a separate stick-figure glyph.

A declared ID cannot be repeated. If there is at least one explicit declaration, every endpoint inside or outside control blocks must already be declared; with zero declarations, participants are created implicitly on first use. Messages use the solid `->>` or dashed `-->>` form, as in `A->>B: TEXT` and `B-->>A: TEXT`; spacing around `:` is optional. At least one message is required.

Flat control blocks are supported:

- `alt TEXT` contains at least one message, may contain a single `else TEXT` followed by at least one message, and ends with `end`.
- `loop TEXT` contains at least one message and ends with `end`.

Multiple control blocks may appear sequentially with ordinary messages between them, but they may not nest. `opt`, `par`/`and`, `critical`, repeated `else`, empty branches, `Note`, activation/deactivation, `autonumber`, other arrow forms, quoted or empty aliases, declarations after messages or blocks, and nested blocks are rejected.

### Class

`classDiagram`. A class declaration is `class ID` or `class ID {` followed by member lines and a line containing only `}`. A member has an optional single visibility symbol (`+`, `-`, `#`, or `~`) immediately followed by either `Type name` or `name()`, where `Type` and `name` are IDs. At least one class declaration or relation is required. Relation endpoints may create classes implicitly; explicit declarations cannot repeat. An unclosed class body is reported at its opening brace line.

Relations are `A <|-- B`, `A --> B`, `A *-- B`, and `A o-- B`, each optionally followed by `: TEXT`. The parent or whole is written on the left. Two-ended cardinality is accepted only for association, with the exact form `A "M" --> "N" B`, optionally followed by `: TEXT`. Both positions require ASCII double quotes, `M` and `N` must each be one of `1`, `*`, `0..1`, `0..*`, or `1..*`, and whitespace is required between a class name and its adjacent quote. `M` belongs to the `A` end and `N` to the `B` end; the double quotes are delimiters only and do not relax `TEXT`.

One-sided, unquoted, or out-of-set cardinalities, cardinalities on inheritance/composition/aggregation, new relation symbols, nested classes, generics, parameterized methods, return types, and namespaces are rejected.

### Common rules

- IDs match `[A-Za-z_][A-Za-z0-9_]*` and are case-sensitive. `end`, `subgraph`, `class`, `participant`, `click`, `style`, and `classDef` are reserved and cannot be IDs. New diagram-specific keywords (`actor`, `alt`, `else`, `loop`, and similar) are recognized contextually and do not expand the global reserved-ID list.
- `TEXT` is non-empty after trimming and may contain Unicode letters and digits, ordinary spaces, `_ . , : ! ? / + -`, and `， 。 ： ？ ！`. It may not contain quotes.
- Blank lines and whole-line comments starting with `%%` are ignored. A `%%{` directive is an error. One statement per line; semicolon chaining, trailing comments, front matter/configuration, HTML, links, styles, and scripts are rejected.
- Markdown fences allow 0–3 leading ASCII spaces, at least three backticks or at least three tildes, and an info string whose first whitespace-separated word is `mermaid` (ASCII case-insensitive). Backtick info strings may not contain backticks. Ordinary fences are tracked so examples inside them are not counted as Mermaid blocks. A closing fence has 0–3 leading spaces, the same character, at least the opening length, and only trailing spaces/tabs. Content lines have up to the opening indentation removed. An unclosed Mermaid fence reports `E_FENCE` at the opening line. An unclosed ordinary fence consumes to EOF.
- Fence scanning is physical-line only; blockquote/list prefixes, HTML context, and four-space-indented code are not interpreted. To show literal fences, wrap them in a longer ordinary fence.
- Render `.mmd` uses the whole file as one diagram and original file line numbers. Markdown block line `i` maps to opening-fence line plus `i`.

## Diagnostics, summary, and exit codes

Diagnostics go to stderr as:

```text
path:line: [CODE] block=N theme=T message
```

Unrelated fields are omitted. Unsupported diagram headers use `E_TYPE` and retain the actual first word: `unsupported diagram type '<header>'`.

For a known diagram family, a construct outside the whitelist uses `E_SYNTAX` with the message shape `unsupported <diagram> construct '<keyword-or-symbol>': <specific limitation>`. When a combination such as nested blocks, cardinality, or chained edges is recognized, the message names the combination; an unknown form reports the triggering word or symbol and the forms allowed there. When a line is recognized but malformed, `E_SYNTAX` names the exact cause, such as a missing target after `-->`, missing alias, duplicate ID, undeclared endpoint, empty branch, orphan or repeated `else`, or misplaced or extra `end`. A missing `end` locates the block's starting line and names the block type. Bare `invalid ... line` or `syntax error` messages and echoes of the whole line are not used.

Each block reports its first syntax error. Syntax is theme-independent, and errors use the original one-based file line, including the Markdown fence offset. Misplaced or extraneous control words point to the word itself; a missing `end` points to the block start. Strict-parser failures retain the engine reason and any available construct information. If only a generic `1:1` engine location is available, the diagnostic points to the diagram header and says `engine location unavailable` instead of guessing a line or reason. Render-stage failures remain `E_RENDER`.

Examples:

```text
bad.mmd:3: [E_SYNTAX] block=1 unsupported sequence construct 'opt': only alt and loop blocks are supported
order.mmd:10: [E_SYNTAX] block=1 unclosed alt: expected end
pie.mmd:1: [E_TYPE] block=1 unsupported diagram type 'pie'
```

`render` uses the supplied path; `build` uses a root-relative path with `/`. Export failures point to the opening fence and include the target-relative path in the message. Non-line file errors use line `1`. Invalid UTF-8 reports `E_ENCODING` at the first bad byte's line. Unreadable/traversable/writable path errors report `E_IO`; layout, invalid SVG, rasterization, or encoding failures report `E_RENDER`. Engine panics are caught and converted to `E_RENDER`.

Normal completion writes exactly one stdout summary line with fields in this order:

```text
files=3 blocks=3 written=0 cached=3 stale=0 failed=0 updated=0 issues=0
```

`files` is selected files; `blocks` is processed diagram blocks; `written` is successfully written images; `cached` is cache hits or check passes; `stale` is failed images in check mode; `failed` is distinct failed diagram blocks; `updated` is rewritten Markdown files; `issues` is the total error diagnostics, not warnings. A syntax error is reported once per block and does not cascade into export errors; a dual-theme block can otherwise have one successful image and one failed theme.

| Exit | Meaning |
| --- | --- |
| `0` | Success, check pass, empty build, help, or version. |
| `1` | Input content error, no selected block, unsupported diagram type, size overflow, render failure, reference or marker error, or any invalid export. |
| `2` | CLI usage or argument combination error, including illegal directory relationships. |
| `3` | Missing path or wrong path type (except missing export during check), path collision, permissions, filesystem or manifest I/O failure, or cross-volume writeback failure. |

Runtime exit `3` takes precedence over `1`. The tool never exits `0` to hide partial failure or an I/O problem.

## Fonts, layout, and reproducibility

Layout and SVG generation use the pinned `mermaid-rs-renderer = 0.3.1` interface with default layout configuration. PNG output uses `resvg = 0.47.0` with only the `text` feature enabled.

The original Noto Sans SC variable font `NotoSansSC[wght].ttf` is bundled in the repository and compiled into the binary. Its SHA-256 is `a3041811a78c361b1de50f953c805e0244951c21c5bd412f7232ef0d899af0da`; its license is `assets/fonts/OFL.txt`. PNG rasterization registers only the embedded font and maps the default and sans-serif families to it. SVG retains text and font-family declarations and does not embed the whole font.

Upstream layout may probe system fonts or use its own user-level font cache, with an estimate fallback when fonts are absent. Text widths and line wrapping can therefore differ between hosts. Do not require byte-identical image output across different machines or treat cross-host re-rendering as the CI contract. Commit images and the manifest from the accepted build, and let `--check` verify those committed bytes without layout.

The tool is offline and starts no external program or service: no Node, npm, `mmdc`, browser, Chromium, or external image converter. Apart from operating-system base libraries, it needs no installed runtime, fonts, or resource files.

## Performance measurement

The accepted cold-start measurement uses the release binary on Ubuntu 24.04 x86_64 with at least 2 vCPUs and 4 GiB RAM on local SSD, in a minimal environment without system fonts. Each format runs 30 separate processes for `flow.mmd` with default light theme and default size. Each process uses a fresh empty `HOME`, fresh `XDG_CACHE_HOME`, and a fresh output path. The parent measures from before process creation to exit using a monotonic clock and verifies that the output file exists. Compilation, directory setup, validation, and page-cache clearing are excluded.

The 15th and 29th sorted samples are p50 and p95. Acceptance targets are SVG p50 ≤ 50 ms and p95 ≤ 100 ms; PNG p50 ≤ 150 ms and p95 ≤ 300 ms. Record CPU, OS, Rust version, all raw samples, and both percentiles for each format.

## Upgrade and forced rebuild

The CLI package version, engine version, `resvg` version, and embedded font SHA-256 are part of every manifest key. Upgrading the tool or changing rendering logic/dependencies therefore invalidates affected entries. To force a full rebuild in a new environment, move `.mermaid-lite.json` away and run a normal build, then commit the regenerated images and manifest. `--check` remains read-only and never performs that rebuild.

## Scope and non-goals

v1 intentionally does not expose the other Mermaid diagram families (for example pie, gantt, state, ER, mindmap, journey, gitGraph, C4, or XY chart), even though the pinned engine may know those enum values. It also does not provide PDF, an online editor, server, watch mode, live preview, interactivity, remote resources, custom themes, plugins, automatic stale-file cleanup, parallel jobs, stdin/stdout image streams, or full CommonMark/Mermaid compatibility.

Third-party notices are in `THIRD_PARTY_NOTICES.md`. The bundled Noto Sans SC license is in `assets/fonts/OFL.txt`.
