use crate::{Diagnostic, Severity, SourceId, SourceMap};

/// A clean API the clients can use to create, and find
/// diagnostics
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct DiagCtx {
    sources: SourceMap,
    diagnostics: Vec<Diagnostic>,
}

impl DiagCtx {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Just a thin wrapper over the `add_file()` method implemented on [`SourceMap`]
    /// which holds the information about all the files present in the program
    ///
    /// But this updates the instance of [`SourceMap`] inside `DiagCtx`
    pub fn add_source(&mut self, name: impl Into<String>, text: impl Into<String>) -> SourceId {
        self.sources.add_file(name, text)
    }

    /// Returns the diagnostic sources you have added till now
    #[must_use]
    pub fn source_map(&self) -> &SourceMap {
        &self.sources
    }

    /// Adds a new diagnostic to the context
    pub fn emit(&mut self, diagnostic: Diagnostic) {
        self.diagnostics.push(diagnostic);
    }

    /// Returns all the diagnostics you have
    #[must_use]
    pub fn diagnostics(&self) -> &[Diagnostic] {
        &self.diagnostics
    }

    /// Returns `true` if there are any errors happened/
    /// emited till now.
    #[must_use]
    pub fn has_errors(&self) -> bool {
        self.diagnostics
            .iter()
            .any(|err| err.severity == Severity::Error)
    }
}
