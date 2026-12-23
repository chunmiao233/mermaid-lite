use std::{
    fmt,
    io::{self, Write},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorCode {
    Block,
    Type,
    Syntax,
    Fence,
    Size,
    Render,
    Encoding,
    Io,
    Collision,
    Marker,
    Ref,
    Missing,
    Untracked,
    Stale,
    Modified,
    Manifest,
    Write,
}

impl ErrorCode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Block => "E_BLOCK",
            Self::Type => "E_TYPE",
            Self::Syntax => "E_SYNTAX",
            Self::Fence => "E_FENCE",
            Self::Size => "E_SIZE",
            Self::Render => "E_RENDER",
            Self::Encoding => "E_ENCODING",
            Self::Io => "E_IO",
            Self::Collision => "E_COLLISION",
            Self::Marker => "E_MARKER",
            Self::Ref => "E_REF",
            Self::Missing => "E_MISSING",
            Self::Untracked => "E_UNTRACKED",
            Self::Stale => "E_STALE",
            Self::Modified => "E_MODIFIED",
            Self::Manifest => "E_MANIFEST",
            Self::Write => "E_WRITE",
        }
    }

    pub const fn exit_status(self) -> ExitStatus {
        match self {
            Self::Io | Self::Collision | Self::Write => ExitStatus::Runtime,
            _ => ExitStatus::Failure,
        }
    }
}

#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum ExitStatus {
    #[default]
    Success = 0,
    Failure = 1,
    Usage = 2,
    Runtime = 3,
}

impl ExitStatus {
    pub fn combine(self, other: Self) -> Self {
        self.max(other)
    }
}

#[derive(Debug)]
pub struct Diagnostic {
    path: String,
    line: usize,
    code: &'static str,
    status: ExitStatus,
    is_error: bool,
    block: Option<usize>,
    theme: Option<&'static str>,
    message: String,
}

impl Diagnostic {
    fn make(
        code: &'static str,
        status: ExitStatus,
        is_error: bool,
        path: impl Into<String>,
        line: usize,
        message: impl Into<String>,
    ) -> Self {
        Self {
            path: path.into(),
            line,
            code,
            status,
            is_error,
            block: None,
            theme: None,
            message: message.into(),
        }
    }

    pub fn error(
        code: ErrorCode,
        path: impl Into<String>,
        line: usize,
        message: impl Into<String>,
    ) -> Self {
        Self::make(code.as_str(), code.exit_status(), true, path, line, message)
    }

    pub fn manifest_warning(
        path: impl Into<String>,
        line: usize,
        message: impl Into<String>,
    ) -> Self {
        Self::make("W_MANIFEST", ExitStatus::Success, false, path, line, message)
    }

    pub fn with_block(mut self, block: usize) -> Self {
        self.block = Some(block);
        self
    }

    pub fn with_theme(mut self, theme: &'static str) -> Self {
        self.theme = Some(theme);
        self
    }
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let path = self.path.replace(['\n', '\r'], " ");
        write!(formatter, "{path}:{}: [{}]", self.line, self.code)?;
        if let Some(block) = self.block {
            write!(formatter, " block={block}")?;
        }
        if let Some(theme) = self.theme {
            write!(formatter, " theme={theme}")?;
        }
        let message = self.message.replace(['\n', '\r'], " ");
        write!(formatter, " {message}")
    }
}

#[derive(Default)]
pub struct Reporter {
    diagnostics: Vec<Diagnostic>,
    pub files: usize,
    pub blocks: usize,
    pub written: usize,
    pub cached: usize,
    pub stale: usize,
    pub failed: usize,
    pub updated: usize,
    pub issues: usize,
    status: ExitStatus,
}

impl Reporter {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn report(&mut self, diagnostic: Diagnostic) {
        if diagnostic.is_error {
            self.issues += 1;
            self.status = self.status.combine(diagnostic.status);
        }
        self.diagnostics.push(diagnostic);
    }

    pub fn add_stale(&mut self, amount: usize) {
        self.stale += amount;
        self.status = self.status.combine(ExitStatus::Failure);
    }

    pub fn add_failed(&mut self, amount: usize) {
        self.failed += amount;
        self.status = self.status.combine(ExitStatus::Failure);
    }

    pub fn emit(&self) -> ExitStatus {
        let mut output_ok = true;
        {
            let mut stderr = io::stderr().lock();
            for diagnostic in &self.diagnostics {
                if writeln!(stderr, "{diagnostic}").is_err() {
                    output_ok = false;
                    break;
                }
            }
            if stderr.flush().is_err() {
                output_ok = false;
            }
        }
        {
            let mut stdout = io::stdout().lock();
            let written = writeln!(
                stdout,
                "files={} blocks={} written={} cached={} stale={} failed={} updated={} issues={}",
                self.files,
                self.blocks,
                self.written,
                self.cached,
                self.stale,
                self.failed,
                self.updated,
                self.issues
            );
            if written.is_err() || stdout.flush().is_err() {
                output_ok = false;
            }
        }
        if output_ok {
            self.status
        } else {
            self.status.combine(ExitStatus::Runtime)
        }
    }
}
