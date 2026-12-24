use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use rupple_frontend::{CrateIdentity, DiagCtx, TypedCrate};

use crate::{
    Error, Result,
    cli::output::report_diagnostics,
    dependency::{self, DependencyResolver, SourceCrateResolver},
    library::{LibraryDependency, write_library_artifacts},
    source::FileSystemSource,
};

use super::ResolvedDependencyGraph;

/// Resolves prebuilt dependencies first, then builds installed source crates on demand.
///
/// Temporary archives exist only for the duration of one compiler invocation. A
/// source crate is compiled through the same frontend and library codegen path as
/// any separately built crate, with its manifest-provided stable identity.
#[derive(Debug)]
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

    pub(crate) fn resolve(&mut self, crate_names: &[String]) -> Result<ResolvedDependencyGraph> {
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

        let direct_dependencies = crate_names
            .iter()
            .filter_map(|name| {
                resolved
                    .iter()
                    .find(|dep| dep.identity().name() == name)
                    .map(|dep| dep.identity().clone())
            })
            .collect::<Vec<_>>();

        Ok(ResolvedDependencyGraph::new(
            resolved,
            &direct_dependencies,
        )?)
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
                "source crate dependency cycle already includes `{crate_name}`"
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

        let (typed_crate, dependency_graph) = self.compile_source(&source_crate.root)?;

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
            dependency_graph.dependencies(),
            dependency_graph.direct_dependencies(),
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
        closure.extend(dependency_graph.dependencies().cloned());
        Ok(closure)
    }

    pub(crate) fn compile_source(
        &mut self,
        root_path: &Path,
    ) -> Result<(TypedCrate, ResolvedDependencyGraph)> {
        let mut provider = FileSystemSource;
        let mut diagnostics = DiagCtx::new();

        let loaded_crate = rupple_frontend::load_crate(root_path, &mut provider, &mut diagnostics)
            .map_err(|err| {
                report_diagnostics(&diagnostics);
                Error::Frontend(err)
            })?;

        let crate_names = rupple_frontend::referenced_crate_roots(&loaded_crate);
        let resolved_dependencies = self.resolve(&crate_names)?;
        let crate_interfaces = dependency::interfaces(resolved_dependencies.dependencies());

        let typed_crate =
            rupple_frontend::check_crate(&loaded_crate, &crate_interfaces, &mut diagnostics)
                .map_err(|err| {
                    report_diagnostics(&diagnostics);
                    Error::Frontend(err)
                })?;

        Ok((typed_crate, resolved_dependencies))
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

#[derive(Debug)]
pub(crate) struct TemporaryArtifacts {
    pub(crate) path: PathBuf,
}

impl TemporaryArtifacts {
    pub(crate) fn new() -> Result<Self> {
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
