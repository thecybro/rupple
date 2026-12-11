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
    error::{ModuleLoadError},
    loader::{SourceProvider, LoadedSource, SourceLoadError, SourceLoadErrorKind},
};
// pub use module_loader::{LoadedSource, SourceLoadError, SourceLoadErrorKind, SourceProvider};
pub use parse::*;
pub use semantic::*;
pub use source::{
    DiagCtx, Diagnostic, SourceFile, SourceId, SourceLocation, SourceMap, Span, Spanned,
    ToDiagnostic, diagnostic_at, diagnostic_optional_span,
};

use crate::module::loader::load_crate;
use crate::semantic::TypeChecker;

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
    let result = load_crate(provider, root_path, diag_ctx).and_then(|raw_crate| {
        TypeChecker::new()
            .check_crate(raw_crate)
            .map_err(FrontendError::from)
    });

    if let Err(error) = &result {
        diag_ctx.emit(error.to_diagnostic());
    }

    result
}
