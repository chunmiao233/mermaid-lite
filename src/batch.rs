use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
};

use crate::{
    cache::{self, CacheStatus, Loaded, Manifest, MANIFEST_FILE_NAME},
    cli::{BuildRequest, OutputFormat, RenderRequest, Theme},
    diag::{Diagnostic, ErrorCode, ExitStatus, Reporter},
    engine,
    fsutil::{self, FsError},
    source::{DiagramBlock, ScanResult, SourceFile},
    syntax,
};

#[derive(Clone)]
struct Issue {
    code: ErrorCode,
    line: usize,
    block: Option<usize>,
    message: String,
}

impl Issue {
    fn into_diagnostic(self, path: impl Into<String>) -> Diagnostic {
        let Self {
            code,
            line,
            block,
            message,
        } = self;
        let diagnostic = Diagnostic::error(code, path, line, message);
        match block {
            Some(block) => diagnostic.with_block(block),
            None => diagnostic,
        }
    }
}

struct BlockData {
    block: DiagramBlock,
    validated: syntax::ValidatedDiagram,
}

struct FileItem {
    rel: String,
    abs: PathBuf,
    source: SourceFile,
    scan: ScanResult,
    blocks: Vec<(usize, Result<BlockData, Issue>)>,
}

enum Item {
    File(FileItem),
    Error(Diagnostic),
}

pub fn run_render(request: &RenderRequest) -> ExitStatus {
    let path = request.input.to_string_lossy().into_owned();
    let mut reporter = Reporter::new();
    reporter.files = 1;
    let source = match SourceFile::read(&request.input) {
        Ok(source) => source,
        Err(error) if error.code == ErrorCode::Io => {
            eprintln!("{path}:{}: [E_IO] {}", error.line, error.message);
            return ExitStatus::Runtime;
        }
        Err(error) => {
            reporter.report(error.into_diagnostic(path));
            return reporter.emit();
        }
    };
    let block = if let Some(target) = request.block {
        let scan = source.scan_markdown();
        if let Some(issue) = scan.block_error(target) {
            reporter.blocks += 1;
            reporter.add_failed(1);
            reporter.report(
                Diagnostic::error(issue.2, path.as_str(), issue.1, issue.3.clone())
                    .with_block(target),
            );
            return reporter.emit();
        }
        let Some(found) = scan.block(target) else {
            reporter.report(
                Diagnostic::error(
                    ErrorCode::Block,
                    path.as_str(),
                    1,
                    format!("Mermaid block {target} not found"),
                )
                .with_block(target),
            );
            return reporter.emit();
        };
        found.clone()
    } else {
        source.standalone_block()
    };
    reporter.blocks += 1;
    let validated = match check_block(&block) {
        Ok(validated) => validated,
        Err(issue) => {
            reporter.report(issue.into_diagnostic(path.as_str()));
            reporter.add_failed(1);
            return reporter.emit();
        }
    };
    let bytes = match engine::render_validated(
        &validated,
        request.theme,
        request.format,
        request.params,
    ) {
        Ok(bytes) => bytes,
        Err(error) => {
            let line = error
                .line
                .filter(|line| *line > 0)
                .map_or_else(|| block.open_line(), |line| block.source_line(line));
            reporter.report(
                Diagnostic::error(error.code, path.as_str(), line, error.message)
                    .with_block(block.number)
                    .with_theme(request.theme.as_str()),
            );
            reporter.add_failed(1);
            return reporter.emit();
        }
    };
    match fsutil::write_any(&request.output, &bytes) {
        Ok(()) => {
            reporter.written += 1;
            reporter.emit()
        }
        Err(error) => {
            let output = request.output.to_string_lossy().into_owned();
            reporter.report(Diagnostic::error(
                ErrorCode::Io,
                output,
                1,
                format!("failed to write output: {error}"),
            ));
            reporter.emit()
        }
    }
}

fn check_block(block: &DiagramBlock) -> Result<syntax::ValidatedDiagram, Issue> {
    let validated = syntax::validate_source(&block.source).map_err(|error| Issue {
        code: error.code,
        line: if error.line > 0 {
            block.source_line(error.line)
        } else {
            block.open_line()
        },
        block: Some(block.number),
        message: error.message,
    })?;
    engine::parse_check(&validated.engine_source).map_err(|error| Issue {
        code: error.code,
        line: match error.line {
            Some(line) if line > 0 => block.source_line(line),
            _ => block.open_line(),
        },
        block: Some(block.number),
        message: error.message,
    })?;
    Ok(validated)
}

pub fn run_build(request: &BuildRequest) -> ExitStatus {
    let (root, output) = match fsutil::validate_build_roots(&request.root, &request.output_dir) {
        Ok(paths) => paths,
        Err(error) if error.is_usage_error() => {
            eprintln!("error: {error}");
            return ExitStatus::Usage;
        }
        Err(error) => {
            eprintln!(
                "{}:1: [E_IO] {error}",
                request.root.to_string_lossy()
            );
            return ExitStatus::Runtime;
        }
    };
    let mut reporter = Reporter::new();
    let mut entries = Vec::new();
    if let Err(error) = scan_dir(&root, &root, &output, &mut entries, &mut reporter) {
        eprintln!(
            "{}:1: [E_IO] failed to read input root: {error}",
            request.root.to_string_lossy()
        );
        return ExitStatus::Runtime;
    }
    entries.sort_by(|left, right| left.0.cmp(&right.0));
    reporter.files = entries.len();

    let mut items = Vec::with_capacity(entries.len());
    for (rel, abs) in entries {
        match SourceFile::read(&abs) {
            Ok(source) => {
                let scan = source.scan_markdown();
                let total = scan.total_blocks;
                let mut blocks = Vec::with_capacity(total);
                for number in 1..=total {
                    let result = if let Some(issue) = scan.block_error(number) {
                        Err(Issue {
                            code: issue.2,
                            line: issue.1,
                            block: Some(number),
                            message: issue.3.clone(),
                        })
                    } else if let Some(block) = scan.block(number) {
                        match check_block(block) {
                            Ok(validated) => Ok(BlockData {
                                block: block.clone(),
                                validated,
                            }),
                            Err(issue) => Err(issue),
                        }
                    } else {
                        Err(Issue {
                            code: ErrorCode::Syntax,
                            line: 1,
                            block: Some(number),
                            message: "missing Mermaid block".to_owned(),
                        })
                    };
                    blocks.push((number, result));
                }
                items.push(Item::File(FileItem {
                    rel,
                    abs,
                    source,
                    scan,
                    blocks,
                }));
            }
            Err(error) => items.push(Item::Error(error.into_diagnostic(rel))),
        }
    }

    let blocks_total: usize = items
        .iter()
        .map(|item| match item {
            Item::File(file) => file.blocks.len(),
            Item::Error(_) => 0,
        })
        .sum();
    let valid_count: usize = items
        .iter()
        .map(|item| match item {
            Item::File(file) => file
                .blocks
                .iter()
                .filter(|(_, result)| result.is_ok())
                .count(),
            Item::Error(_) => 0,
        })
        .sum();
    let themes = request.themes.themes();
    let mut collisions: BTreeMap<String, usize> = BTreeMap::new();
    for item in &items {
        if let Item::File(file) = item {
            for (number, result) in &file.blocks {
                if result.is_ok() {
                    for &theme in themes {
                        let target = output_target(&file.rel, *number, theme, request.format);
                        *collisions
                            .entry(target.to_ascii_lowercase())
                            .or_default() += 1;
                    }
                }
            }
        }
    }

    let mut manifest = Manifest::new();
    let mut had_manifest = false;
    let mut skip_manifest_save = false;
    if blocks_total > 0 && (!request.check || valid_count > 0) {
        match cache::load(&cache::manifest_path(&output)) {
            Ok(Loaded::Valid(loaded)) => {
                manifest = loaded;
                had_manifest = true;
            }
            Ok(Loaded::Invalid(reason)) => {
                had_manifest = true;
                if request.check {
                    reporter.report(Diagnostic::error(
                        ErrorCode::Manifest,
                        MANIFEST_FILE_NAME,
                        1,
                        format!("manifest is invalid: {reason}"),
                    ));
                } else {
                    reporter.report(Diagnostic::manifest_warning(
                        MANIFEST_FILE_NAME,
                        1,
                        format!("manifest is invalid and ignored: {reason}"),
                    ));
                }
            }
            Ok(Loaded::Missing) => {
                if request.check {
                    reporter.report(Diagnostic::error(
                        ErrorCode::Manifest,
                        MANIFEST_FILE_NAME,
                        1,
                        "manifest is missing",
                    ));
                }
            }
            Err(error) => {
                skip_manifest_save = true;
                reporter.report(Diagnostic::error(
                    ErrorCode::Io,
                    MANIFEST_FILE_NAME,
                    1,
                    format!("failed to read manifest: {error}"),
                ));
            }
        }
    }
    reporter.blocks += blocks_total;

    for item in items {
        let file = match item {
            Item::File(file) => file,
            Item::Error(diagnostic) => {
                reporter.report(diagnostic);
                continue;
            }
        };
        let FileItem {
            rel,
            abs,
            source,
            scan,
            blocks,
        } = file;
        let mut document_failed = false;
        for (number, result) in &blocks {
            let block_number = *number;
            let data = match result {
                Ok(data) => data,
                Err(issue) => {
                    reporter.report(issue.clone().into_diagnostic(rel.as_str()));
                    reporter.add_failed(1);
                    document_failed = true;
                    if !request.check {
                        for &theme in themes {
                            manifest.remove(&output_target(
                                &rel,
                                block_number,
                                theme,
                                request.format,
                            ));
                        }
                    }
                    continue;
                }
            };
            let opening = data.block.open_line();
            let mut block_render_failed = false;
            for &theme in themes {
                let target = output_target(&rel, block_number, theme, request.format);
                if collisions
                    .get(&target.to_ascii_lowercase())
                    .is_some_and(|count| *count > 1)
                {
                    reporter.report(
                        Diagnostic::error(
                            ErrorCode::Collision,
                            rel.as_str(),
                            opening,
                            format!("output path collides case-insensitively: {target}"),
                        )
                        .with_block(block_number)
                        .with_theme(theme.as_str()),
                    );
                    if !request.check {
                        manifest.remove(&target);
                        document_failed = true;
                    }
                    continue;
                }
                let key =
                    cache::compute_key(&data.block.source, request.format, theme, request.params);
                let output_path = output.join(&target);
                if request.check {
                    match cache::inspect(&output_path, &target, &key, &manifest) {
                        Ok(CacheStatus::Hit) => reporter.cached += 1,
                        Ok(status) => {
                            if let Some((code, reason)) = cache_failure(status) {
                                reporter.add_stale(1);
                                reporter.report(
                                    Diagnostic::error(
                                        code,
                                        rel.as_str(),
                                        opening,
                                        format!("{reason}: {target}"),
                                    )
                                    .with_block(block_number)
                                    .with_theme(theme.as_str()),
                                );
                            }
                        }
                        Err(error) => reporter.report(
                            Diagnostic::error(
                                ErrorCode::Io,
                                rel.as_str(),
                                opening,
                                format!("failed to inspect target {target}: {error}"),
                            )
                            .with_block(block_number)
                            .with_theme(theme.as_str()),
                        ),
                    }
                    continue;
                }
                match cache::inspect(&output_path, &target, &key, &manifest) {
                    Ok(CacheStatus::Hit) => {
                        reporter.cached += 1;
                        continue;
                    }
                    Ok(_) => {}
                    Err(error) => {
                        reporter.report(
                            Diagnostic::error(
                                ErrorCode::Io,
                                rel.as_str(),
                                opening,
                                format!("failed to inspect target {target}: {error}"),
                            )
                            .with_block(block_number)
                            .with_theme(theme.as_str()),
                        );
                        manifest.remove(&target);
                        document_failed = true;
                        continue;
                    }
                }
                let bytes = match engine::render_validated(
                    &data.validated,
                    theme,
                    request.format,
                    request.params,
                ) {
                    Ok(bytes) => bytes,
                    Err(error) => {
                        let line = error
                            .line
                            .filter(|line| *line > 0)
                            .map_or(opening, |line| data.block.source_line(line));
                        reporter.report(
                            Diagnostic::error(error.code, rel.as_str(), line, error.message)
                                .with_block(block_number)
                                .with_theme(theme.as_str()),
                        );
                        manifest.remove(&target);
                        block_render_failed = true;
                        continue;
                    }
                };
                match fsutil::write_checked(&output, Path::new(&target), &bytes) {
                    Ok(()) => {
                        reporter.written += 1;
                        manifest.record(&target, &key, &bytes);
                    }
                    Err(error) => {
                        reporter.report(
                            Diagnostic::error(
                                ErrorCode::Io,
                                rel.as_str(),
                                opening,
                                format!("failed to write target {target}: {error}"),
                            )
                            .with_block(block_number)
                            .with_theme(theme.as_str()),
                        );
                        manifest.remove(&target);
                        document_failed = true;
                    }
                }
            }
            if block_render_failed {
                reporter.add_failed(1);
                document_failed = true;
            }
        }
        let valid_blocks = blocks
            .iter()
            .filter_map(|(number, result)| result.is_ok().then_some(*number))
            .collect::<Vec<_>>();
        if request.write && (request.check || !document_failed) {
            let RewriteReport { changed, issues } = rewrite_document(
                &abs,
                &rel,
                &source,
                &scan,
                &output,
                &valid_blocks,
                request,
            );
            for issue in issues {
                reporter.report(issue.into_diagnostic(rel.as_str()));
            }
            if !request.check && changed {
                reporter.updated += 1;
            }
        }
    }

    if !request.check && !skip_manifest_save && (!manifest.is_empty() || had_manifest) {
        if let Err(error) = manifest.save_if_changed(&cache::manifest_path(&output)) {
            reporter.report(Diagnostic::error(
                ErrorCode::Io,
                MANIFEST_FILE_NAME,
                1,
                format!("failed to write manifest: {error}"),
            ));
        }
    }
    reporter.emit()
}

fn cache_failure(status: CacheStatus) -> Option<(ErrorCode, &'static str)> {
    match status {
        CacheStatus::Hit => None,
        CacheStatus::Missing => Some((ErrorCode::Missing, "export file is missing")),
        CacheStatus::Untracked => {
            Some((ErrorCode::Untracked, "export has no trusted manifest record"))
        }
        CacheStatus::Stale => Some((ErrorCode::Stale, "cache key does not match")),
        CacheStatus::Modified => Some((
            ErrorCode::Modified,
            "export bytes do not match manifest sha256",
        )),
    }
}

fn scan_dir(
    root: &Path,
    dir: &Path,
    output: &Path,
    entries: &mut Vec<(String, PathBuf)>,
    reporter: &mut Reporter,
) -> io::Result<()> {
    let reader = match fs::read_dir(dir) {
        Ok(reader) => reader,
        Err(error) => {
            if dir == root {
                return Err(error);
            }
            reporter.report(Diagnostic::error(
                ErrorCode::Io,
                relative_display(root, dir),
                1,
                format!("failed to read directory: {error}"),
            ));
            return Ok(());
        }
    };
    let mut children = Vec::new();
    for item in reader {
        match item {
            Ok(entry) => children.push(entry),
            Err(error) => {
                if dir == root {
                    return Err(error);
                }
                reporter.report(Diagnostic::error(
                    ErrorCode::Io,
                    relative_display(root, dir),
                    1,
                    format!("failed to read directory entry: {error}"),
                ));
            }
        }
    }
    for entry in children {
        let path = entry.path();
        if path == output {
            continue;
        }
        let file_type = match entry.file_type() {
            Ok(file_type) => file_type,
            Err(error) => {
                reporter.report(Diagnostic::error(
                    ErrorCode::Io,
                    relative_display(root, &path),
                    1,
                    format!("failed to read file type: {error}"),
                ));
                continue;
            }
        };
        if file_type.is_symlink() {
            continue;
        }
        if file_type.is_dir() {
            let skip = entry
                .file_name()
                .to_str()
                .is_some_and(|name| matches!(name, ".git" | "node_modules" | "target"));
            if !skip {
                scan_dir(root, &path, output, entries, reporter)?;
            }
        } else if file_type.is_file() {
            let extension = path.extension().and_then(|value| value.to_str());
            if !extension.is_some_and(|value| {
                value.eq_ignore_ascii_case("md") || value.eq_ignore_ascii_case("markdown")
            }) {
                continue;
            }
            match path
                .strip_prefix(root)
                .ok()
                .and_then(|value| value.to_str())
            {
                Some(relative) => entries.push((
                    relative.replace(std::path::MAIN_SEPARATOR, "/"),
                    path,
                )),
                None => reporter.report(Diagnostic::error(
                    ErrorCode::Io,
                    relative_display(root, &path),
                    1,
                    "path is not valid UTF-8",
                )),
            }
        }
    }
    Ok(())
}

fn relative_display(root: &Path, path: &Path) -> String {
    let Some(relative) = path
        .strip_prefix(root)
        .ok()
        .and_then(|value| value.to_str())
    else {
        return ".".to_owned();
    };
    if relative.is_empty() {
        ".".to_owned()
    } else {
        relative.replace(std::path::MAIN_SEPARATOR, "/")
    }
}

fn output_target(source: &str, block: usize, theme: Theme, format: OutputFormat) -> String {
    format!("{source}.{block:03}.{}.{}", theme.as_str(), format.as_str())
}

const BEGIN_MARKER: &str = "<!-- mermaid-lite:begin -->";
const END_MARKER: &str = "<!-- mermaid-lite:end -->";

#[derive(Default)]
struct RewriteReport {
    changed: bool,
    issues: Vec<Issue>,
}

fn fail(issue: Issue) -> RewriteReport {
    RewriteReport {
        changed: false,
        issues: vec![issue],
    }
}

fn close_line(scan: &ScanResult, block: usize) -> Option<usize> {
    scan.fences
        .iter()
        .find(|fence| fence.mermaid && fence.block_number == Some(block))
        .and_then(|fence| fence.close_line)
}

fn block_at(scan: &ScanResult, close: usize) -> Option<usize> {
    scan.fences
        .iter()
        .find(|fence| fence.mermaid && fence.close_line == Some(close))
        .and_then(|fence| fence.block_number)
}

fn relative_image_link(source_file: &Path, image_file: &Path) -> Result<String, FsError> {
    let parent = source_file
        .parent()
        .ok_or_else(|| FsError::Message("source file has no parent directory".to_owned()))?;
    let relative = fsutil::relative_path_between(parent, image_file)?;
    let slash = fsutil::slash_relative_path(&relative)?;
    let mut encoded = String::with_capacity(slash.len());
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    for byte in slash.bytes() {
        if byte == b'/'
            || byte.is_ascii_alphanumeric()
            || matches!(byte, b'.' | b'_' | b'-' | b'~')
        {
            encoded.push(byte as char);
        } else {
            encoded.push('%');
            encoded.push(HEX[(byte >> 4) as usize] as char);
            encoded.push(HEX[(byte & 15) as usize] as char);
        }
    }
    Ok(encoded)
}

fn render_section(
    block: usize,
    images: &[(Theme, String)],
    newline: &str,
    trailing: bool,
) -> String {
    let separator = format!("{newline}{newline}");
    let body = images
        .iter()
        .map(|(theme, link)| {
            format!("![Mermaid {block} ({})]({link})", theme.as_str())
        })
        .collect::<Vec<_>>()
        .join(&separator);
    let suffix = if trailing { newline } else { "" };
    format!("{BEGIN_MARKER}{separator}{body}{separator}{END_MARKER}{suffix}")
}

fn rewrite_document(
    path: &Path,
    rel: &str,
    source: &SourceFile,
    scan: &ScanResult,
    output: &Path,
    valid_blocks: &[usize],
    request: &BuildRequest,
) -> RewriteReport {
    let mut desired = Vec::new();
    for &block in valid_blocks {
        let Some(close) = close_line(scan, block) else {
            return fail(Issue {
                code: ErrorCode::Write,
                line: 1,
                block: Some(block),
                message: format!("block {block} is not a closed Mermaid block"),
            });
        };
        let mut images = Vec::new();
        for &theme in request.themes.themes() {
            let target = output.join(output_target(rel, block, theme, request.format));
            match relative_image_link(path, &target) {
                Ok(link) => images.push((theme, link)),
                Err(error) => {
                    let code = if matches!(error, FsError::CrossDevice) {
                        ErrorCode::Write
                    } else {
                        ErrorCode::Io
                    };
                    return fail(Issue {
                        code,
                        line: close,
                        block: Some(block),
                        message: format!("failed to compute managed reference path: {error}"),
                    });
                }
            }
        }
        desired.push((block, images));
    }
    execute_rewrite(source, scan, &desired, request.check, path)
}

fn execute_rewrite(
    source: &SourceFile,
    scan: &ScanResult,
    desired: &[(usize, Vec<(Theme, String)>)],
    checking: bool,
    path: &Path,
) -> RewriteReport {
    let mut sections = BTreeMap::new();
    let mut open = None;
    for line_number in (1..=source.line_count()).filter(|line| !scan.is_inside_fence(*line)) {
        let text = source.line_text(line_number).unwrap_or_default();
        let trimmed = text.trim_matches([' ', '\t']);
        let is_begin = trimmed == BEGIN_MARKER;
        let is_end = trimmed == END_MARKER;
        if !is_begin && !is_end {
            continue;
        }
        if text != trimmed {
            return fail(Issue {
                code: ErrorCode::Marker,
                line: line_number,
                block: None,
                message: "marker must be unindented".to_owned(),
            });
        }
        if is_begin {
            if open.is_some() {
                return fail(Issue {
                    code: ErrorCode::Marker,
                    line: line_number,
                    block: None,
                    message: "nested marker begin".to_owned(),
                });
            }
            open = Some(line_number);
            continue;
        }
        let Some(begin) = open.take() else {
            let block = line_number
                .checked_sub(1)
                .and_then(|close| block_at(scan, close));
            return fail(Issue {
                code: ErrorCode::Marker,
                line: line_number,
                block,
                message: "marker end has no begin".to_owned(),
            });
        };
        let Some(block) = begin
            .checked_sub(1)
            .and_then(|close| block_at(scan, close))
        else {
            return fail(Issue {
                code: ErrorCode::Marker,
                line: begin,
                block: None,
                message: "marker does not follow a Mermaid fence".to_owned(),
            });
        };
        if sections.insert(block, (begin, line_number)).is_some() {
            return fail(Issue {
                code: ErrorCode::Marker,
                line: begin,
                block: Some(block),
                message: "duplicate managed section".to_owned(),
            });
        }
    }
    if let Some(begin) = open {
        let block = begin
            .checked_sub(1)
            .and_then(|close| block_at(scan, close));
        return fail(Issue {
            code: ErrorCode::Marker,
            line: begin,
            block,
            message: "marker begin has no end".to_owned(),
        });
    }

    let mut issues = Vec::new();
    let mut patches: Vec<(usize, usize, Vec<u8>)> = Vec::new();
    for (block, images) in desired {
        let block = *block;
        let Some(close) = close_line(scan, block) else {
            return fail(Issue {
                code: ErrorCode::Write,
                line: 1,
                block: Some(block),
                message: format!("block {block} is not a closed Mermaid block"),
            });
        };
        if let Some(&(begin_line, end_line)) = sections.get(&block) {
            let Some(begin) = source.line(begin_line) else {
                issues.push(Issue {
                    code: ErrorCode::Io,
                    line: close,
                    block: Some(block),
                    message: "failed to resolve managed reference section".to_owned(),
                });
                continue;
            };
            let Some(end) = source.line(end_line) else {
                issues.push(Issue {
                    code: ErrorCode::Io,
                    line: close,
                    block: Some(block),
                    message: "failed to resolve managed reference section".to_owned(),
                });
                continue;
            };
            let newline = source.preferred_newline_after(close);
            let expected =
                render_section(block, images, newline, !end.eol(source.raw()).is_empty());
            let (start, stop) = (begin.start(), end.end());
            match source.bytes().get(start..stop) {
                Some(actual) if actual == expected.as_bytes() => {}
                Some(_) if checking => issues.push(Issue {
                    code: ErrorCode::Ref,
                    line: close,
                    block: Some(block),
                    message: "managed image references are out of date".to_owned(),
                }),
                Some(_) => patches.push((start, stop, expected.into_bytes())),
                None => issues.push(Issue {
                    code: ErrorCode::Io,
                    line: close,
                    block: Some(block),
                    message: "failed to read managed reference section bytes".to_owned(),
                }),
            }
            continue;
        }
        if checking {
            issues.push(Issue {
                code: ErrorCode::Ref,
                line: close,
                block: Some(block),
                message: "managed image references are missing".to_owned(),
            });
            continue;
        }
        let Some(close_source_line) = source.line(close) else {
            issues.push(Issue {
                code: ErrorCode::Io,
                line: close,
                block: Some(block),
                message: "failed to resolve closing fence line".to_owned(),
            });
            continue;
        };
        let newline = source.preferred_newline_after(close);
        let at = close_source_line.end();
        if close_source_line.eol(source.raw()).is_empty() {
            let mut replacement = newline.as_bytes().to_vec();
            replacement
                .extend_from_slice(render_section(block, images, newline, false).as_bytes());
            patches.push((at, at, replacement));
        } else {
            patches.push((
                at,
                at,
                render_section(block, images, newline, true).into_bytes(),
            ));
        }
    }
    if checking || !issues.is_empty() {
        return RewriteReport {
            changed: false,
            issues,
        };
    }
    if patches.is_empty() {
        return RewriteReport::default();
    }
    patches.sort_by_key(|patch| (patch.0, patch.1));
    let mut updated = source.bytes().to_vec();
    for (start, stop, replacement) in patches.into_iter().rev() {
        updated.splice(start..stop, replacement).count();
    }
    if updated.as_slice() == source.bytes() {
        return RewriteReport::default();
    }
    match fsutil::atomic_write(path, &updated) {
        Ok(()) => RewriteReport {
            changed: true,
            issues: Vec::new(),
        },
        Err(error) => fail(Issue {
            code: ErrorCode::Io,
            line: 1,
            block: None,
            message: format!("failed to rewrite source file: {error}"),
        }),
    }
}
