use std::{
    any::Any,
    fmt,
    panic::{self, AssertUnwindSafe},
    sync::OnceLock,
};

use mermaid_rs_renderer::{
    compute_layout, parse_mermaid_strict, render_svg as upstream_render_svg,
    DiagramKind::{Class, Flowchart, Sequence},
    LayoutConfig, Theme as UpstreamTheme,
};
use resvg::{
    tiny_skia,
    usvg::{self, fontdb},
};

use crate::cli::{Color, OutputFormat, RenderParams, Theme, MAX_CANVAS_PIXELS, MAX_DIMENSION};
use crate::diag::ErrorCode;
use crate::fsutil::sha256_hex;
use crate::syntax::ValidatedDiagram;

pub const ENGINE_VERSION: &str = "0.3.1";
pub const RESVG_VERSION: &str = "0.47.0";
pub const FONT_SHA256: &str =
    "a3041811a78c361b1de50f953c805e0244951c21c5bd412f7232ef0d899af0da";
const FONT_FAMILY: &str = "Noto Sans SC, sans-serif";
const FONT_NAME: &str = "Noto Sans SC";
const SIZE_ERROR: &str =
    "final canvas dimensions exceed 16384 pixels per side or 33554432 total pixels";
const EMBEDDED_FONT: &[u8] = include_bytes!("../assets/fonts/NotoSansSC[wght].ttf");
static FONT_VERIFIED: OnceLock<Result<(), String>> = OnceLock::new();

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineError {
    pub code: ErrorCode,
    pub line: Option<usize>,
    pub message: String,
}

impl EngineError {
    fn new(code: ErrorCode, line: Option<usize>, message: impl Into<String>) -> Self {
        Self {
            code,
            line,
            message: message.into(),
        }
    }
}

pub fn parse_check(source: &str) -> Result<(), EngineError> {
    catch_panic(|| {
        let header = first_effective_line(source);
        let graph = parse_mermaid_strict(source)
            .map_err(|error| map_upstream_error(error, source, header, ErrorCode::Syntax))?;
        ensure_supported(&graph.graph.kind, header)
    })
}

fn render_svg(source: &str, theme: Theme) -> Result<String, EngineError> {
    let header = first_effective_line(source);
    let graph = parse_mermaid_strict(source)
        .map_err(|error| map_upstream_error(error, source, header, ErrorCode::Syntax))?;
    ensure_supported(&graph.graph.kind, header)?;
    let mut selected = match theme {
        Theme::Light => UpstreamTheme::modern(),
        Theme::Dark => UpstreamTheme::dark(),
    };
    selected.font_family = FONT_FAMILY.to_owned();
    let config = LayoutConfig::default();
    let layout = compute_layout(&graph.graph, &selected, &config);
    upstream_render_svg(&layout, &selected, &config).finish(source, header)
}

trait SvgResult {
    fn finish(self, source: &str, header: Option<usize>) -> Result<String, EngineError>;
}

impl SvgResult for String {
    fn finish(self, _source: &str, _header: Option<usize>) -> Result<String, EngineError> {
        Ok(self)
    }
}

impl<E: fmt::Debug> SvgResult for Result<String, E> {
    fn finish(self, source: &str, header: Option<usize>) -> Result<String, EngineError> {
        self.map_err(|error| map_upstream_error(error, source, header, ErrorCode::Render))
    }
}

fn ensure_supported(
    kind: &mermaid_rs_renderer::DiagramKind,
    header: Option<usize>,
) -> Result<(), EngineError> {
    if matches!(kind, Flowchart | Sequence | Class) {
        Ok(())
    } else {
        Err(EngineError::new(
            ErrorCode::Type,
            header,
            format!("unsupported diagram type {kind:?}"),
        ))
    }
}

fn catch_panic<T>(
    operation: impl FnOnce() -> Result<T, EngineError>,
) -> Result<T, EngineError> {
    match panic::catch_unwind(AssertUnwindSafe(operation)) {
        Ok(result) => result,
        Err(payload) => Err(EngineError::new(
            ErrorCode::Render,
            None,
            format!("engine panicked: {}", panic_message(&*payload)),
        )),
    }
}

fn panic_message(payload: &(dyn Any + Send)) -> String {
    let raw = payload
        .downcast_ref::<&'static str>()
        .map(|value| (*value).to_owned())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "unknown panic".to_owned());
    let cleaned = clean(&raw);
    if cleaned.is_empty() {
        "unknown panic".to_owned()
    } else {
        cleaned
    }
}

fn first_effective_line(source: &str) -> Option<usize> {
    source.split('\n').enumerate().find_map(|(index, line)| {
        let trimmed = line.trim_matches([' ', '\t', '\r']);
        (!trimmed.is_empty() && !trimmed.starts_with("%%")).then_some(index + 1)
    })
}

fn map_upstream_error<E: fmt::Debug>(
    error: E,
    source: &str,
    header: Option<usize>,
    code: ErrorCode,
) -> EngineError {
    let raw = format!("{error:?}");
    let reason = upstream_reason(&raw);
    let line_count = source.split('\n').count().max(1);
    if let Some(line) = upstream_line(&raw).filter(|line| *line > 1 && *line <= line_count) {
        return EngineError::new(code, Some(line), reason);
    }
    EngineError::new(
        code,
        header,
        format!("engine location unavailable: {reason}"),
    )
}

fn upstream_line(raw: &str) -> Option<usize> {
    let lower = raw.to_ascii_lowercase();
    for key in ["line_number", "line_no", "line"] {
        if let Some(index) = lower.find(key) {
            let rest = raw[index + key.len()..]
                .trim_start_matches(|character: char| !character.is_ascii_digit());
            let length = rest.bytes().take_while(|byte| byte.is_ascii_digit()).count();
            if length > 0 {
                if let Ok(line) = rest[..length].parse::<usize>() {
                    return Some(line);
                }
            }
        }
    }
    None
}

fn quoted(text: &str) -> Option<&str> {
    let open = text.find('"')? + 1;
    let end = text[open..].find('"')?;
    Some(&text[open..open + end])
}

fn upstream_reason(raw: &str) -> String {
    let lower = raw.to_ascii_lowercase();
    for key in ["message", "msg", "reason", "error"] {
        if let Some(index) = lower.find(key)
            && let Some(value) = quoted(&raw[index + key.len()..])
        {
            let cleaned = clean(value);
            if !cleaned.is_empty() {
                return cleaned;
            }
        }
    }
    let fallback = raw
        .trim()
        .trim_start_matches('[')
        .trim_end_matches(']');
    let value = quoted(raw).unwrap_or(fallback);
    let cleaned = clean(value);
    if cleaned.is_empty() {
        "upstream engine error".to_owned()
    } else {
        cleaned
    }
}

fn clean(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn render_validated(
    validated: &ValidatedDiagram,
    theme: Theme,
    format: OutputFormat,
    params: RenderParams,
) -> Result<Vec<u8>, EngineError> {
    catch_panic(|| {
        let raw = render_svg(&validated.engine_source, theme)?;
        let prepared = finalize_svg(&raw, params, theme)
            .map_err(|(code, message)| EngineError::new(code, None, message))?;
        match format {
            OutputFormat::Svg => Ok(prepared.svg.into_bytes()),
            OutputFormat::Png => {
                rasterize_png(&prepared.svg, prepared.width, prepared.height)
                    .map_err(|message| EngineError::new(ErrorCode::Render, None, message))
            }
        }
    })
}

#[derive(Debug, Clone, Copy)]
struct ViewBox {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

impl ViewBox {
    fn new(x: f64, y: f64, width: f64, height: f64) -> Option<Self> {
        ([x, y, width, height]
            .iter()
            .all(|value| value.is_finite())
            && width > 0.0
            && height > 0.0)
            .then_some(Self {
                x,
                y,
                width,
                height,
            })
    }
}

struct PreparedSvg {
    svg: String,
    width: u32,
    height: u32,
}

struct ParsedSvg {
    root: (usize, usize),
    background: (usize, usize),
    view_box: ViewBox,
}

fn finalize_svg(
    source_svg: &str,
    params: RenderParams,
    theme: Theme,
) -> Result<PreparedSvg, (ErrorCode, String)> {
    let parsed = scan_svg(source_svg).map_err(|message| (ErrorCode::Render, message))?;
    let (width, height) = compute_canvas(parsed.view_box, params)
        .ok_or_else(|| (ErrorCode::Size, SIZE_ERROR.to_owned()))?;
    let fill = match params.background_color(theme) {
        Color::Transparent => "none".to_owned(),
        color => color.to_string(),
    };
    let expanded = expand_view_box(parsed.view_box, width, height)
        .ok_or_else(|| (ErrorCode::Render, "expanded SVG viewBox is invalid".to_owned()))?;
    build_svg(source_svg, parsed, expanded, width, height, &fill)
        .map_err(|message| (ErrorCode::Render, message))
}

fn compute_canvas(source: ViewBox, params: RenderParams) -> Option<(u32, u32)> {
    let factor = f64::from(params.scale.milli()) / 1000.0;
    let (base_width, base_height) = match (params.width, params.height) {
        (None, None) => (source.width, source.height),
        (Some(width), None) => (
            f64::from(width),
            f64::from(width) * source.height / source.width,
        ),
        (None, Some(height)) => (
            f64::from(height) * source.width / source.height,
            f64::from(height),
        ),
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

fn expand_view_box(view_box: ViewBox, width: u32, height: u32) -> Option<ViewBox> {
    let target = f64::from(width) / f64::from(height);
    let current = view_box.width / view_box.height;
    let new_width = if current < target {
        view_box.height * target
    } else {
        view_box.width
    };
    let new_height = if current > target {
        view_box.width / target
    } else {
        view_box.height
    };
    let x = view_box.x - (new_width - view_box.width) * 0.5;
    let y = view_box.y - (new_height - view_box.height) * 0.5;
    ViewBox::new(x, y, new_width, new_height)
}

fn build_svg(
    source: &str,
    parsed: ParsedSvg,
    view_box: ViewBox,
    width: u32,
    height: u32,
    fill: &str,
) -> Result<PreparedSvg, String> {
    let parts = [view_box.x, view_box.y, view_box.width, view_box.height].map(format_number);
    let view_box_text = parts.join(" ");
    let width_text = width.to_string();
    let height_text = height.to_string();
    let mut root = source[parsed.root.0..parsed.root.1].to_owned();
    if let Some((_, start, end)) = attr_span(&root, "style") {
        let style = strip_css(&root[start..end], &["max-width", "aspect-ratio"]);
        root = set_attr(&root, "style", &style);
    }
    for (name, value) in [
        ("width", width_text.as_str()),
        ("height", height_text.as_str()),
        ("viewBox", view_box_text.as_str()),
    ] {
        root = set_attr(&root, name, value);
    }
    let mut background = source[parsed.background.0..parsed.background.1].to_owned();
    for name in ["opacity", "fill-opacity"] {
        background = set_attr(&background, name, "");
    }
    if let Some((_, start, end)) = attr_span(&background, "style") {
        let style = strip_css(&background[start..end], &["fill", "fill-opacity", "opacity"]);
        background = set_attr(&background, "style", &style);
    }
    for (name, value) in [
        ("x", parts[0].as_str()),
        ("y", parts[1].as_str()),
        ("width", parts[2].as_str()),
        ("height", parts[3].as_str()),
        ("fill", fill),
    ] {
        background = set_attr(&background, name, value);
    }
    let output = format!(
        "{}{}{}{}{}",
        &source[..parsed.root.0],
        root,
        &source[parsed.root.1..parsed.background.0],
        background,
        &source[parsed.background.1..]
    );
    usvg::Tree::from_str(&output, &usvg::Options::default())
        .map_err(|error| format!("final SVG failed validation: {error}"))?;
    Ok(PreparedSvg {
        svg: output,
        width,
        height,
    })
}

fn scan_svg(source: &str) -> Result<ParsedSvg, String> {
    let mut position = if source.starts_with('\u{feff}') { 3 } else { 0 };
    let mut depth = 0usize;
    let mut root = None;
    let mut background = None;
    let mut view_box = None;
    let mut shapes = 0usize;
    while let Some(offset) = source[position..].find('<') {
        position += offset;
        let rest = &source[position..];
        if rest.starts_with("</") {
            position = until(source, position + 2, ">")?;
            depth = depth.saturating_sub(1);
            continue;
        }
        if rest.starts_with("<!--") {
            position = until(source, position + 4, "-->")?;
            continue;
        }
        if rest.starts_with("<!") || rest.starts_with("<?") {
            position = until(source, position + 2, ">")?;
            continue;
        }
        let (name, end, self_closing) = tag_at(source, position)?;
        let local = name.rsplit_once(':').map_or(name, |(_, local)| local);
        if depth == 0 {
            if root.is_some() || local != "svg" {
                return Err("invalid SVG root".to_owned());
            }
            let tag = &source[position..end];
            let value = attr_span(tag, "viewBox")
                .map(|(_, start, stop)| &tag[start..stop])
                .ok_or_else(|| "missing viewBox".to_owned())?;
            view_box = Some(parse_view_box(value)?);
            root = Some((position, end));
        } else if depth == 1 && background.is_none() && local == "rect" {
            background = Some((position, end));
        } else if is_shape(local) {
            shapes += 1;
        }
        if !self_closing {
            depth += 1;
        }
        position = end;
    }
    let root = root.ok_or_else(|| "missing SVG root".to_owned())?;
    let background = background.ok_or_else(|| "missing background rect".to_owned())?;
    let view_box = view_box.ok_or_else(|| "missing viewBox".to_owned())?;
    if shapes == 0 {
        return Err("invalid SVG: diagram contains no renderable shapes".to_owned());
    }
    Ok(ParsedSvg {
        root,
        background,
        view_box,
    })
}

fn tag_at(source: &str, start: usize) -> Result<(&str, usize, bool), String> {
    let end = until(source, start, ">")?;
    let inside = &source[start + 1..end - 1];
    let name_end = inside
        .find(|character: char| character.is_ascii_whitespace() || character == '/')
        .map_or(inside.len(), |offset| offset);
    Ok((&inside[..name_end], end, inside.ends_with('/')))
}

fn attr_span(tag: &str, name: &str) -> Option<(usize, usize, usize)> {
    let needle = format!(" {name}=\"");
    let at = tag.find(&needle)?;
    let value_start = at + needle.len();
    let value_end = value_start + tag[value_start..].find('"')?;
    Some((at + 1, value_start, value_end))
}

fn set_attr(tag: &str, name: &str, value: &str) -> String {
    if let Some((start, value_start, value_end)) = attr_span(tag, name) {
        if value.is_empty() {
            return format!("{}{}", &tag[..start - 1], &tag[value_end + 1..]);
        }
        return format!(
            "{}{}{}",
            &tag[..value_start],
            escape_xml(value),
            &tag[value_end..]
        );
    }
    if value.is_empty() {
        return tag.to_owned();
    }
    let position = tag.len() - if tag.ends_with("/>") { 2 } else { 1 };
    format!(
        "{} {name}=\"{}\"{}",
        &tag[..position],
        escape_xml(value),
        &tag[position..]
    )
}

fn escape_xml(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn strip_css(style: &str, drops: &[&str]) -> String {
    style
        .split(';')
        .map(str::trim)
        .filter(|declaration| {
            if declaration.is_empty() {
                return false;
            }
            !declaration
                .split_once(':')
                .is_some_and(|(name, _)| drops.iter().any(|property| name.trim().eq_ignore_ascii_case(property)))
        })
        .collect::<Vec<_>>()
        .join("; ")
}

fn is_shape(name: &str) -> bool {
    matches!(
        name,
        "path" | "rect" | "circle" | "ellipse" | "line" | "polyline" | "polygon" | "use" | "image"
    )
}

fn parse_view_box(value: &str) -> Result<ViewBox, String> {
    let numbers = value
        .split(|character: char| character.is_ascii_whitespace() || character == ',')
        .filter(|part| !part.is_empty())
        .map(|part| {
            part.parse::<f64>()
                .map_err(|_| "invalid SVG viewBox".to_owned())
        })
        .collect::<Result<Vec<_>, _>>()?;
    if numbers.len() != 4 {
        return Err("invalid SVG viewBox".to_owned());
    }
    ViewBox::new(numbers[0], numbers[1], numbers[2], numbers[3])
        .ok_or_else(|| "invalid SVG viewBox".to_owned())
}

fn format_number(value: f64) -> String {
    if value == 0.0 {
        "0".to_owned()
    } else {
        value.to_string()
    }
}

fn until(source: &str, start: usize, needle: &str) -> Result<usize, String> {
    Ok(start
        + source[start..]
            .find(needle)
            .ok_or_else(|| "invalid SVG XML".to_owned())?
        + needle.len())
}

fn verify_font() -> Result<(), String> {
    FONT_VERIFIED
        .get_or_init(|| {
            let actual = sha256_hex(EMBEDDED_FONT);
            if actual == FONT_SHA256 {
                Ok(())
            } else {
                Err(format!(
                    "embedded font SHA-256 mismatch: expected {FONT_SHA256}, got {actual}"
                ))
            }
        })
        .clone()
}

fn has_font(database: &fontdb::Database, family: fontdb::Family<'_>) -> bool {
    let families = [family];
    database
        .query(&fontdb::Query {
            families: &families,
            weight: fontdb::Weight::NORMAL,
            stretch: fontdb::Stretch::Normal,
            style: fontdb::Style::Normal,
        })
        .is_some()
}

fn configure_usvg(options: &mut usvg::Options) -> Result<(), String> {
    verify_font()?;
    options.font_family = FONT_FAMILY.to_owned();
    let database = options.fontdb_mut();
    *database = fontdb::Database::new();
    database.load_font_data(EMBEDDED_FONT.to_vec());
    if !has_font(database, fontdb::Family::Name(FONT_NAME)) {
        return Err(format!(
            "embedded font did not register family {FONT_NAME:?}"
        ));
    }
    database.set_sans_serif_family(FONT_NAME.to_owned());
    if !has_font(database, fontdb::Family::SansSerif) {
        return Err(format!(
            "embedded font family {FONT_NAME:?} was not registered as sans-serif"
        ));
    }
    Ok(())
}

fn rasterize_png(svg: &str, width: u32, height: u32) -> Result<Vec<u8>, String> {
    let mut options = usvg::Options::default();
    configure_usvg(&mut options)?;
    let tree =
        usvg::Tree::from_str(svg, &options).map_err(|error| format!("failed to parse SVG: {error}"))?;
    let size = tree.size();
    if !size.width().is_finite()
        || !size.height().is_finite()
        || (size.width() - width as f32).abs() > 0.01
        || (size.height() - height as f32).abs() > 0.01
    {
        return Err("final SVG viewport size does not match target canvas".to_owned());
    }
    let mut pixmap = tiny_skia::Pixmap::new(width, height)
        .ok_or_else(|| format!("failed to allocate {width}x{height} canvas"))?;
    resvg::render(
        &tree,
        tiny_skia::Transform::identity(),
        &mut pixmap.as_mut(),
    );
    pixmap
        .encode_png()
        .map_err(|error| format!("failed to encode PNG: {error}"))
}
