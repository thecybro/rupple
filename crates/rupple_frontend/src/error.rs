use std::path::PathBuf;

use crate::{
    Diagnostic, LexDiagnostic, ParseDiagnostic, Span, ToDiagnostic, TypeDiagnostic,
    diagnostic_optional_span,
};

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

#[derive(Debug, Clone, PartialEq)]
pub enum FrontendError {
    Lex(LexDiagnostic),
    Parse(ParseDiagnostic),
    ModuleLoad(ModuleLoadError),
    TypeCheck(TypeDiagnostic),
}

pub type Result<T> = std::result::Result<T, FrontendError>;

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

impl ToDiagnostic for FrontendError {
    fn to_diagnostic(&self) -> Diagnostic {
        match self {
            Self::Lex(error) => error.to_diagnostic(),
            Self::Parse(error) => error.to_diagnostic(),
            Self::ModuleLoad(error) => error.to_diagnostic(),
            Self::TypeCheck(error) => error.to_diagnostic(),
        }
    }
}

impl From<LexDiagnostic> for FrontendError {
    fn from(error: LexDiagnostic) -> FrontendError {
        FrontendError::Lex(error)
    }
}

impl From<ParseDiagnostic> for FrontendError {
    fn from(error: ParseDiagnostic) -> FrontendError {
        FrontendError::Parse(error)
    }
}

impl From<TypeDiagnostic> for FrontendError {
    fn from(error: TypeDiagnostic) -> FrontendError {
        FrontendError::TypeCheck(error)
    }
}
