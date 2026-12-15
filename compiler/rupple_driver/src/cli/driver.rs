use std::path::{Path, PathBuf};

use rupple_c_codegen::CCodegen;
use rupple_frontend::CrateIdentity;

use crate::{
    Error, Result, 
    cli::{
        Cli,
        Compilation,
        output::{
            default_output_path, uses_sysroot_dependency, write_artifact
        }
    }, 
    dependency, 
    library::{
        BuiltLibrary, write_library_artifacts
    },  toolchain::{self, Sysroot},
};

/// Run the Cli driver and take action based on user input
pub(crate) fn run_cli() -> Result<()> {
    let action = match Cli::new()? {
        Cli::BuildLibrary { 
            source, 
            output, 
            crate_name, 
            crate_id,
            dependencies,
            sysroot
        } => {
            build_library_from_cli(
                &source,
                &output,
                &crate_name,
                &crate_id,
                &dependencies,
                sysroot
            )?;

            return Ok(());
        }

        Cli::None => {
            return Ok(());
        }
        
        action => action,
    };

    let parts = action.parts();

    let source = parts.source
        .ok_or_else(|| Error::Toolchain("source is required".to_string()))?;

    let output = parts.output
        .map(Path::to_path_buf)
        .unwrap_or_else(|| default_output_path(source, parts.emit_c));

    if output == source {
        return Err(Error::Toolchain(
            "output path must not override the input source file".to_string()
        ))
    }

    let sysroot = Sysroot::resolve(
        parts.sysroot
            .map(Path::to_path_buf)
    )?;

    sysroot.validate_primitive_header()?;

    let explicit_archives = parts.dependencies;
    
    let compilation = Compilation::new(source, sysroot.clone(), explicit_archives)?;

    if uses_sysroot_dependency(
        &compilation.dependencies,
        &sysroot
    ) ||
        compilation.uses_toolchain_sources() 
    {
        sysroot.validate_toolchain_metadata()?;
    }

    let linkage = compilation
        .dependencies
        .iter()
        .map(|dep| dep.c_linkage.clone())
        .collect::<Vec<_>>();

    let c_source = CCodegen::generate_application_with_dependencies(
        &compilation.krate,
        &linkage
    )?;

    if parts.emit_c {
        return write_artifact(&output, &c_source);
    }

    let archives = dependency::collect_archives(
        &compilation.dependencies,
        explicit_archives,
        &sysroot
    );

    if parts.run {
        toolchain::run_program(&output, &c_source, &archives, &sysroot)
    } else {
        toolchain::link_program(&output, &c_source, &archives, &sysroot)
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
    req_sysroot: Option<PathBuf>
) -> Result<BuiltLibrary> {
    let sysroot = Sysroot::resolve(req_sysroot)?;

    sysroot.validate_primitive_header()?;

    let identity = CrateIdentity::new(crate_name, crate_id)
        .map_err(|err|{
            Error::Toolchain(format!(
                "invalid crate identity!: {err:?}"
            ))
        })?;

    let compilation = Compilation::new(
        source,
        sysroot.clone(),
        dependency_archives
    )?;

    let dependencies = &compilation.dependencies;

    if uses_sysroot_dependency(
        dependencies, 
        &sysroot
    ) || compilation.uses_toolchain_sources() 
    {
        sysroot.validate_toolchain_metadata()?;
    }

    write_library_artifacts(
        &compilation.krate,
        &identity,
        dependencies,
        output,
        &sysroot.include_directory()
    )
    
}

