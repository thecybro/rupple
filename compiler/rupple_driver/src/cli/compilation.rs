use std::path::{Path, PathBuf};

use rupple_frontend::TypedCrate;

use crate::Result;
use crate::cli::output::uses_sysroot_dependency;
use crate::dependency;
use crate::{dependency::DependencyBuild, library::LibraryDependency, toolchain::Sysroot};

#[derive(Debug)]
pub(crate) struct Compilation {
    pub(crate) krate: TypedCrate,
    pub(crate) dependencies: Vec<LibraryDependency>,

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

        let (checked_crate, resolved_dependencies) = dependency_build.compile_source(source)?;

        if dependency_build.uses_toolchain_sources()
            || uses_sysroot_dependency(&resolved_dependencies, &sysroot)
        {
            sysroot.validate_toolchain_metadata()?;
        }

        Ok(Compilation {
            krate: checked_crate,
            dependencies: resolved_dependencies,
            dependency_build,
        })
    }

    pub(crate) fn collect_archives(&self, sysroot: &Sysroot) -> Vec<PathBuf> {
        dependency::collect_archives(
            &self.dependencies,
            self.dependency_build.archives.explicit_archives(),
            &sysroot,
        )
    }
}
