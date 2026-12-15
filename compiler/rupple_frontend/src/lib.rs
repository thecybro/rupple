use std::path::Path;

mod error;
mod language;
mod module;
mod parse;
mod semantic;
mod source;
mod dependency_roots;

pub use error::*;
pub use language::*;
pub use module::{
    ModuleId, Visibility,
    error::ModuleLoadError,
    loader::{LoadedSource, SourceLoadError, SourceLoadErrorKind, SourceProvider},
};
pub use parse::*;
pub use semantic::*;
pub use source::{
    DiagCtx, Diagnostic, SourceFile, SourceId, SourceLocation, SourceMap, Span, Spanned,
    ToDiagnostic, diagnostic_at, diagnostic_optional_span,
};

use crate::{module::loader::crate_loader};

use dependency_roots::referenced_crate_roots_internal;

#[derive(Debug)]
pub struct LoadedCrate {
    raw: RawCrate
}

pub fn referenced_crate_roots(krate: &LoadedCrate) -> Vec<String> {
    referenced_crate_roots_internal(&krate.raw)
}

pub fn load_crate(
    root_path: &Path,
    provider: &mut impl SourceProvider,
    diag_ctx: &mut DiagCtx
) -> Result<LoadedCrate> {
    let raw = crate_loader(provider, root_path, diag_ctx)
        .map_err(|err| {
            diag_ctx.emit(err.to_diagnostic());
            err
        })?;

    Ok(LoadedCrate { raw })
}

pub fn check_crate(
    krate: LoadedCrate,
    dependencies: &[CrateInterface],
    diag_ctx: &mut DiagCtx
) -> Result<TypedCrate> {
    let checked = TypeChecker::new()
        .check_crate_with_dependencies(krate.raw, dependencies)
        .map_err(FrontendError::from);

    if let Err(err) = &checked {
        diag_ctx.emit(err.to_diagnostic());
    }

    checked
}

pub fn checked_crate(
    root: &Path,
    provider: &mut impl SourceProvider,
    diag_ctx: &mut DiagCtx
) -> Result<TypedCrate> {
    let loaded = load_crate(root, provider, diag_ctx)?;

    check_crate(loaded, &[], diag_ctx)
}

pub fn checked_crate_with_dependencies(
    root_path: &Path,
    provider: &mut impl SourceProvider,
    diag_ctx: &mut DiagCtx,
    dependencies: &[CrateInterface],
) -> Result<TypedCrate> {
    let loaded = load_crate(root_path, provider, diag_ctx)?;

    check_crate(loaded, dependencies, diag_ctx)
}
