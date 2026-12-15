//! Translate a semantically checked Rupple crate into separate C translation units.
//!
//! The code generator consumes only [`TypedCrate`]: names and calls are already
//! resolved by the frontend, so codegen does not redo module or function lookup.
//! It emits an application translation unit or a generic library implementation
//! and public C ABI header. Every output in one operation shares the same resolved
//! C symbol table.
//!
//! Generated C uses primitive ABI types declared in `ruppletype.h`. The C runtime
//! remains a separately installed archive and is
//! never copied into generated translation units. The caller decides how to
//! write and link returned artifacts with installed sysroot components.

use std::collections::HashMap;

pub use rupple_frontend::CrateIdentity;
use rupple_frontend::{
    CrateInterface, DependencyFunctionId, FunctionId, FunctionTarget, InterfaceError, Type,
    TypedCrate,
};

use crate::{
    emitter::{CEmitter, OutputUnit},
    interface::generate_library_interface,
    symbols::{generate_library_symbols, generate_symbols},
};

mod emitter;
mod interface;
mod symbols;
mod utils;

mod tests;

/// A failure while lowering a valid typed Rupple crate to the currently
/// supported subset of C.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CodegenError {
    /// A module's ID does not match its position in the typed crate's module table.
    InvalidModuleTable,
    /// The crate's root module ID does not refer to a module in the module table.
    InvalidRootModule,
    /// The root module has no `main` function.
    MissingEntryPoint,
    /// `main` does not yet have the supported `fn main() -> Unit` signature.
    UnsupportedEntryPoint,
    /// A statement kind has no C lowering yet.
    UnsupportedStatement,
    /// An arithmetic operator has no C lowering yet.
    UnsupportedArithmeticOperator,
    /// A comparison operator has no C lowering yet.
    UnsupportedComparisonOperator,
    /// A unary operator has no C lowering yet.
    UnsupportedUnaryOperator,
    /// An expression kind has no C lowering yet.
    UnsupportedExpression,
    /// A Rupple type has no C representation yet.
    UnsupportedType(Type),
    /// A non-root module refers to a missing parent or has an invalid ancestry chain.
    InvalidModuleHierarchy,
    /// A typed call/declaration references a function absent from the symbol table.
    UnknownFunction(FunctionId),
    /// A linker name is not a valid C identifier.
    InvalidCSymbol(String),
    /// Two Rupple functions would be emitted with the same C symbol.
    DuplicateSymbol(String),
    /// The generated public interface failed structural validation.
    InvalidCrateInterface(InterfaceError),
    /// A dependency call has no matching backend linkage artifact.
    MissingDependencyLinkage(DependencyFunctionId),
    /// The backend linkage artifact does not match the language interface.
    InvalidDependencyLinkage,
}

pub(crate) type Result<T> = std::result::Result<T, CodegenError>;

/// Generated C files for one separately compiled Rupple library crate.
///
/// `implementation` contains Rupple function bodies but no C `main`. `header`
/// exposes public functions and uses primitive C ABI types from `ruppletype.h`.
/// `interface` is the Rupple-facing API metadata; the driver owns
/// its on-disk encoding and packaging alongside a compiled archive. Public symbols
/// use crate identity and logical paths, not module indexes or source paths.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CLibraryArtifacts {
    /// C implementation translation unit for all Rupple functions in the crate.
    pub implementation: String,
    /// Public C ABI declarations for all public functions, including foreign declarations.
    pub header: String,
    /// Public language signatures, independent of the C backend.
    pub interface: CrateInterface,
    /// C-specific exported symbol mapping to package alongside the interface.
    pub c_linkage: CLinkageMetadata,
}

/// A C backend symbol assigned to one exported logical function path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CLinkageFunction {
    pub path: Box<[String]>,
    pub symbol: String,
}

/// Target-specific symbol mapping paired with a language-level crate interface.
///
/// The record order matches the interface's exported function order, and each
/// entry repeats its logical path so mismatched or stale pairs can be detected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CLinkageMetadata {
    pub identity: CrateIdentity,
    pub functions: Box<[CLinkageFunction]>,
}

/// Stateless entry point for C code generation.
#[derive(Debug)]
pub struct CCodegen;

impl CCodegen {
    /// Emit a standalone Rupple library implementation and public C header.
    ///
    /// Unlike [`generate`], this operation does not require a root `main`, does
    /// not emit a C entry point, and includes functions from every module. Only
    /// public functions are placed in the generated header and interface. Public
    /// symbols are stable for the same crate identity and logical API paths;
    /// private functions use crate-namespaced internal IDs.
    pub fn generate_library(
        krate: &TypedCrate,
        identity: &CrateIdentity,
    ) -> Result<CLibraryArtifacts> {
        Self::generate_library_with_dependencies(krate, identity, &[])
    }

    /// Emit a library while resolving calls through supplied dependency linkage.
    pub fn generate_library_with_dependencies(
        krate: &TypedCrate,
        identity: &CrateIdentity,
        dependency_linkage: &[CLinkageMetadata],
    ) -> Result<CLibraryArtifacts> {
        let symbols = generate_library_symbols(krate, identity, dependency_linkage)?;
        let mut implementation = CEmitter::new(OutputUnit::Library, &symbols);
        implementation.emit_crate(krate)?;

        let mut header = CEmitter::new(OutputUnit::LibraryHeader, &symbols);
        header.emit_crate(krate)?;
        let interface = generate_library_interface(krate, identity)?;
        let c_linkage = generate_c_linkage(krate, &interface, &symbols)?;

        Ok(CLibraryArtifacts {
            implementation: implementation.output(),
            header: header.output(),
            interface,
            c_linkage,
        })
    }

    /// Emit only the application translation unit, without rebuilding library code.
    pub fn generate_application(krate: &TypedCrate) -> Result<String> {
        Self::generate_application_with_dependencies(krate, &[])
    }

    /// Emit an application using language interfaces plus their C linkage artifacts.
    pub fn generate_application_with_dependencies(
        krate: &TypedCrate,
        dependency_linkage: &[CLinkageMetadata],
    ) -> Result<String> {
        let symbols = generate_symbols(krate, dependency_linkage)?;
        let mut application = CEmitter::new(OutputUnit::Application, &symbols);
        application.emit_crate(krate)?;
        Ok(application.output())
    }
}

fn generate_c_linkage(
    krate: &TypedCrate,
    interface: &CrateInterface,
    symbols: &HashMap<FunctionTarget, String>,
) -> Result<CLinkageMetadata> {
    let functions = krate
        .modules
        .iter()
        .filter(|module| rupple_c_codegen_publicly_reachable(krate, module.id))
        .flat_map(|module| {
            let module_path = crate::utils::module_path_segments(krate, module.id)
                .unwrap_or_default()
                .into_iter()
                .map(str::to_owned)
                .collect::<Vec<_>>();
            module.functions.iter().filter_map(move |function| {
                if function.visibility != rupple_frontend::Visibility::Public {
                    return None;
                }
                let mut path = module_path.clone();
                path.push(function.name.node.clone());
                symbols
                    .get(&FunctionTarget::Local(function.id))
                    .map(|symbol| CLinkageFunction {
                        path: path.into_boxed_slice(),
                        symbol: symbol.clone(),
                    })
            })
        })
        .collect::<Vec<_>>();
    if functions.len() != interface.functions().len()
        || functions
            .iter()
            .zip(interface.functions())
            .any(|(link, item)| link.path.as_ref() != item.path())
    {
        return Err(CodegenError::InvalidDependencyLinkage);
    }
    Ok(CLinkageMetadata {
        identity: interface.identity().clone(),
        functions: functions.into_boxed_slice(),
    })
}

fn rupple_c_codegen_publicly_reachable(
    krate: &TypedCrate,
    module: rupple_frontend::ModuleId,
) -> bool {
    crate::utils::is_publicly_reachable(krate, module).unwrap_or(false)
}
