use std::{
    fmt,
    fs::{self, OpenOptions},
    io::{self, Write},
    path::{Component, Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

use sha2::{Digest, Sha256};

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Debug)]
pub enum FsError {
    Io(io::Error),
    Usage,
    Message(String),
    CrossDevice,
}

impl FsError {
    pub const fn is_usage_error(&self) -> bool {
        matches!(self, Self::Usage)
    }
}

impl fmt::Display for FsError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(formatter, "{error}"),
            Self::Usage => {
                formatter.write_str("output directory must not be the input root or its ancestor")
            }
            Self::Message(message) => formatter.write_str(message),
            Self::CrossDevice => formatter.write_str("path is on a different filesystem root"),
        }
    }
}

impl std::error::Error for FsError {}

impl From<io::Error> for FsError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

type FsResult<T> = Result<T, FsError>;

fn message(text: impl Into<String>) -> FsError {
    FsError::Message(text.into())
}

fn canonicalize_maybe_missing(path: &Path) -> FsResult<PathBuf> {
    let absolute = std::path::absolute(path)?;
    if let Ok(metadata) = fs::symlink_metadata(&absolute) {
        if metadata.file_type().is_symlink() {
            return Err(message(format!(
                "symbolic link is not allowed: {}",
                absolute.display()
            )));
        }
    }
    let mut base = absolute.as_path();
    loop {
        match fs::symlink_metadata(base) {
            Ok(_) => break,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                base = base
                    .parent()
                    .ok_or_else(|| message("path has no existing ancestor"))?;
            }
            Err(error) => return Err(error.into()),
        }
    }
    let canonical = fs::canonicalize(base)?;
    let rest = absolute
        .strip_prefix(base)
        .map_err(|_| message(format!("invalid relative path: {}", path.display())))?;
    let mut output = canonical;
    for component in rest.components() {
        match component {
            Component::Normal(part) => output.push(part),
            Component::CurDir => {}
            Component::ParentDir => {
                let _ = output.pop();
            }
            _ => {
                return Err(message(format!(
                    "invalid path component: {}",
                    path.display()
                )));
            }
        }
    }
    Ok(output)
}

fn ensure_existing_ancestor_is_dir(path: &Path) -> FsResult<()> {
    let absolute = std::path::absolute(path)?;
    let mut current = absolute.as_path();
    loop {
        match fs::metadata(current) {
            Ok(metadata) if metadata.is_dir() => return Ok(()),
            Ok(_) => {
                return Err(message(format!("not a directory: {}", current.display())));
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                current = current
                    .parent()
                    .ok_or_else(|| message("path has no existing ancestor"))?;
            }
            Err(error) => return Err(error.into()),
        }
    }
}

pub fn validate_build_roots(root: &Path, output: &Path) -> FsResult<(PathBuf, PathBuf)> {
    let root = fs::canonicalize(root)?;
    if !fs::metadata(&root)?.is_dir() {
        return Err(message(format!("not a directory: {}", root.display())));
    }
    let output = canonicalize_maybe_missing(output)?;
    ensure_existing_ancestor_is_dir(&output)?;
    if root.starts_with(&output) {
        Err(FsError::Usage)
    } else {
        Ok((root, output))
    }
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

pub fn slash_relative_path(path: &Path) -> FsResult<String> {
    let text = path
        .to_str()
        .ok_or_else(|| message(format!("path is not valid UTF-8: {}", path.display())))?;
    if path.is_absolute()
        || path
            .components()
            .any(|component| matches!(component, Component::Prefix(_)))
    {
        return Err(message(format!("invalid relative path: {}", path.display())));
    }
    Ok(text.replace(std::path::MAIN_SEPARATOR, "/"))
}

pub fn relative_path_between(from_dir: &Path, to: &Path) -> FsResult<PathBuf> {
    if !from_dir.is_absolute() || !to.is_absolute() {
        return Err(message("relative links require absolute paths"));
    }
    let from_components: Vec<_> = from_dir.components().collect();
    let to_components: Vec<_> = to.components().collect();
    if from_components.first() != to_components.first() {
        return Err(FsError::CrossDevice);
    }
    let common = from_components
        .iter()
        .zip(&to_components)
        .take_while(|(left, right)| left == right)
        .count();
    let mut relative = PathBuf::new();
    for component in from_components.iter().skip(common).copied() {
        match component {
            Component::Normal(_) => relative.push(".."),
            Component::CurDir => {}
            _ => {
                return Err(message(format!(
                    "invalid relative path: {}",
                    from_dir.display()
                )));
            }
        }
    }
    for component in to_components.iter().skip(common).copied() {
        match component {
            Component::Normal(part) => relative.push(part),
            Component::CurDir => {}
            _ => {
                return Err(message(format!(
                    "invalid relative path: {}",
                    to.display()
                )));
            }
        }
    }
    Ok(relative)
}

pub fn atomic_write(path: &Path, bytes: &[u8]) -> FsResult<()> {
    let permissions = match fs::symlink_metadata(path) {
        Ok(metadata) => {
            if metadata.file_type().is_symlink() {
                return Err(message(format!(
                    "symbolic link is not allowed: {}",
                    path.display()
                )));
            }
            if metadata.is_dir() {
                return Err(message(format!("is a directory: {}", path.display())));
            }
            if !metadata.is_file() {
                return Err(message(format!(
                    "not a regular file: {}",
                    path.display()
                )));
            }
            Some(metadata.permissions())
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => return Err(error.into()),
    };
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    if !fs::metadata(parent)?.is_dir() {
        return Err(message(format!("not a directory: {}", parent.display())));
    }
    let (temporary, mut file) = loop {
        let candidate = parent.join(format!(
            ".mermaid-lite-tmp-{}-{}",
            std::process::id(),
            TEMP_COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(file) => break (candidate, file),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error.into()),
        }
    };
    let write_result = file.write_all(bytes).and_then(|_| file.flush());
    drop(file);
    if let Err(error) = write_result {
        let _ = fs::remove_file(&temporary);
        return Err(error.into());
    }
    if let Some(permissions) = permissions {
        if let Err(error) = fs::set_permissions(&temporary, permissions) {
            let _ = fs::remove_file(&temporary);
            return Err(error.into());
        }
    }
    if let Err(error) = fs::rename(&temporary, path) {
        let _ = fs::remove_file(&temporary);
        return Err(error.into());
    }
    Ok(())
}

pub fn write_any(path: &Path, bytes: &[u8]) -> FsResult<()> {
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)?;
    atomic_write(path, bytes)
}

pub fn write_checked(base: &Path, relative: &Path, bytes: &[u8]) -> FsResult<()> {
    let mut parts = Vec::new();
    for component in relative.components() {
        let Component::Normal(part) = component else {
            return Err(message(format!(
                "invalid relative path: {}",
                relative.display()
            )));
        };
        parts.push(part.to_os_string());
    }
    if parts.is_empty() {
        return Err(message("empty output path"));
    }
    let mut current = base.to_path_buf();
    for (index, part) in parts.iter().enumerate() {
        current.push(part);
        match fs::symlink_metadata(&current) {
            Ok(metadata) => {
                if metadata.file_type().is_symlink() {
                    return Err(message(format!(
                        "symbolic link is not allowed: {}",
                        current.display()
                    )));
                }
                if index + 1 < parts.len() {
                    if !metadata.is_dir() {
                        return Err(message(format!(
                            "not a directory: {}",
                            current.display()
                        )));
                    }
                } else if metadata.is_dir() {
                    return Err(message(format!("is a directory: {}", current.display())));
                } else if !metadata.is_file() {
                    return Err(message(format!(
                        "not a regular file: {}",
                        current.display()
                    )));
                }
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => break,
            Err(error) => return Err(error.into()),
        }
    }
    let target = base.join(relative);
    let parent = target
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    ensure_existing_ancestor_is_dir(parent)?;
    fs::create_dir_all(parent)?;
    atomic_write(&target, bytes)
}
