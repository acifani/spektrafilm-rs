//! Where the film engine reads its data files from.

use std::borrow::Cow;
use std::collections::HashMap;
use std::io::{Error, ErrorKind, Result};
use std::path::{Path, PathBuf};

/// A set of data files.
///
/// Names are relative to the `data` directory and always use `/`, for example
/// `profiles/kodak_gold_200.json`.
pub trait DataSource {
    fn read(&self, name: &str) -> Result<Cow<'_, [u8]>>;
}

/// Reads files below a directory.
impl DataSource for Path {
    fn read(&self, name: &str) -> Result<Cow<'_, [u8]>> {
        let path = self.join(name);
        std::fs::read(&path)
            .map(Cow::Owned)
            .map_err(|e| Error::new(e.kind(), format!("{}: {e}", path.display())))
    }
}

impl DataSource for PathBuf {
    fn read(&self, name: &str) -> Result<Cow<'_, [u8]>> {
        DataSource::read(self.as_path(), name)
    }
}

/// Serves files that the caller has already loaded, for example in a browser.
impl DataSource for HashMap<String, Vec<u8>> {
    fn read(&self, name: &str) -> Result<Cow<'_, [u8]>> {
        self.get(name)
            .map(|bytes| Cow::Borrowed(bytes.as_slice()))
            .ok_or_else(|| Error::new(ErrorKind::NotFound, "file not supplied"))
    }
}
