use std::{
    fmt,
    path::{Path, PathBuf},
};

use clap::{Args, Parser, Subcommand};

pub const CLI_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const MAX_DIMENSION: u32 = 16_384;
pub const MAX_CANVAS_PIXELS: u64 = 33_554_432;
pub const LIGHT_BACKGROUND: &str = "#ffffff";
pub const DARK_BACKGROUND: &str = "#1f2020";

#[repr(u8)]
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

#[repr(u8)]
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
pub struct Scale(u32);

impl Default for Scale {
    fn default() -> Self {
        Self(1000)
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
        let scale = fraction_value * 10u32.pow(3 - fraction.len() as u32);
        let value = whole.parse::<u32>().ok()?.checked_mul(1000)?.checked_add(scale)?;
        (100..=8000).contains(&value).then_some(Self(value))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RenderParams {
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub scale: Scale,
    pub background: Option<Color>,
}

impl RenderParams {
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

#[derive(Debug, Clone)]
pub struct RenderRequest {
    pub input: PathBuf,
    pub output: PathBuf,
    pub block: Option<usize>,
    pub format: OutputFormat,
    pub theme: Theme,
    pub params: RenderParams,
}

#[derive(Debug, Clone)]
pub struct BuildRequest {
    pub root: PathBuf,
    pub output_dir: PathBuf,
    pub format: OutputFormat,
    pub themes: ThemeSelection,
    pub params: RenderParams,
    pub write: bool,
    pub check: bool,
}

#[derive(Parser)]
#[command(
    name = "mermaid-lite",
    version,
    about = "Render Mermaid diagrams without a browser. No Node. No Chromium.",
    disable_help_subcommand = true
)]
struct RawCli {
    #[command(subcommand)]
    command: RawCommand,
}

#[derive(Subcommand)]
enum RawCommand {
    /// Render one diagram from a .mmd, .md, or .markdown file
    Render(RenderArgs),
    /// Recursively compile Mermaid blocks in Markdown files
    Build(BuildArgs),
}

#[derive(Args)]
struct RenderArgs {
    /// Input .mmd, .md, or .markdown file
    #[arg(value_name = "INPUT")]
    input: PathBuf,
    /// Output file ending in .svg or .png
    #[arg(short = 'o', long = "output", value_name = "FILE")]
    output: PathBuf,
    /// Markdown Mermaid block number, 1-based
    #[arg(long = "block", value_name = "N")]
    block: Option<String>,
    /// Output format
    #[arg(short = 'f', long = "format", value_name = "svg|png")]
    format: Option<String>,
    /// Theme
    #[arg(long = "theme", value_name = "light|dark")]
    theme: Option<String>,
    /// Canvas width in CSS px, 1-16384
    #[arg(long = "width", value_name = "W")]
    width: Option<String>,
    /// Canvas height in CSS px, 1-16384
    #[arg(long = "height", value_name = "H")]
    height: Option<String>,
    /// Scale factor, 0.1-8 with up to 3 decimals
    #[arg(long = "scale", value_name = "S")]
    scale: Option<String>,
    /// transparent or #RRGGBB
    #[arg(long = "background", value_name = "COLOR")]
    background: Option<String>,
}

#[derive(Args)]
struct BuildArgs {
    /// Existing directory to scan recursively for Markdown files
    #[arg(value_name = "ROOT")]
    root: PathBuf,
    /// Output directory
    #[arg(short = 'o', long = "output", value_name = "DIR")]
    output: PathBuf,
    /// Output format
    #[arg(short = 'f', long = "format", value_name = "svg|png")]
    format: Option<String>,
    /// Theme selection
    #[arg(long = "theme", value_name = "light|dark|both")]
    theme: Option<String>,
    /// Canvas width in CSS px, 1-16384
    #[arg(long = "width", value_name = "W")]
    width: Option<String>,
    /// Canvas height in CSS px, 1-16384
    #[arg(long = "height", value_name = "H")]
    height: Option<String>,
    /// Scale factor, 0.1-8 with up to 3 decimals
    #[arg(long = "scale", value_name = "S")]
    scale: Option<String>,
    /// transparent or #RRGGBB
    #[arg(long = "background", value_name = "COLOR")]
    background: Option<String>,
    /// Synchronize managed Markdown image references
    #[arg(long = "write")]
    write: bool,
    /// Verify requested exports read-only
    #[arg(long = "check")]
    check: bool,
}

pub enum Action {
    Render(RenderRequest),
    Build(BuildRequest),
}

pub fn parse_env() -> Result<Action, String> {
    convert(RawCli::parse())
}

fn convert(raw: RawCli) -> Result<Action, String> {
    match raw.command {
        RawCommand::Build(args) => {
            if args.root.as_os_str().is_empty() || args.output.as_os_str().is_empty() {
                return Err("paths must not be empty".to_owned());
            }
            let (format, themes, params) = parse_common(
                args.format,
                args.theme,
                args.width,
                args.height,
                args.scale,
                args.background,
            )?;
            Ok(Action::Build(BuildRequest {
                root: args.root,
                output_dir: args.output,
                format: format.unwrap_or_default(),
                themes: themes.unwrap_or_default(),
                params,
                write: args.write,
                check: args.check,
            }))
        }
        RawCommand::Render(args) => {
            if args.input.as_os_str().is_empty() || args.output.as_os_str().is_empty() {
                return Err("paths must not be empty".to_owned());
            }
            let (format, theme_selection, params) = parse_common(
                args.format,
                args.theme,
                args.width,
                args.height,
                args.scale,
                args.background,
            )?;
            let inferred = OutputFormat::from_output_path(&args.output)
                .ok_or_else(|| "output must end in .svg or .png".to_owned())?;
            if format.is_some_and(|explicit| explicit != inferred) {
                return Err("--format does not match output suffix".to_owned());
            }
            let theme = match theme_selection.unwrap_or_default() {
                ThemeSelection::Light => Theme::Light,
                ThemeSelection::Dark => Theme::Dark,
                ThemeSelection::Both => {
                    return Err("--theme both is only valid for build".to_owned());
                }
            };
            let extension = args.input.extension().and_then(|value| value.to_str());
            let markdown = match extension {
                Some(value)
                    if value.eq_ignore_ascii_case("md")
                        || value.eq_ignore_ascii_case("markdown") =>
                {
                    true
                }
                Some(value) if value.eq_ignore_ascii_case("mmd") => false,
                _ => return Err("input must be .mmd, .md, or .markdown".to_owned()),
            };
            let block_arg = match args.block {
                Some(value) => {
                    Some(parse_block(&value).ok_or_else(|| "invalid --block".to_owned())?)
                }
                None => None,
            };
            if !markdown && block_arg.is_some() {
                return Err("--block is only valid for Markdown input".to_owned());
            }
            let block = if markdown {
                Some(block_arg.unwrap_or(1))
            } else {
                None
            };
            Ok(Action::Render(RenderRequest {
                input: args.input,
                output: args.output,
                block,
                format: inferred,
                theme,
                params,
            }))
        }
    }
}

fn parse_common(
    format: Option<String>,
    theme: Option<String>,
    width: Option<String>,
    height: Option<String>,
    scale: Option<String>,
    background: Option<String>,
) -> Result<(Option<OutputFormat>, Option<ThemeSelection>, RenderParams), String> {
    let format = parse_opt(format, "--format", OutputFormat::parse_cli)?;
    let theme = parse_opt(theme, "--theme", ThemeSelection::parse_cli)?;
    let width = parse_opt(width, "--width", parse_dimension)?;
    let height = parse_opt(height, "--height", parse_dimension)?;
    let scale = parse_opt(scale, "--scale", Scale::parse_cli)?.unwrap_or_default();
    let background = parse_opt(background, "--background", Color::parse_cli)?;
    Ok((
        format,
        theme,
        RenderParams {
            width,
            height,
            scale,
            background,
        },
    ))
}

fn parse_opt<T>(
    value: Option<String>,
    label: &str,
    parse: impl FnOnce(&str) -> Option<T>,
) -> Result<Option<T>, String> {
    let Some(value) = value else {
        return Ok(None);
    };
    parse(&value)
        .map(Some)
        .ok_or_else(|| format!("invalid {label}"))
}

fn parse_dimension(text: &str) -> Option<u32> {
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    text.parse::<u32>()
        .ok()
        .filter(|value| (1..=MAX_DIMENSION).contains(value))
}

fn parse_block(text: &str) -> Option<usize> {
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let value = text.parse::<usize>().ok()?;
    (value > 0).then_some(value)
}
