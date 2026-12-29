//! Files kept between two runs, without ever losing the previous content.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// None when there is no such file.
pub(crate) fn read(path: &Path) -> io::Result<Option<String>> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// A crash while writing leaves the previous file.
pub(crate) fn write(path: &Path, content: &[u8]) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let new = path.with_extension("nouveau");
    fs::write(&new, content)?;
    fs::rename(new, path)
}

/// Renames a file that cannot be understood, and gives its new name.
pub(crate) fn set_aside(path: &Path) -> io::Result<PathBuf> {
    let kept = path.with_extension("toml.illisible");
    fs::rename(path, &kept)?;
    Ok(kept)
}
