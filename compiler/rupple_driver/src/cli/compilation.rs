use std::path::{Path, PathBuf};

use rupple_frontend::{DiagCtx, TypedCrate};

use crate::cli::output::{report_diagnostics, uses_sysroot_dependency};
use crate::dependency;
use crate::source::FileSystemSource;
use crate::{dependency::DependencyBuild, library::LibraryDependency, toolchain::Sysroot};
use crate::{Result, Error};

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
        explicit_archives: &[PathBuf]
    ) -> Result<Compilation> {
        sysroot.validate_primitive_header()?;
    
        let mut dependency_build = DependencyBuild::new(
            explicit_archives,
            [sysroot.target_library_directory()],
            [sysroot.source_crate_directory()],
            sysroot.include_directory(),
        )?;
    
        let mut provider = FileSystemSource;
        let mut diagnostics = DiagCtx::new();
    
        let loaded_crate = rupple_frontend::load_crate(
            source,
            &mut provider,
            &mut diagnostics
        )
        .map_err(|err| {
            report_diagnostics(&diagnostics);
            Error::Frontend(err)
        })?;
    
        let dependency_crate_names = rupple_frontend::referenced_crate_roots(&loaded_crate);
    
        let resolved_dependencies = dependency_build.resolve(&dependency_crate_names)?;
        
        let dependency_interfaces = dependency::interfaces(&resolved_dependencies);
    
        let checked_krate = rupple_frontend::check_crate(
            loaded_crate,
            &dependency_interfaces,
            &mut diagnostics
        )
        .map_err(|err| {
            report_diagnostics(&diagnostics);
            Error::Frontend(err)
        })?;
    
        if dependency_build.uses_toolchain_sources()
        || uses_sysroot_dependency(&resolved_dependencies, &sysroot) {
            sysroot.validate_toolchain_metadata()?;
        }
    
        Ok(Compilation {
            krate: checked_krate,
            dependencies: resolved_dependencies,
            dependency_build
        })
    }

    pub(crate) fn uses_toolchain_sources(&self) -> bool {
        self.dependency_build.uses_toolchain_sources()
    }

    pub(crate) fn collect_archives(&self, sysroot: &Sysroot) -> Vec<PathBuf>{
        dependency::collect_archives(
            &self.dependencies,
            self.dependency_build.archives.explicit_archives(),
            &sysroot
        )
    }
}
