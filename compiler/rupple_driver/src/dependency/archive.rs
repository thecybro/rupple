//! Resolve separately compiled Rupple crates from caller-supplied archives and
//! configured artifact search directories.
//!
//! The compiler knows the artifact format, not package names' filesystem origins.
//! The package manager supplies explicit archives; the installed sysroot is just
//! another search directory for toolchain-provided crates such as `std` and `core`.

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

use rupple_frontend::CrateInterface;

use crate::{
    Error, Result,
    toolchain::Sysroot,
    library::{LibraryDependency, decode_c_linkage, decode_dependencies, decode_interface},
};

#[derive(Debug, Clone)]
pub(crate) struct DependencyResolver {
    explicit_archives: Vec<PathBuf>,
    search_directories: Vec<PathBuf>,
}

impl DependencyResolver {
    pub(crate) fn new(
        explicit_archives: &[PathBuf],
        search_directories: impl IntoIterator<Item = PathBuf>,
    ) -> Self {
        Self {
            explicit_archives: explicit_archives.to_vec(),
            search_directories: search_directories.into_iter().collect(),
        }
    }

    /// Resolve only crate names referenced by the parsed source crate.
    ///
    /// Explicit archives take precedence over artifacts found in search paths.
    /// If a source-level crate name would select multiple distinct identities,
    /// resolution fails rather than choosing one according to directory order.
    pub(crate) fn resolve(&self, crate_names: &[String]) -> Result<Vec<LibraryDependency>> {
        if crate_names.is_empty() {
            return Ok(Vec::new());
        }

        let explicit = self
            .explicit_archives
            .iter()
            .map(|archive| load_archive(archive))
            .collect::<Result<Vec<_>>>()?;
        
        let requested = crate_names
            .iter()
            .map(String::as_str)
            .collect::<HashSet<_>>();
        
        let mut resolved = Vec::new();
        let mut resolved_names = HashSet::new();

        // Preserve the caller's explicit archive order for linker-sensitive
        // dependencies. The caller (typically a package manager) can supply its
        // dependency closure in the correct static-link order.
        for dependency in explicit {
            let name = dependency.interface.identity().name();
            if requested.contains(name) {
                if let Some(previous) = resolved.iter().find(|previous: &&LibraryDependency| {
                    previous.interface.identity().name() == name
                }) {
                    if previous.interface.identity() != dependency.interface.identity() {
                        return Err(ambiguous_dependency(name));
                    }
                } else {
                    resolved_names.insert(name.to_owned());
                    resolved.push(dependency);
                }
            }
        }

        // Search paths provide toolchain-installed crates by the same naming
        // convention used for any other compiled Rupple crate. There is no
        // special case for `std` or `core` here.
        for name in crate_names {
            if resolved_names.contains(name) {
                continue;
            }
            let mut candidates = Vec::new();
            for directory in &self.search_directories {
                let Some(archive) = conventional_archive_path(directory, name) else {
                    continue;
                };
                if archive.is_file() {
                    candidates.push(load_archive(&archive)?);
                }
            }
            if candidates.len() > 1 {
                let first_identity = candidates[0].interface.identity();
                if candidates
                    .iter()
                    .skip(1)
                    .any(|candidate| candidate.interface.identity() != first_identity)
                {
                    return Err(ambiguous_dependency(name));
                }
            }
            if let Some(dependency) = candidates.into_iter().next() {
                resolved_names.insert(name.clone());
                resolved.push(dependency);
            }
        }

        Ok(resolved)
    }

    /// Archives explicitly supplied by the caller, in caller order.
    ///
    /// When any resolved dependency is used, callers link these too so the
    /// package manager can supply transitive native dependencies in link order.
    pub(crate) fn explicit_archives(&self) -> &[PathBuf] {
        &self.explicit_archives
    }
}

pub(crate) fn collect_archives(
    dependencies: &[LibraryDependency],
    explicit_archives: &[PathBuf],
    sysroot: &Sysroot,
) -> Vec<PathBuf> {
    let mut archives = dependencies
        .iter()
        .map(|dep| dep.archive.clone())
        .collect::<Vec<_>>();

    if dependencies.is_empty() {
        return archives;
    }

    for archive in explicit_archives {
        if !archives.contains(archive) {
            archives.push(archive.clone());
        }
    }

    let runtime = sysroot.runtime_archive();

    if runtime.is_file() && !archives.contains(&runtime) {
        archives.push(runtime);
    }

    archives
}

/// Load an archive together with its language interface and backend linkage map.
pub(crate) fn load_archive(archive: &Path) -> Result<LibraryDependency> {
    let archive = archive.canonicalize().map_err(|error| {
        Error::Toolchain(format!(
            "cannot access dependency archive {}: {error}",
            archive.display()
        ))
    })?;
    let interface_path = archive.with_extension("rmeta");
    let linkage_path = archive.with_extension("clink");
    let interface_bytes = std::fs::read(&interface_path).map_err(|error| {
        Error::Toolchain(format!(
            "cannot read dependency interface {}: {error}",
            interface_path.display()
        ))
    })?;
    let linkage_bytes = std::fs::read(&linkage_path).map_err(|error| {
        Error::Toolchain(format!(
            "cannot read dependency C linkage {}: {error}",
            linkage_path.display()
        ))
    })?;
    let interface = decode_interface(&interface_bytes).map_err(|error| {
        Error::Toolchain(format!(
            "invalid dependency interface {}: {error:?}",
            interface_path.display()
        ))
    })?;
    let c_linkage = decode_c_linkage(&linkage_bytes).map_err(|error| {
        Error::Toolchain(format!(
            "invalid dependency C linkage {}: {error:?}",
            linkage_path.display()
        ))
    })?;
    if interface.identity() != &c_linkage.identity {
        return Err(Error::Toolchain(format!(
            "dependency interface and C linkage identity do not match for {}",
            archive.display()
        )));
    }
    let dependency_metadata_path = archive.with_extension("rdeps");
    let required_crates = match std::fs::read(&dependency_metadata_path) {
        Ok(bytes) => decode_dependencies(&bytes).map_err(|error| {
            Error::Toolchain(format!(
                "invalid dependency requirements {}: {error:?}",
                dependency_metadata_path.display()
            ))
        })?,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(error) => {
            return Err(Error::Toolchain(format!(
                "cannot read dependency requirements {}: {error}",
                dependency_metadata_path.display()
            )));
        }
    };

    Ok(LibraryDependency {
        interface,
        c_linkage,
        archive,
        required_crates: required_crates.into_boxed_slice(),
    })
}

fn ambiguous_dependency(crate_name: &str) -> Error {
    Error::Toolchain(format!(
        "dependency name `{crate_name}` resolves to multiple crate identities; supply exactly one matching archive"
    ))
}

fn conventional_archive_path(directory: &Path, crate_name: &str) -> Option<PathBuf> {
    let mut bytes = crate_name.bytes();
    if !matches!(bytes.next(), Some(b'A'..=b'Z' | b'a'..=b'z' | b'_'))
        || !bytes.all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
    {
        return None;
    }

    Some(directory.join(format!("librupple_{crate_name}.a")))
}

/// Interfaces for the dependencies selected by this resolver.
pub(crate) fn interfaces(dependencies: &[LibraryDependency]) -> Vec<CrateInterface> {
    dependencies
        .iter()
        .map(|dependency| dependency.interface.clone())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::{encode_c_linkage, encode_interface};
    use rupple_c_codegen::CLinkageMetadata;
    use rupple_frontend::CrateIdentity;

    #[test]
    fn resolves_a_referenced_crate_from_the_artifact_search_directory() {
        let directory = std::env::temp_dir().join(format!(
            "rupple-dependency-resolver-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&directory).unwrap();

        let identity = CrateIdentity::new("numbers", "numbers-test-instance").unwrap();
        let interface = CrateInterface::new(identity.clone(), Vec::new()).unwrap();
        let linkage = CLinkageMetadata {
            identity,
            functions: Box::new([]),
        };
        let archive = directory.join("librupple_numbers.a");
        std::fs::write(&archive, []).unwrap();
        std::fs::write(
            archive.with_extension("rmeta"),
            encode_interface(&interface).unwrap(),
        )
        .unwrap();
        std::fs::write(
            archive.with_extension("clink"),
            encode_c_linkage(&linkage).unwrap(),
        )
        .unwrap();

        let resolver = DependencyResolver::new(&[], [directory.clone()]);
        let resolved = resolver.resolve(&["numbers".to_owned()]).unwrap();
        assert_eq!(resolved.len(), 1);
        assert_eq!(resolved[0].interface, interface);
        assert_eq!(resolved[0].archive, archive.canonicalize().unwrap());

        std::fs::remove_dir_all(directory).unwrap();
    }
}
