//! Translate a semantically checked Rupple crate into separate C translation units.
//!
//! The code generator consumes only [`TypedCrate`]: names and calls are already
//! resolved by the frontend, so codegen does not redo module or function lookup.
//! [`CCodegen::generate`] first assigns each [`FunctionId`] a C symbol, then emits
//! the application source and, when the crate contains a `std` module, the std
//! source and its public header. If std declares foreign C functions, the hosted
//! runtime source and header are included in the returned artifacts as well.
//!
//! Keeping application C, Rupple std C, and the C runtime separate means user
//! code does not get runtime implementation details mixed into its translation
//! unit. The caller decides how to write and link the resulting files.

use std::collections::HashMap;

use rupple_frontend::{FunctionId, Type, TypedCrate};

use crate::emitter::{
    CEmitter, OutputUnit, generate_symbols, has_external_c_functions_in_std, is_standard_module,
};

mod emitter;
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
    /// Two Rupple functions would be emitted with the same C symbol.
    DuplicateSymbol(String),
}

pub(crate) type Result<T> = std::result::Result<T, CodegenError>;

/// The independent C files produced for one checked Rupple crate.
///
/// `application` is always present. The std source and generated std header are
/// present only when a standard-library module is part of the crate. The hosted
/// runtime files are present only when that std module declares at least one
/// `extern "C"` function. Build drivers should write each available artifact as
/// a separate file and link the C translation units together.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CArtifacts {
    /// Application translation unit containing user-authored Rupple code and C `main`.
    pub application: String,
    /// Rupple std implementations in their own translation unit; absent if no `std` module exists.
    pub standard_library: Option<String>,
    /// Generated declarations shared by application and std C; absent if no `std` module exists.
    pub standard_header: Option<String>,
}

/// Stateless entry point for C code generation.
#[derive(Debug)]
pub struct CCodegen;

impl CCodegen {
    /// Generate all C files needed to build `krate`.
    ///
    /// Symbol assignment happens once and is shared by every emitted file, so a
    /// call from application C and its declaration in the generated std header
    /// always refer to the same C function. Rupple std symbols are derived from
    /// their stable logical module path; ordinary user functions use their
    /// resolved IDs. External C declarations retain their explicitly declared
    /// ABI symbol.
    pub fn generate(krate: &TypedCrate) -> Result<CArtifacts> {
        let symbols: HashMap<FunctionId, String> = generate_symbols(krate)?;

        let mut application = CEmitter::new(OutputUnit::Application, &symbols);
        application.emit_crate(krate)?;

        let has_std = krate
            .modules
            .iter()
            .any(|module| is_standard_module(krate, module.id));

        let (standard_library, standard_header) = if has_std {
            let mut standard_library = CEmitter::new(OutputUnit::StandardLibrary, &symbols);
            standard_library.emit_crate(krate)?;

            let mut standard_header = CEmitter::new(OutputUnit::StandardHeader, &symbols);
            standard_header.emit_crate(krate)?;
            (
                Some(standard_library.output()),
                Some(standard_header.output()),
            )
        } else {
            (None, None)
        };

        Ok(CArtifacts {
            application: application.output(),
            standard_library,
            standard_header,
        })
    }

    /// Whether the crate's std module tree declares an external C function.
    /// The build driver uses this to decide whether to include a target runtime.
    pub fn has_runtime_in_std(krate: &TypedCrate) -> bool {
        has_external_c_functions_in_std(krate)
    }
}
