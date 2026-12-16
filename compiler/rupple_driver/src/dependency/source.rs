//! Locate source crates installed in the toolchain's shared source-crate directory.
//!
//! A source crate is a directory named after its language-level crate name. Its
//! `rupple-crate.meta` file supplies the stable crate identity and root source
//! path. Its v1 format is `format=rupple-source-crate-v1`, followed by exactly
//! one each of `name=...`, `id=...`, and `root=...`. This keeps source discovery
//! generic: the driver does not special-case `std`, `core`, or any other crate name.

use std::path::{Path, PathBuf};

use rupple_frontend::CrateIdentity;

use crate::{Error, Result};

const MANIFEST_FILE: &str = "rupple-crate.meta";
const MANIFEST_FORMAT: &str = "rupple-source-crate-v1";

/// Identity and entry source for one installed source crate.
#[derive(Debug, Clone)]
pub(crate) struct SourceCrate {
    pub(crate) root: PathBuf,
    pub(crate) identity: CrateIdentity,
}

/// Searches configured roots for crates installed as Rupple source.
#[derive(Debug, Clone)]
pub(crate) struct SourceCrateResolver {
    search_directories: Vec<PathBuf>,
}

impl SourceCrateResolver {
    pub(crate) fn new(search_directories: impl IntoIterator<Item = PathBuf>) -> Self {
        Self {
            search_directories: search_directories.into_iter().collect(),
        }
    }

    /// Find a source crate by its language-level name, validating its manifest.
    pub(crate) fn resolve(&self, crate_name: &str) -> Result<Option<SourceCrate>> {
        if !valid_crate_name(crate_name) {
            return Ok(None);
        }

        let mut found: Option<SourceCrate> = None;
        for directory in &self.search_directories {
            let crate_directory = directory.join(crate_name);
            let manifest_path = crate_directory.join(MANIFEST_FILE);
            if !manifest_path.is_file() {
                continue;
            }
            let source_crate = read_manifest(&crate_directory, &manifest_path)?;
            if source_crate.identity.name() != crate_name {
                return Err(Error::Toolchain(format!(
                    "source crate manifest {} declares `{}`, but the directory was resolved as `{crate_name}`",
                    manifest_path.display(),
                    source_crate.identity.name()
                )));
            }
            if let Some(previous) = &found {
                if previous.identity != source_crate.identity || previous.root != source_crate.root
                {
                    return Err(Error::Toolchain(format!(
                        "source crate `{crate_name}` is present in multiple configured locations"
                    )));
                }
            } else {
                found = Some(source_crate);
            }
        }
        Ok(found)
    }
}

fn read_manifest(crate_directory: &Path, manifest_path: &Path) -> Result<SourceCrate> {
    let contents = std::fs::read_to_string(manifest_path).map_err(|error| {
        Error::Toolchain(format!(
            "cannot read source crate manifest {}: {error}",
            manifest_path.display()
        ))
    })?;
    let mut format = None;
    let mut name = None;
    let mut disambiguator = None;
    let mut root = None;

    for line in contents.lines() {
        if line.is_empty() {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            return Err(invalid_manifest(manifest_path, "expected key=value lines"));
        };
        let slot = match key {
            "format" => &mut format,
            "name" => &mut name,
            "id" => &mut disambiguator,
            "root" => &mut root,
            _ => return Err(invalid_manifest(manifest_path, "unknown field")),
        };
        if slot.replace(value).is_some() {
            return Err(invalid_manifest(manifest_path, "duplicate field"));
        }
    }

    if format != Some(MANIFEST_FORMAT) {
        return Err(invalid_manifest(manifest_path, "unsupported format"));
    }
    let name = name.ok_or_else(|| invalid_manifest(manifest_path, "missing name"))?;
    let disambiguator =
        disambiguator.ok_or_else(|| invalid_manifest(manifest_path, "missing id"))?;
    
    let root = root.ok_or_else(|| invalid_manifest(manifest_path, "missing root"))?;
    let identity = CrateIdentity::new(name, disambiguator).map_err(|error| {
        invalid_manifest(manifest_path, &format!("invalid identity: {error:?}"))
    })?;
    let root_path = Path::new(root);
    if root_path.is_absolute()
        || root_path.components().any(|component| {
            matches!(
                component,
                std::path::Component::ParentDir | std::path::Component::RootDir
            )
        })
    {
        return Err(invalid_manifest(
            manifest_path,
            "root must stay inside the crate directory",
        ));
    }
    let root = crate_directory
        .join(root_path)
        .canonicalize()
        .map_err(|error| {
            Error::Toolchain(format!(
                "cannot access source crate root {}: {error}",
                crate_directory.join(root_path).display()
            ))
        })?;
    let canonical_directory = crate_directory.canonicalize().map_err(|error| {
        Error::Toolchain(format!(
            "cannot access source crate directory {}: {error}",
            crate_directory.display()
        ))
    })?;
    if !root.starts_with(&canonical_directory) || !root.is_file() {
        return Err(invalid_manifest(
            manifest_path,
            "root is not a file inside the crate directory",
        ));
    }

    Ok(SourceCrate { root, identity })
}

fn valid_crate_name(name: &str) -> bool {
    let mut bytes = name.bytes();
    matches!(bytes.next(), Some(b'A'..=b'Z' | b'a'..=b'z' | b'_'))
        && bytes.all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

fn invalid_manifest(path: &Path, reason: &str) -> Error {
    Error::Toolchain(format!(
        "invalid source crate manifest {}: {reason}",
        path.display()
    ))
}
