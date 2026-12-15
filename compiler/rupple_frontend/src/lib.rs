use std::path::Path;

mod error;
mod language;
mod module;
mod parse;
mod semantic;
mod source;

pub use error::*;
pub use language::*;
pub use module::{
    ModuleId, Visibility,
    error::ModuleLoadError,
    loader::{LoadedSource, SourceLoadError, SourceLoadErrorKind, SourceProvider},
};
// pub use module_loader::{LoadedSource, SourceLoadError, SourceLoadErrorKind, SourceProvider};
pub use parse::*;
pub use semantic::*;
pub use source::{
    DiagCtx, Diagnostic, SourceFile, SourceId, SourceLocation, SourceMap, Span, Spanned,
    ToDiagnostic, diagnostic_at, diagnostic_optional_span,
};

use crate::module::loader::load_crate;
use crate::semantic::{TypeChecker, referenced_crate_roots};

/// Uses your provider (which implements the [`SourceProvider`] trait),
/// and takes the path of the root module; alongside the instance of diagnostic
/// context you pass to it
/// And automatically loads the modules, lexes/parses them and returns a typed
/// [`semantic::TypedCrate`]
pub fn checked_crate(
    root_path: &Path,
    provider: &mut impl SourceProvider,
    diag_ctx: &mut DiagCtx,
) -> Result<TypedCrate> {
    checked_crate_with_dependencies(root_path, provider, diag_ctx, &[])
}

/// Load, parse, and type-check a crate against already loaded dependency interfaces.
///
/// The dependency interfaces contain signatures and linker names, not dependency
/// source text. The returned typed crate retains the interfaces so backends can
/// lower resolved dependency calls without repeating name lookup.
pub fn checked_crate_with_dependencies(
    root_path: &Path,
    provider: &mut impl SourceProvider,
    diag_ctx: &mut DiagCtx,
    dependencies: &[CrateInterface],
) -> Result<TypedCrate> {
    check_loaded_crate(root_path, provider, diag_ctx, |_| dependencies.to_vec())
}

/// Load and check a crate, resolving only dependency roots actually referenced
/// by qualified calls in its parsed modules.
///
/// `resolve_dependencies` receives deterministic crate-name candidates such as
/// `std` from `std::io::print`. It returns the interfaces available for those
/// names; name-to-artifact discovery stays with the caller (usually the driver
/// or package manager), not with the parser/type checker.
pub fn checked_crate_with_dependency_resolver(
    root_path: &Path,
    provider: &mut impl SourceProvider,
    diag_ctx: &mut DiagCtx,
    resolve_dependencies: impl FnOnce(&[String]) -> Vec<CrateInterface>,
) -> Result<TypedCrate> {
    check_loaded_crate(root_path, provider, diag_ctx, resolve_dependencies)
}

/// Function that actually calls the crate loader to load one crate
/// starting from its root file (main.rpl or whatever you ran the compiler with)
/// which loads the root file first, then lexes and parses it and all its children
fn check_loaded_crate(
    root_path: &Path,
    provider: &mut impl SourceProvider,
    diag_ctx: &mut DiagCtx,
    resolve_dependencies: impl FnOnce(&[String]) -> Vec<CrateInterface>,
) -> Result<TypedCrate> {
    let result = load_crate(provider, root_path, diag_ctx).and_then(|raw_crate| {
        let roots = referenced_crate_roots(&raw_crate);
        let dependencies = resolve_dependencies(&roots);
        TypeChecker::new()
            .check_crate_with_dependencies(raw_crate, &dependencies)
            .map_err(FrontendError::from)
    });

    if let Err(error) = &result {
        diag_ctx.emit(error.to_diagnostic());
    }

    result
}
