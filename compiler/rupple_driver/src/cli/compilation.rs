use std::path::{Path, PathBuf};

use rupple_frontend::TypedCrate;

use crate::Result;
use crate::cli::output::uses_sysroot_dependency;
use crate::dependency::{self, DependencyBuild, ResolvedDependencyGraph};
use crate::toolchain::Sysroot;

#[derive(Debug)]
pub(crate) struct Compilation {
    pub(crate) krate: TypedCrate,
    pub(crate) dependency_graph: ResolvedDependencyGraph,

    dependency_build: DependencyBuild,
}

impl Compilation {
    pub(crate) fn new(
        source: &Path,
        sysroot: &Sysroot,
        explicit_archives: &[PathBuf],
    ) -> Result<Compilation> {
        sysroot.validate_primitive_header()?;

        let mut dependency_build = DependencyBuild::new(
            explicit_archives,
            [sysroot.target_library_directory()],
            [sysroot.source_crate_directory()],
            sysroot.include_directory(),
        )?;

        let (checked_crate, dependency_graph) = dependency_build.compile_source(source)?;

        if dependency_build.uses_toolchain_sources()
            || uses_sysroot_dependency(&mut dependency_graph.dependencies(), &sysroot)
        {
            sysroot.validate_toolchain_metadata()?;
        }

        Ok(Compilation {
            krate: checked_crate,
            dependency_graph,
            dependency_build,
        })
    }

    pub(crate) fn collect_archives(&self, sysroot: &Sysroot) -> Vec<PathBuf> {
        dependency::collect_archives(
            self.dependency_graph.dependencies_in_link_order(),
            self.dependency_build.archives.explicit_archives(),
            &sysroot,
        )
    }
}
