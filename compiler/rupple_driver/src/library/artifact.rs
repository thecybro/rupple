use std::path::{Path, PathBuf};

use rupple_c_codegen::{CCodegen, CLinkageMetadata};
use rupple_frontend::{CrateIdentity, CrateInterface, TypedCrate};
#[cfg(test)]
use rupple_frontend::{DiagCtx, SourceProvider};

use super::metadata;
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

impl LibraryDependency {
    pub fn identity(&self) -> &CrateIdentity {
        &self.interface.identity()
    }
}

pub(crate) fn write_library_artifacts<'a>(
    typed_crate: &TypedCrate,
    identity: &CrateIdentity,
    dependencies: impl Iterator<Item = &'a LibraryDependency>,
    direct_dependencies: impl Iterator<Item = &'a LibraryDependency>,
    output_archive: &Path,
    abi_include_directory: &Path,
) -> Result<BuiltLibrary> {
    let linkage = dependencies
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

    let required_crates = direct_dependencies
        .map(|dep| dep.identity().clone())
        .collect::<Vec<_>>();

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
    direct_dependencies: &[LibraryDependency],
    output_archive: &Path,
    abi_include_directory: &Path,
) -> Result<BuiltLibrary> {
    let interfaces = dependencies
        .iter()
        .map(|dependency| dependency.interface.clone())
        .collect::<Vec<_>>();

    let loaded = rupple_frontend::load_crate(root_path, provider, diagnostics)?;
    let typed_crate = rupple_frontend::check_crate(&loaded, &interfaces, diagnostics)?;

    write_library_artifacts(
        &typed_crate,
        identity,
        dependencies.iter(),
        dependencies.iter().filter(|d| direct_dependencies.contains(d)),
        output_archive,
        abi_include_directory,
    )
}
