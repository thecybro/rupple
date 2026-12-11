use std::path::{Path, PathBuf};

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

/// Adds the compiler-bundled `std/` modules as a fallback to another source.
///
/// Project files are tried first, allowing a project-local `std/` tree to act as
/// an override during development. If a requested project file is absent, paths
/// beneath the entry file's `std/` module directory are looked up in the
/// compiler's bundled std sources. All other paths are delegated unchanged to
/// the wrapped provider.
pub(crate) struct BundledStdProvider<P> {
    project: P,
    project_directory: PathBuf,
}

impl<P> BundledStdProvider<P> {
    /// Wrap `project` and use the directory containing `entry_path` to identify
    /// requests belonging to the root `std` module declaration.
    pub(crate) fn new(project: P, entry_path: &Path) -> Self {
        let project_directory = entry_path
            .parent()
            .unwrap_or_else(|| Path::new(""))
            .to_path_buf();
        Self {
            project,
            project_directory,
        }
    }

    fn bundled_std_path(&self, requested_path: &Path) -> Option<&str> {
        let relative = requested_path.strip_prefix(&self.project_directory).ok()?;
        let mut components = relative.components();
        if components.next()?.as_os_str() != "std" {
            return None;
        }
        match components.as_path() {
            path if path == Path::new("mod.rpl") => Some("mod.rpl"),
            path if path == Path::new("io.rpl") => Some("io.rpl"),
            _ => None,
        }
    }
}

impl<P: SourceProvider> SourceProvider for BundledStdProvider<P> {
    fn load(
        &mut self,
        requested_path: &Path,
    ) -> std::result::Result<LoadedSource, SourceLoadError> {
        match self.project.load(requested_path) {
            Ok(source) => Ok(source),
            Err(error) if error.kind == SourceLoadErrorKind::NotFound => {
                let Some(relative_path) = self.bundled_std_path(requested_path) else {
                    return Err(error);
                };
                let Some(text) = crate::stdlib::source(relative_path) else {
                    return Err(error);
                };

                // A virtual stable path identifies the bundled source in source
                // maps and duplicate/cycle detection without pretending it exists
                // at the user's project path on disk.
                let path = PathBuf::from("rupple-std").join("std").join(relative_path);
                Ok(LoadedSource {
                    path,
                    text: text.to_owned(),
                })
            }
            Err(error) => Err(error),
        }
    }
}

/// Provides one source string for tests and in-memory callers.
pub struct InMemorySource {
    path: PathBuf,
    text: String,
}

impl InMemorySource {
    /// Create a provider that only serves the given root source path.
    pub fn new(path: PathBuf, text: String) -> Self {
        Self { path, text }
    }
}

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
