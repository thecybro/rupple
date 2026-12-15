use std::path::{Path, PathBuf};

use rupple_c_codegen::CCodegen;
use rupple_frontend::{CrateIdentity, DiagCtx};

use crate::{
    Error, Result,
    cli::{
        Cli, 
        output::{
            default_output_path, uses_sysroot_dependency, write_artifact
        }
    }, 
    dependency::{
        DependencyBuild, check_with_resolver
    }, 
    library::{
        BuiltLibrary, write_library_artifacts
    },
    source::FileSystemSource,
    toolchain::{self, Sysroot},
};

/// Run the Cli driver and take action based on user input
pub(crate) fn run_cli() -> Result<()> {
    let action = match Cli::new()? {
        // If the user has chosen to build the library, we can go straight
        // to building it and we dont care about other argments user passed..
        // 
        // This is just a design decision tho, we could build the cli and
        // check other commands of user; but we will stick to just building
        // library for now (if user chose it)
        Cli::BuildLibrary {
            source,
            output,
            crate_name,
            crate_id,
            dependencies,
            sysroot,
        } => {
            build_library_from_cli(
                &source,
                &output,
                &crate_name,
                &crate_id,
                &dependencies,
                sysroot,
            )?;
            // not doing anything else
            return Ok(());
        }
        action => action,
    };
    if action == Cli::None {
        return Ok(());
    }

    let parts = action.parts();
    let source_path = parts.source
        .ok_or_else(|| Error::Toolchain("Source required for a cli action!".to_string()))?;

    let output_path = parts
        .output
        .map(Path::to_path_buf)
        .unwrap_or_else(|| default_output_path(source_path, parts.emit_c));

    if output_path == *source_path {
        return Err(Error::Toolchain(
            "output path must not overwrite the input source file".to_owned(),
        ));
    }

    let sysroot = Sysroot::resolve(parts.sysroot.map(Path::to_path_buf))?;
    sysroot.validate_primitive_header()?;
    
    let mut dependency_build = DependencyBuild::new(
        parts.dependencies,
        [sysroot.target_library_directory()],
        [sysroot.source_crate_directory()],
        sysroot.include_directory(),
    )?;
    
    let mut provider = FileSystemSource;
    let mut diagnostics = DiagCtx::new();
    let (typed_crate, dependencies) = check_with_resolver(
        source_path,
        &mut provider,
        &mut diagnostics,
        &mut dependency_build,
    )?;
    
    if uses_sysroot_dependency(&dependencies, &sysroot) || dependency_build.uses_toolchain_sources()
    {
        sysroot.validate_toolchain_metadata()?;
    }
    let linkage = dependencies
        .iter()
        .map(|dependency| dependency.c_linkage.clone())
        .collect::<Vec<_>>();
    let c_source = CCodegen::generate_application_with_dependencies(&typed_crate, &linkage)?;

    if parts.emit_c {
        write_artifact(&output_path, &c_source)?;
        return Ok(());
    }

    let mut archives = dependencies
        .iter()
        .map(|dependency| dependency.archive.clone())
        .collect::<Vec<_>>();
    
    if !dependencies.is_empty() {
        for archive in dependency_build.archives.explicit_archives() {
            if !archives.contains(archive) {
                archives.push(archive.clone());
            }
        }
        let runtime = sysroot.runtime_archive();
        if runtime.is_file() && !archives.contains(&runtime) {
            archives.push(runtime);
        }
    }
    if parts.run {
        toolchain::run_program(&output_path, &c_source, &archives, &sysroot)
    } else {
        toolchain::link_program(&output_path, &c_source, &archives, &sysroot)
    }
}

/// User has passed argument to build library (from cli)?
/// Call this function to build it.
/// It builds the library and returns you the [`BuiltLibrary`] instance
/// to see what was built
fn build_library_from_cli(
    source: &Path,
    output: &Path,
    crate_name: &str,
    crate_id: &str,
    dependency_archives: &[PathBuf],
    requested_sysroot: Option<PathBuf>,
) -> Result<BuiltLibrary> {
    let sysroot = Sysroot::resolve(requested_sysroot)?;
    sysroot.validate_primitive_header()?;
    
    let identity = CrateIdentity::new(crate_name, crate_id)
        .map_err(|error| Error::Toolchain(format!("invalid crate identity: {error:?}")))?;
    
    let mut dependency_build = DependencyBuild::new(
        dependency_archives,
        [sysroot.target_library_directory()],
        [sysroot.source_crate_directory()],
        sysroot.include_directory(),
    )?;
    let mut provider = FileSystemSource;
    let mut diagnostics = DiagCtx::new();
    let (typed_crate, dependencies) = check_with_resolver(
        source,
        &mut provider,
        &mut diagnostics,
        &mut dependency_build,
    )?;
    if uses_sysroot_dependency(&dependencies, &sysroot) || dependency_build.uses_toolchain_sources()
    {
        sysroot.validate_toolchain_metadata()?;
    }
    write_library_artifacts(
        &typed_crate,
        &identity,
        &dependencies,
        output,
        &sysroot.include_directory(),
    )
}
