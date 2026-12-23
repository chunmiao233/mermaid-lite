use std::fmt;
use std::path::{Path, PathBuf};

use crate::consts::{
    DARK_BACKGROUND, DEFAULT_SCALE_MILLI, LIGHT_BACKGROUND, MAX_CANVAS_PIXELS, MAX_DIMENSION,
    MAX_SCALE_MILLI, MIN_SCALE_MILLI,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Theme {
    Light,
    Dark,
}

impl Theme {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ThemeSelection {
    #[default]
    Light,
    Dark,
    Both,
}

impl ThemeSelection {
    pub fn parse_cli(text: &str) -> Option<Self> {
        match text {
            "light" => Some(Self::Light),
            "dark" => Some(Self::Dark),
            "both" => Some(Self::Both),
            _ => None,
        }
    }

    pub const fn themes(self) -> &'static [Theme] {
        match self {
            Self::Light => &[Theme::Light],
            Self::Dark => &[Theme::Dark],
            Self::Both => &[Theme::Light, Theme::Dark],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Color {
    Transparent,
    Rgb(u8, u8, u8),
}

impl Color {
    pub fn parse_cli(text: &str) -> Option<Self> {
        if text == "transparent" {
            return Some(Self::Transparent);
        }
        let hex = text.strip_prefix('#')?;
        if hex.len() != 6 || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return None;
        }
        let value = u32::from_str_radix(hex, 16).ok()?;
        Some(Self::Rgb(
            (value >> 16) as u8,
            (value >> 8) as u8,
            value as u8,
        ))
    }
}

impl fmt::Display for Color {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Transparent => formatter.write_str("transparent"),
            Self::Rgb(red, green, blue) => {
                write!(formatter, "#{red:02x}{green:02x}{blue:02x}")
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OutputFormat {
    #[default]
    Svg,
    Png,
}

impl OutputFormat {
    pub fn parse_cli(text: &str) -> Option<Self> {
        match text {
            "svg" => Some(Self::Svg),
            "png" => Some(Self::Png),
            _ => None,
        }
    }

    pub fn from_output_path(path: &Path) -> Option<Self> {
        let extension = path.extension()?.to_str()?;
        if extension.eq_ignore_ascii_case("svg") {
            Some(Self::Svg)
        } else if extension.eq_ignore_ascii_case("png") {
            Some(Self::Png)
        } else {
            None
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Svg => "svg",
            Self::Png => "png",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputKind {
    MermaidFile,
    Markdown,
}

impl InputKind {
    pub fn from_path(path: &Path) -> Option<Self> {
        let extension = path.extension()?.to_str()?;
        if extension.eq_ignore_ascii_case("mmd") {
            Some(Self::MermaidFile)
        } else if extension.eq_ignore_ascii_case("md")
            || extension.eq_ignore_ascii_case("markdown")
        {
            Some(Self::Markdown)
        } else {
            None
        }
    }

    pub fn is_supported_build_path(path: &Path) -> bool {
        matches!(Self::from_path(path), Some(Self::Markdown))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Scale(u32);

impl Default for Scale {
    fn default() -> Self {
        Self(DEFAULT_SCALE_MILLI)
    }
}

impl Scale {
    pub const fn milli(self) -> u32 {
        self.0
    }

    pub fn parse_cli(text: &str) -> Option<Self> {
        if text.ends_with('.') {
            return None;
        }
        let (whole, fraction) = text.split_once('.').unwrap_or((text, ""));
        let all_digits = |value: &str| value.bytes().all(|byte| byte.is_ascii_digit());
        if whole.is_empty()
            || fraction.len() > 3
            || !all_digits(whole)
            || !all_digits(fraction)
        {
            return None;
        }
        let fraction_value = if fraction.is_empty() {
            0
        } else {
            fraction.parse::<u32>().ok()?
        };
        let value = whole
            .parse::<u32>()
            .ok()?
            .checked_mul(1000)?
            .checked_add(fraction_value * 10u32.pow(3 - fraction.len() as u32))?;
        (MIN_SCALE_MILLI..=MAX_SCALE_MILLI)
            .contains(&value)
            .then_some(Self(value))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SizeSpec {
    pub width: Option<u32>,
    pub height: Option<u32>,
}

impl SizeSpec {
    pub const fn new(width: Option<u32>, height: Option<u32>) -> Self {
        Self { width, height }
    }

    pub fn compute_canvas(self, source: ViewBox, scale: Scale) -> Option<(u32, u32)> {
        let factor = f64::from(scale.0) / 1000.0;
        let (source_width, source_height) = (source.width(), source.height());
        let (base_width, base_height) = match (self.width, self.height) {
            (None, None) => (source_width, source_height),
            (Some(width), None) => {
                (f64::from(width), f64::from(width) * source_height / source_width)
            }
            (None, Some(height)) => {
                (f64::from(height) * source_width / source_height, f64::from(height))
            }
            (Some(width), Some(height)) => (f64::from(width), f64::from(height)),
        };
        let convert = |value: f64| {
            let rounded = (value * factor).round();
            if !rounded.is_finite() || rounded > f64::from(MAX_DIMENSION) {
                return None;
            }
            Some(rounded.max(1.0) as u32)
        };
        let width = convert(base_width)?;
        let height = convert(base_height)?;
        (u64::from(width) * u64::from(height) <= MAX_CANVAS_PIXELS).then_some((width, height))
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewBox {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

impl ViewBox {
    pub fn new(x: f64, y: f64, width: f64, height: f64) -> Option<Self> {
        let valid = [x, y, width, height]
            .iter()
            .all(|value| value.is_finite())
            && width > 0.0
            && height > 0.0;
        valid.then_some(Self {
            x,
            y,
            width,
            height,
        })
    }

    pub const fn x(self) -> f64 {
        self.x
    }

    pub const fn y(self) -> f64 {
        self.y
    }

    pub const fn width(self) -> f64 {
        self.width
    }

    pub const fn height(self) -> f64 {
        self.height
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RenderParams {
    size: SizeSpec,
    scale: Scale,
    background: Option<Color>,
}

impl RenderParams {
    pub const fn new(size: SizeSpec, scale: Scale, background: Option<Color>) -> Self {
        Self {
            size,
            scale,
            background,
        }
    }

    pub const fn size(self) -> SizeSpec {
        self.size
    }

    pub const fn scale(self) -> Scale {
        self.scale
    }

    pub fn cache_width(self) -> u32 {
        self.size.width.unwrap_or(0)
    }

    pub fn cache_height(self) -> u32 {
        self.size.height.unwrap_or(0)
    }

    pub fn background_color(self, theme: Theme) -> Color {
        self.background.unwrap_or(match theme {
            Theme::Light => Color::Rgb(255, 255, 255),
            Theme::Dark => Color::Rgb(31, 32, 32),
        })
    }

    pub fn background_string(self, theme: Theme) -> String {
        match self.background {
            Some(color) => color.to_string(),
            None => match theme {
                Theme::Light => LIGHT_BACKGROUND,
                Theme::Dark => DARK_BACKGROUND,
            }
            .to_owned(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderRequest {
    pub input: PathBuf,
    pub output: PathBuf,
    pub block: Option<usize>,
    pub format: OutputFormat,
    pub theme: Theme,
    pub params: RenderParams,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildRequest {
    pub root: PathBuf,
    pub output_dir: PathBuf,
    pub format: OutputFormat,
    pub themes: ThemeSelection,
    pub params: RenderParams,
    pub write: bool,
    pub check: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockOrigin {
    Standalone,
    MarkdownFence { open_line: usize },
}

impl BlockOrigin {
    pub const fn opening_line(self) -> usize {
        match self {
            Self::Standalone => 1,
            Self::MarkdownFence { open_line } => open_line,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiagramBlock {
    pub number: usize,
    pub origin: BlockOrigin,
    pub source: String,
}

impl DiagramBlock {
    pub const fn source_line(&self, line: usize) -> usize {
        match self.origin {
            BlockOrigin::Standalone => line,
            BlockOrigin::MarkdownFence { open_line } => open_line + line,
        }
    }
}
