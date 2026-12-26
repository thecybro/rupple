pub mod error;
pub mod loader;

#[cfg(test)]
mod tests;

#[allow(unused)]
pub(super) use error::*;

#[allow(unused)]
pub(super) use loader::*;

/// Stable index into a typed crate's module table. This is distinct from
/// `SourceId`, which identifies the source file containing a module's syntax.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ModuleId(usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Visibility {
    Private,
    Public,
}

impl ModuleId {
    pub(crate) fn new(index: usize) -> Self {
        Self(index)
    }

    /// Return the module's position in the crate's module table.
    #[must_use]
    pub fn index(self) -> usize {
        self.0
    }
}
