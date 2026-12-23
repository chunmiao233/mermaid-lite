use std::{
    collections::BTreeMap,
    fmt::Write as _,
    fs,
    io::{self, ErrorKind},
    path::{Path, PathBuf},
};

use serde_json::Value;

use crate::{
    cli::{OutputFormat, RenderParams, Theme, CLI_VERSION},
    engine::{ENGINE_VERSION, FONT_SHA256, RESVG_VERSION},
    fsutil::{atomic_write, sha256_hex},
};

pub const MANIFEST_FILE_NAME: &str = ".mermaid-lite.json";
const CACHE_SCHEMA: u64 = 1;
const DIGEST_LEN: usize = 64;

pub fn normalize_cache_source(source: &str) -> String {
    let stripped = source.strip_prefix('\u{feff}').unwrap_or(source);
    stripped.replace("\r\n", "\n")
}

pub fn compute_key(
    source: &str,
    format: OutputFormat,
    theme: Theme,
    params: RenderParams,
) -> String {
    let normalized = normalize_cache_source(source);
    let background = params.background_string(theme);
    let fields = (
        CACHE_SCHEMA,
        CLI_VERSION,
        ENGINE_VERSION,
        RESVG_VERSION,
        FONT_SHA256,
        normalized,
        format.as_str(),
        theme.as_str(),
        params.width.unwrap_or(0),
        params.height.unwrap_or(0),
        params.scale.milli(),
        background,
    );
    sha256_hex(&serde_json::to_vec(&fields).expect("serializing cache key cannot fail"))
}

#[derive(Clone)]
struct Entry {
    key: String,
    sha256: String,
}

#[derive(Default)]
pub struct Manifest {
    entries: BTreeMap<String, Entry>,
}

impl Manifest {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn remove(&mut self, path: &str) {
        self.entries.remove(path);
    }

    pub fn record(&mut self, path: &str, key: &str, bytes: &[u8]) {
        self.entries.insert(
            path.to_owned(),
            Entry {
                key: key.to_owned(),
                sha256: sha256_hex(bytes),
            },
        );
    }

    fn parse(bytes: &[u8]) -> Result<Self, String> {
        if bytes.starts_with(&[0xef, 0xbb, 0xbf]) {
            return Err("UTF-8 BOM is not allowed".to_owned());
        }
        let value: Value = serde_json::from_slice(bytes).map_err(|error| error.to_string())?;
        let root = value
            .as_object()
            .filter(|object| {
                object.len() == 2
                    && object.contains_key("schema")
                    && object.contains_key("entries")
            })
            .ok_or_else(|| "invalid manifest root".to_owned())?;
        if root.get("schema").and_then(Value::as_u64) != Some(CACHE_SCHEMA) {
            return Err("unsupported schema".to_owned());
        }
        let raw_entries = root
            .get("entries")
            .and_then(Value::as_object)
            .ok_or_else(|| "invalid entries".to_owned())?;
        let mut entries = BTreeMap::new();
        for (path, raw) in raw_entries {
            let fields = raw
                .as_object()
                .filter(|object| object.len() == 2)
                .ok_or_else(|| "invalid entry".to_owned())?;
            let Some(key) = fields.get("key").and_then(Value::as_str) else {
                return Err("invalid entry".to_owned());
            };
            let Some(sha256) = fields.get("sha256").and_then(Value::as_str) else {
                return Err("invalid entry".to_owned());
            };
            if !valid_output_path(path) || !is_lower_hex(key) || !is_lower_hex(sha256) {
                return Err("invalid entry value".to_owned());
            }
            entries.insert(
                path.clone(),
                Entry {
                    key: key.to_owned(),
                    sha256: sha256.to_owned(),
                },
            );
        }
        Ok(Self { entries })
    }

    fn to_bytes(&self) -> Vec<u8> {
        if self.entries.is_empty() {
            return format!(
                "{{\n  \"schema\": {CACHE_SCHEMA},\n  \"entries\": {{}}\n}}\n"
            )
            .into_bytes();
        }
        let mut output = format!("{{\n  \"schema\": {CACHE_SCHEMA},\n  \"entries\": {{\n");
        for (index, (path, entry)) in self.entries.iter().enumerate() {
            if index > 0 {
                output.push_str(",\n");
            }
            let path_json = serde_json::to_string(path).expect("serializing path cannot fail");
            let key_json = serde_json::to_string(&entry.key).expect("serializing key cannot fail");
            let sha_json =
                serde_json::to_string(&entry.sha256).expect("serializing sha256 cannot fail");
            write!(
                &mut output,
                "    {path_json}: {{\n      \"key\": {key_json},\n      \"sha256\": {sha_json}\n    }}"
            )
            .expect("writing to String cannot fail");
        }
        output.push_str("\n  }\n}\n");
        output.into_bytes()
    }

    pub fn save_if_changed(&self, path: &Path) -> io::Result<()> {
        let bytes = self.to_bytes();
        match fs::read(path) {
            Ok(existing) if existing == bytes => return Ok(()),
            Ok(_) => {}
            Err(error) if error.kind() != ErrorKind::NotFound => return Err(error),
            Err(_) => {}
        }
        let parent = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        fs::create_dir_all(parent)?;
        atomic_write(path, &bytes).map_err(|error| io::Error::other(error.to_string()))
    }
}

fn is_lower_hex(value: &str) -> bool {
    value.len() == DIGEST_LEN
        && value
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

fn valid_output_path(path: &str) -> bool {
    !path.is_empty()
        && !path.starts_with('/')
        && !path.ends_with('/')
        && !path.contains('\0')
        && path
            .split('/')
            .all(|part| !part.is_empty() && part != "." && part != "..")
}

pub fn manifest_path(output_dir: &Path) -> PathBuf {
    output_dir.join(MANIFEST_FILE_NAME)
}

pub enum Loaded {
    Missing,
    Invalid(String),
    Valid(Manifest),
}

pub fn load(path: &Path) -> io::Result<Loaded> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_file() => {}
        Ok(_) => {
            return Err(io::Error::new(
                ErrorKind::InvalidInput,
                "manifest is not a regular file",
            ));
        }
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Loaded::Missing),
        Err(error) => return Err(error),
    }
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Loaded::Missing),
        Err(error) => return Err(error),
    };
    Ok(match Manifest::parse(&bytes) {
        Ok(manifest) => Loaded::Valid(manifest),
        Err(reason) => Loaded::Invalid(reason),
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CacheStatus {
    Hit,
    Missing,
    Untracked,
    Stale,
    Modified,
}

pub fn inspect(
    target: &Path,
    relative_path: &str,
    expected_key: &str,
    manifest: &Manifest,
) -> io::Result<CacheStatus> {
    let metadata = match fs::symlink_metadata(target) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(CacheStatus::Missing),
        Err(error) => return Err(error),
    };
    if !metadata.is_file() {
        return Err(io::Error::new(
            ErrorKind::InvalidInput,
            format!(
                "output target is not a regular file: {}",
                target.display()
            ),
        ));
    }
    let Some(entry) = manifest.entries.get(relative_path) else {
        return Ok(CacheStatus::Untracked);
    };
    if entry.key != expected_key {
        return Ok(CacheStatus::Stale);
    }
    let bytes = match fs::read(target) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(CacheStatus::Missing),
        Err(error) => return Err(error),
    };
    if sha256_hex(&bytes) == entry.sha256 {
        Ok(CacheStatus::Hit)
    } else {
        Ok(CacheStatus::Modified)
    }
}
