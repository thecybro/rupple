use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use rupple_frontend::{
    CrateIdentity, DiagCtx, SourceProvider, TypedCrate, checked_crate_with_dependency_resolver,
};

use crate::{
    Error, Result,
    cli::output::report_diagnostics,
    dependency::{DependencyResolver, SourceCrateResolver, interfaces},
    library::{LibraryDependency, write_library_artifacts},
    source::FileSystemSource,
};

pub(crate) fn check_with_resolver(
    root_path: &Path,
    provider: &mut impl SourceProvider,
    diagnostics: &mut DiagCtx,
    dependency_build: &mut DependencyBuild,
) -> Result<(TypedCrate, Vec<LibraryDependency>)> {
    let mut dependencies = Vec::new();
    let mut resolution_error = None;
    
    let checked =
        checked_crate_with_dependency_resolver(root_path, provider, diagnostics, |crate_names| {
            match dependency_build.resolve(crate_names) {
                Ok(resolved) => {
                    let interfaces = interfaces(&resolved);
                    dependencies = resolved;
                    interfaces
                }
                Err(error) => {
                    resolution_error = Some(error);
                    Vec::new()
                }
            }
        });

    if let Some(error) = resolution_error {
        return Err(error);
    }
    match checked {
        Ok(typed_crate) => Ok((typed_crate, dependencies)),
        Err(error) => {
            report_diagnostics(diagnostics);
            Err(Error::Frontend(error))
        }
    }
}

/// Resolves prebuilt dependencies first, then builds installed source crates on demand.
///
/// Temporary archives exist only for the duration of one compiler invocation. A
/// source crate is compiled through the same frontend and library codegen path as
/// any separately built crate, with its manifest-provided stable identity.
pub(crate) struct DependencyBuild {
    pub(crate) archives: DependencyResolver,
    sources: SourceCrateResolver,
    include_directory: PathBuf,
    temporary_artifacts: Option<TemporaryArtifacts>,
    active_sources: HashSet<String>,
    built_sources: HashMap<String, Vec<LibraryDependency>>,
}

impl DependencyBuild {
    pub(crate) fn new(
        archive_paths: &[PathBuf],
        archive_search_directories: impl IntoIterator<Item = PathBuf>,
        source_search_directories: impl IntoIterator<Item = PathBuf>,
        include_directory: PathBuf,
    ) -> Result<Self> {
        Ok(Self {
            archives: DependencyResolver::new(archive_paths, archive_search_directories),
            sources: SourceCrateResolver::new(source_search_directories),
            include_directory,
            temporary_artifacts: None,
            active_sources: HashSet::new(),
            built_sources: HashMap::new(),
        })
    }

    pub(crate) fn uses_toolchain_sources(&self) -> bool {
        !self.built_sources.is_empty()
    }

    pub(crate) fn resolve(&mut self, crate_names: &[String]) -> Result<Vec<LibraryDependency>> {
        let mut resolved = self.archives.resolve(crate_names)?;
        for crate_name in crate_names {
            if resolved
                .iter()
                .any(|dependency| dependency.interface.identity().name() == crate_name)
            {
                continue;
            }
            if self.sources.resolve(crate_name)?.is_none() {
                continue;
            }
            for dependency in self.build_source(crate_name)? {
                push_dependency(&mut resolved, dependency)?;
            }
        }

        let mut next = 0;
        while next < resolved.len() {
            let required = resolved[next].required_crates.to_vec();
            for identity in required {
                if let Some(existing) = resolved
                    .iter()
                    .find(|dependency| dependency.interface.identity().name() == identity.name())
                {
                    if existing.interface.identity() != &identity {
                        return Err(dependency_identity_mismatch(&identity, existing));
                    }
                    continue;
                }
                for dependency in self.resolve_exact(&identity)? {
                    push_dependency(&mut resolved, dependency)?;
                }
            }
            next += 1;
        }
        Ok(resolved)
    }

    fn resolve_exact(&mut self, identity: &CrateIdentity) -> Result<Vec<LibraryDependency>> {
        let name = identity.name();
        let archived = self.archives.resolve(&[name.to_owned()])?;
        if let Some(dependency) = archived.first() {
            if dependency.interface.identity() != identity {
                return Err(dependency_identity_mismatch(identity, dependency));
            }
            return Ok(archived);
        }

        let source = self.sources.resolve(name)?.ok_or_else(|| {
            Error::Toolchain(format!(
                "required dependency `{}` ({}) was not supplied as an archive or installed source crate",
                identity.name(),
                identity.disambiguator()
            ))
        })?;
        if &source.identity != identity {
            return Err(Error::Toolchain(format!(
                "required source crate `{}` has identity `{}`, expected `{}`",
                identity.name(),
                source.identity.disambiguator(),
                identity.disambiguator()
            )));
        }
        self.build_source(name)
    }

    fn build_source(&mut self, crate_name: &str) -> Result<Vec<LibraryDependency>> {
        if let Some(built) = self.built_sources.get(crate_name) {
            return Ok(built.clone());
        }
        if !self.active_sources.insert(crate_name.to_owned()) {
            return Err(Error::Toolchain(format!(
                "source crate dependency cycle includes `{crate_name}`"
            )));
        }

        let result = self.build_source_inner(crate_name);
        self.active_sources.remove(crate_name);
        if let Ok(built) = &result {
            self.built_sources
                .insert(crate_name.to_owned(), built.clone());
        }
        result
    }

    fn build_source_inner(&mut self, crate_name: &str) -> Result<Vec<LibraryDependency>> {
        let source_crate = self.sources.resolve(crate_name)?.ok_or_else(|| {
            Error::Toolchain(format!(
                "source crate `{crate_name}` disappeared during resolution"
            ))
        })?;
        let mut provider = FileSystemSource;
        let mut diagnostics = DiagCtx::new();
        let mut dependencies = Vec::new();
        let mut resolution_error = None;
        
        let checked = checked_crate_with_dependency_resolver(
            &source_crate.root,
            &mut provider,
            &mut diagnostics,
            |crate_names| match self.resolve(crate_names) {
                Ok(resolved) => {
                    dependencies = resolved.clone();
                    interfaces(&resolved)
                }
                Err(error) => {
                    resolution_error = Some(error);
                    Vec::new()
                }
            },
        );
        if let Some(error) = resolution_error {
            return Err(error);
        }
        let typed_crate = match checked {
            Ok(typed_crate) => typed_crate,
            Err(error) => {
                report_diagnostics(&diagnostics);
                return Err(Error::Frontend(error));
            }
        };

        let artifact_directory = match &mut self.temporary_artifacts {
            Some(temporary_artifacts) => temporary_artifacts.path.clone(),
            None => {
                let temporary_artifacts = TemporaryArtifacts::new()?;
                let path = temporary_artifacts.path.clone();
                self.temporary_artifacts = Some(temporary_artifacts);
                path
            }
        };
        let archive = artifact_directory.join(format!("librupple_{crate_name}.a"));
        let built = write_library_artifacts(
            &typed_crate,
            &source_crate.identity,
            &dependencies,
            &archive,
            &self.include_directory,
        )?;
        let source_dependency = LibraryDependency {
            interface: built.interface,
            c_linkage: built.c_linkage,
            archive: built.archive,
            required_crates: built.required_crates,
        };
        let mut closure = vec![source_dependency];
        for dependency in dependencies {
            if !closure
                .iter()
                .any(|existing| existing.interface.identity() == dependency.interface.identity())
            {
                closure.push(dependency);
            }
        }
        Ok(closure)
    }
}

fn push_dependency(
    dependencies: &mut Vec<LibraryDependency>,
    dependency: LibraryDependency,
) -> Result<()> {
    if let Some(existing) = dependencies.iter().find(|existing| {
        existing.interface.identity().name() == dependency.interface.identity().name()
    }) {
        if existing.interface.identity() != dependency.interface.identity() {
            return Err(dependency_identity_mismatch(
                dependency.interface.identity(),
                existing,
            ));
        }
        return Ok(());
    }
    dependencies.push(dependency);
    Ok(())
}

fn dependency_identity_mismatch(expected: &CrateIdentity, found: &LibraryDependency) -> Error {
    Error::Toolchain(format!(
        "dependency `{}` resolved with identity `{}`, but `{}` is required",
        expected.name(),
        found.interface.identity().disambiguator(),
        expected.disambiguator()
    ))
}

struct TemporaryArtifacts {
    path: PathBuf,
}

impl TemporaryArtifacts {
    fn new() -> Result<Self> {
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|error| {
                Error::Toolchain(format!("system clock is before Unix epoch: {error}"))
            })?
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "rupple-dependencies-{}-{timestamp}",
            std::process::id()
        ));
        std::fs::create_dir(&path).map_err(|error| {
            Error::Toolchain(format!(
                "cannot create temporary dependency directory {}: {error}",
                path.display()
            ))
        })?;
        Ok(Self { path })
    }
}

impl Drop for TemporaryArtifacts {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}
