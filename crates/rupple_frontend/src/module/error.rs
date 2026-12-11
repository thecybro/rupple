
use std::path::PathBuf;

use crate::{Span, ToDiagnostic, Diagnostic, diagnostic_optional_span};

/// A failure while resolving the source files that form a crate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModuleLoadError {
    /// The provider could not read the requested path. The span, when present,
    /// points to the `mod` declaration that requested it; the root has none.
    Source {
        requested_path: PathBuf,
        message: String,
        span: Option<Span>,
    },
    /// Neither supported source-file layout exists for a module declaration.
    NotFound {
        module_name: String,
        flat_path: PathBuf,
        directory_path: PathBuf,
        span: Span,
    },
    /// Both supported source-file layouts exist, so choosing one would hide an
    /// accidental duplicate module definition.
    Ambiguous {
        module_name: String,
        flat_path: PathBuf,
        directory_path: PathBuf,
        span: Span,
    },
    /// A file was encountered again while it was still on the recursive load
    /// chain. The span points to the declaration that closes the cycle.
    Cycle {
        canonical_path: PathBuf,
        span: Option<Span>,
    },
    /// The same canonical source file was requested more than once in a crate.
    DuplicateSource {
        canonical_path: PathBuf,
        span: Option<Span>,
    },
    /// The loader's own reserved-module bookkeeping was inconsistent. This is
    /// an implementation failure, not an error in the user's source program.
    InternalInvariant { message: String },
}

impl ToDiagnostic for ModuleLoadError {
    fn to_diagnostic(&self) -> Diagnostic {
        match self {
            ModuleLoadError::Source {
                requested_path,
                message,
                span,
            } => diagnostic_optional_span(
                format!(
                    "could not load module `{}`: {message}",
                    requested_path.display()
                ),
                *span,
                "module was requested here",
            ),
            ModuleLoadError::NotFound {
                module_name,
                flat_path,
                directory_path,
                span,
            } => diagnostic_optional_span(
                format!(
                    "module `{module_name}` was not found; tried `{}` and `{}`",
                    flat_path.display(),
                    directory_path.display(),
                ),
                Some(*span),
                "module declared here",
            ),
            ModuleLoadError::Ambiguous {
                module_name,
                flat_path,
                directory_path,
                span,
            } => diagnostic_optional_span(
                format!(
                    "module `{module_name}` is ambiguous; both `{}` and `{}` exist",
                    flat_path.display(),
                    directory_path.display(),
                ),
                Some(*span),
                "choose exactly one module file layout",
            ),
            ModuleLoadError::Cycle {
                canonical_path,
                span,
            } => diagnostic_optional_span(
                format!("module cycle includes `{}`", canonical_path.display()),
                *span,
                "this declaration closes the cycle",
            ),
            ModuleLoadError::DuplicateSource {
                canonical_path,
                span,
            } => diagnostic_optional_span(
                format!(
                    "module source `{}` was included more than once",
                    canonical_path.display()
                ),
                *span,
                "duplicate module declaration",
            ),
            ModuleLoadError::InternalInvariant { message } => {
                Diagnostic::error(format!("internal module loader error: {message}"))
            }
        }
    }
}
