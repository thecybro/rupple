pub use rupple_diagnostics::{
    DiagCtx, Diagnostic, SourceFile, SourceId, SourceLocation, SourceMap, Span, Spanned,
};
pub use rupple_diagnostics::{
    diagnostic_at, diagnostic_optional_span
};

/// Trait to convert any type (ideally a layer specific diagnostic)
/// into `Diagnostic` from the `rupple_diagnostics` crate
pub trait ToDiagnostic {
    /// Converts any type into `Diagnostic`
    fn to_diagnostic(&self) -> Diagnostic;
}

pub(crate) fn span(source: SourceId, start: usize, end: usize) -> Span {
    Span { source, start, end }
}

pub(crate) fn spanned<T>(node: T, span: Span) -> Spanned<T> {
    Spanned { node, span }
}
