use std::path::{Path, PathBuf};

use rupple_c_codegen::{CCodegen, CLinkageMetadata};
use rupple_frontend::{CrateIdentity, CrateInterface, TypedCrate};
#[cfg(test)]
use rupple_frontend::{DiagCtx, SourceProvider, checked_crate_with_dependencies};

use super::metadata;
#[cfg(test)]
use crate::cli::output::report_diagnostics;
use crate::{Error, Result, toolchain};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LibraryDependency {
    pub(crate) interface: CrateInterface,
    pub(crate) c_linkage: CLinkageMetadata,
    pub(crate) archive: PathBuf,
    pub(crate) required_crates: Box<[CrateIdentity]>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BuiltLibrary {
    pub(crate) archive: PathBuf,
    pub(crate) interface_metadata: PathBuf,
    pub(crate) c_linkage_metadata: PathBuf,
    pub(crate) dependency_metadata: PathBuf,
    pub(crate) c_header: PathBuf,
    pub(crate) interface: CrateInterface,
    pub(crate) c_linkage: CLinkageMetadata,
    pub(crate) required_crates: Box<[CrateIdentity]>,
}


pub(crate) fn write_library_artifacts(
    typed_crate: &TypedCrate,
    identity: &CrateIdentity,
    dependencies: &[LibraryDependency],
    output_archive: &Path,
    abi_include_directory: &Path,
) -> Result<BuiltLibrary> {
    let linkage = dependencies
        .iter()
        .map(|dependency| dependency.c_linkage.clone())
        .collect::<Vec<_>>();
    let generated = CCodegen::generate_library_with_dependencies(typed_crate, identity, &linkage)?;

    toolchain::build_library_archive(
        &generated.implementation,
        output_archive,
        abi_include_directory,
    )?;
    let interface_metadata = output_archive.with_extension("rmeta");
    let c_linkage_metadata = output_archive.with_extension("clink");
    let dependency_metadata = output_archive.with_extension("rdeps");
    let c_header = output_archive.with_extension("h");
    
    std::fs::write(
        &interface_metadata,
        metadata::encode_interface(&generated.interface).map_err(|error| {
            Error::Toolchain(format!("cannot encode crate interface: {error:?}"))
        })?,
    )?;
    std::fs::write(
        &c_linkage_metadata,
        metadata::encode_c_linkage(&generated.c_linkage).map_err(|error| {
            Error::Toolchain(format!("cannot encode crate C linkage: {error:?}"))
        })?,
    )?;
    std::fs::write(&c_header, generated.header)?;
    
    let mut required_crates = Vec::new();
    for dependency in dependencies {
        let identity = dependency.interface.identity().clone();
        if !required_crates.contains(&identity) {
            required_crates.push(identity);
        }
    }
    std::fs::write(
        &dependency_metadata,
        metadata::encode_dependencies(&required_crates).map_err(|error| {
            Error::Toolchain(format!(
                "cannot encode crate dependency metadata: {error:?}"
            ))
        })?,
    )?;

    Ok(BuiltLibrary {
        archive: output_archive.to_path_buf(),
        interface_metadata,
        c_linkage_metadata,
        dependency_metadata,
        c_header,
        interface: generated.interface,
        c_linkage: generated.c_linkage,
        required_crates: required_crates.into_boxed_slice(),
    })
}


#[cfg(test)]
pub(crate) fn build_library(
    root_path: &Path,
    provider: &mut impl SourceProvider,
    diagnostics: &mut DiagCtx,
    identity: &CrateIdentity,
    dependencies: &[LibraryDependency],
    output_archive: &Path,
    abi_include_directory: &Path,
) -> Result<BuiltLibrary> {
    let interfaces = dependencies
        .iter()
        .map(|dependency| dependency.interface.clone())
        .collect::<Vec<_>>();
    let typed_crate =
        checked_crate_with_dependencies(root_path, provider, diagnostics, &interfaces).map_err(
            |error| {
                report_diagnostics(diagnostics);
                Error::Frontend(error)
            },
        )?;
    write_library_artifacts(
        &typed_crate,
        identity,
        dependencies,
        output_archive,
        abi_include_directory,
    )
}
