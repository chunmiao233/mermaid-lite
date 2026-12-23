use std::{fs, path::Path};

use crate::diag::{Diagnostic, ErrorCode};

#[derive(Debug)]
pub struct SourceError {
    pub code: ErrorCode,
    pub line: usize,
    pub message: String,
}

impl SourceError {
    pub fn into_diagnostic(self, path: impl Into<String>) -> Diagnostic {
        Diagnostic::error(self.code, path, self.line, self.message)
    }
}

#[derive(Debug, Clone, Copy)]
pub struct SourceLine {
    start: usize,
    content_end: usize,
    end: usize,
}

impl SourceLine {
    pub fn start(self) -> usize {
        self.start
    }

    pub fn end(self) -> usize {
        self.end
    }

    pub fn eol(self, raw: &str) -> &str {
        &raw[self.content_end..self.end]
    }
}

#[derive(Debug, Clone)]
pub struct SourceFile {
    raw: String,
    lines: Vec<SourceLine>,
}

impl SourceFile {
    pub fn read(path: &Path) -> Result<Self, SourceError> {
        let bytes = fs::read(path).map_err(|error| SourceError {
            code: ErrorCode::Io,
            line: 1,
            message: format!("failed to read source file: {error}"),
        })?;
        Self::from_bytes(bytes)
    }

    pub fn from_bytes(bytes: Vec<u8>) -> Result<Self, SourceError> {
        let raw = String::from_utf8(bytes).map_err(|error| {
            let offset = error.utf8_error().valid_up_to();
            let line = error.as_bytes()[..offset]
                .iter()
                .filter(|&&byte| byte == b'\n')
                .count()
                + 1;
            SourceError {
                code: ErrorCode::Encoding,
                line,
                message: format!("invalid UTF-8 at byte offset {offset}"),
            }
        })?;
        let bom_length = if raw.starts_with('\u{feff}') { 3 } else { 0 };
        let lines = split_physical_lines(&raw, bom_length);
        Ok(Self { raw, lines })
    }

    pub fn raw(&self) -> &str {
        &self.raw
    }

    pub fn bytes(&self) -> &[u8] {
        self.raw.as_bytes()
    }

    pub fn line_count(&self) -> usize {
        self.lines.len()
    }

    pub fn line(&self, number: usize) -> Option<SourceLine> {
        number
            .checked_sub(1)
            .and_then(|index| self.lines.get(index).copied())
    }

    pub fn line_text(&self, number: usize) -> Option<&str> {
        self.line(number)
            .map(|line| &self.raw[line.start..line.content_end])
    }

    pub fn normalized_standalone_source(&self) -> String {
        self.lines
            .iter()
            .map(|line| &self.raw[line.start..line.content_end])
            .collect::<Vec<_>>()
            .join("\n")
    }

    pub fn standalone_block(&self) -> DiagramBlock {
        DiagramBlock {
            number: 1,
            origin: BlockOrigin::Standalone,
            source: self.normalized_standalone_source(),
        }
    }

    pub fn preferred_newline_after(&self, line_number: usize) -> &'static str {
        if let Some(line) = self.line(line_number) {
            let eol = line.eol(&self.raw);
            if !eol.is_empty() {
                return newline_text(eol);
            }
        }
        for line in &self.lines {
            let eol = line.eol(&self.raw);
            if !eol.is_empty() {
                return newline_text(eol);
            }
        }
        "\n"
    }

    pub fn scan_markdown(&self) -> ScanResult {
        scan_markdown(self)
    }
}

fn newline_text(eol: &str) -> &'static str {
    if eol == "\r\n" { "\r\n" } else { "\n" }
}

fn split_physical_lines(raw: &str, bom_length: usize) -> Vec<SourceLine> {
    let bytes = raw.as_bytes();
    let mut start = bom_length;
    let mut lines = Vec::new();
    while start < bytes.len() {
        let relative = bytes[start..].iter().position(|&byte| byte == b'\n');
        let end = relative.map_or(bytes.len(), |index| start + index + 1);
        let content_end = relative.map_or(bytes.len(), |index| {
            let newline = start + index;
            if index > 0 && bytes[newline - 1] == b'\r' {
                newline - 1
            } else {
                newline
            }
        });
        lines.push(SourceLine {
            start,
            content_end,
            end,
        });
        start = end;
    }
    lines
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockOrigin {
    Standalone,
    Fence { open_line: usize },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiagramBlock {
    pub number: usize,
    pub origin: BlockOrigin,
    pub source: String,
}

impl DiagramBlock {
    pub fn open_line(&self) -> usize {
        match self.origin {
            BlockOrigin::Standalone => 1,
            BlockOrigin::Fence { open_line } => open_line,
        }
    }

    pub fn source_line(&self, line: usize) -> usize {
        match self.origin {
            BlockOrigin::Standalone => line,
            BlockOrigin::Fence { open_line } => open_line + line,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FenceKind {
    Backtick,
    Tilde,
}

#[derive(Debug, Clone, Copy)]
struct ActiveFence {
    index: usize,
    kind: FenceKind,
    length: usize,
    indent: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FenceSummary {
    pub open_line: usize,
    pub close_line: Option<usize>,
    pub mermaid: bool,
    pub block_number: Option<usize>,
}

pub type FenceIssue = (usize, usize, ErrorCode, String);

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScanResult {
    pub blocks: Vec<DiagramBlock>,
    pub fences: Vec<FenceSummary>,
    pub errors: Vec<FenceIssue>,
    pub total_blocks: usize,
}

impl ScanResult {
    pub fn block(&self, number: usize) -> Option<&DiagramBlock> {
        self.blocks.iter().find(|block| block.number == number)
    }

    pub fn block_error(&self, number: usize) -> Option<&FenceIssue> {
        self.errors.iter().find(|issue| issue.0 == number)
    }

    pub fn is_inside_fence(&self, line: usize) -> bool {
        self.fences.iter().any(|fence| {
            line >= fence.open_line && fence.close_line.is_none_or(|close| line <= close)
        })
    }
}

fn scan_markdown(source: &SourceFile) -> ScanResult {
    let mut result = ScanResult::default();
    let mut active: Option<ActiveFence> = None;
    let mut total = 0usize;
    for line_number in 1..=source.line_count() {
        let text = source.line_text(line_number).unwrap_or_default();
        if let Some(fence) = active {
            if is_closing_fence(text, fence.kind, fence.length) {
                let record = result.fences[fence.index];
                result.fences[fence.index].close_line = Some(line_number);
                if record.mermaid {
                    result.blocks.push(make_block(
                        source,
                        fence.indent,
                        record.open_line,
                        line_number,
                        record.block_number.unwrap_or_default(),
                    ));
                }
                active = None;
            }
        } else if let Some((kind, length, indent, mermaid)) = opening_fence(text) {
            let block_number = if mermaid {
                total += 1;
                Some(total)
            } else {
                None
            };
            let index = result.fences.len();
            result.fences.push(FenceSummary {
                open_line: line_number,
                close_line: None,
                mermaid,
                block_number,
            });
            active = Some(ActiveFence {
                index,
                kind,
                length,
                indent,
            });
        }
    }
    result.total_blocks = total;
    if let Some(fence) = active {
        let record = result.fences[fence.index];
        if record.mermaid {
            result.errors.push((
                record.block_number.unwrap_or_default(),
                record.open_line,
                ErrorCode::Fence,
                "unterminated Mermaid fence".to_owned(),
            ));
        }
    }
    result
}

fn make_block(
    source: &SourceFile,
    indent: usize,
    open_line: usize,
    close_line: usize,
    number: usize,
) -> DiagramBlock {
    let mut pieces = Vec::new();
    for line_number in (open_line + 1)..close_line {
        let text = source.line_text(line_number).unwrap_or_default();
        let removed = text
            .bytes()
            .take(indent)
            .take_while(|&byte| byte == b' ')
            .count();
        pieces.push(&text[removed..]);
    }
    DiagramBlock {
        number,
        origin: BlockOrigin::Fence { open_line },
        source: pieces.join("\n"),
    }
}

fn fence_marker(line: &str) -> Option<(FenceKind, usize, usize, &str)> {
    let indent = line.bytes().take_while(|&byte| byte == b' ').count();
    if indent > 3 {
        return None;
    }
    let rest = line.get(indent..)?;
    let first = *rest.as_bytes().first()?;
    let kind = match first {
        b'`' => FenceKind::Backtick,
        b'~' => FenceKind::Tilde,
        _ => return None,
    };
    let length = rest.bytes().take_while(|&byte| byte == first).count();
    (length >= 3).then_some((kind, length, indent, &rest[length..]))
}

fn opening_fence(line: &str) -> Option<(FenceKind, usize, usize, bool)> {
    let (kind, length, indent, tail) = fence_marker(line)?;
    if kind == FenceKind::Backtick && tail.contains('`') {
        return None;
    }
    let info = tail.trim_matches([' ', '\t']);
    let word = info.split([' ', '\t']).next().unwrap_or("");
    Some((
        kind,
        length,
        indent,
        word.eq_ignore_ascii_case("mermaid"),
    ))
}

fn is_closing_fence(line: &str, kind: FenceKind, minimum: usize) -> bool {
    fence_marker(line).is_some_and(|(found_kind, length, _, tail)| {
        found_kind == kind
            && length >= minimum
            && tail.bytes().all(|byte| byte == b' ' || byte == b'\t')
    })
}
