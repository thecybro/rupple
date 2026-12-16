//! The only place which handles the actual loading of source file from disk

use std::path::Path;
#[cfg(test)]
use std::path::PathBuf;

use rupple_frontend::{LoadedSource, SourceLoadError, SourceLoadErrorKind, SourceProvider};

/// Reads an ordinary source file from the filesystem.
#[derive(Debug, Default)]
pub struct FileSystemSource;

impl SourceProvider for FileSystemSource {
    fn load(
        &mut self,
        requested_path: &Path,
    ) -> std::result::Result<LoadedSource, SourceLoadError> {
        let path = std::fs::canonicalize(requested_path).map_err(|error| SourceLoadError {
            kind: if error.kind() == std::io::ErrorKind::NotFound {
                SourceLoadErrorKind::NotFound
            } else {
                SourceLoadErrorKind::Other
            },
            message: error.to_string(),
        })?;
        let text = std::fs::read_to_string(&path).map_err(|error| SourceLoadError {
            kind: if error.kind() == std::io::ErrorKind::NotFound {
                SourceLoadErrorKind::NotFound
            } else {
                SourceLoadErrorKind::Other
            },
            message: error.to_string(),
        })?;
        Ok(LoadedSource { path, text })
    }
}

/// Provides one source string to driver tests.
#[cfg(test)]
pub struct InMemorySource {
    path: PathBuf,
    text: String,
}

#[cfg(test)]
impl InMemorySource {
    /// Create a provider that only serves the given root source path.
    pub fn new(path: PathBuf, text: String) -> Self {
        Self { path, text }
    }
}

#[cfg(test)]
impl SourceProvider for InMemorySource {
    fn load(
        &mut self,
        requested_path: &Path,
    ) -> std::result::Result<LoadedSource, SourceLoadError> {
        if requested_path != self.path {
            return Err(SourceLoadError {
                kind: SourceLoadErrorKind::NotFound,
                message: format!(
                    "no in-memory source available at {}",
                    requested_path.display()
                ),
            });
        }
        Ok(LoadedSource {
            path: self.path.clone(),
            text: self.text.clone(),
        })
    }
}
