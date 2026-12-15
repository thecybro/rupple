//! Language-level public interfaces for separately compiled Rupple crates.
//!
//! This data describes what another Rupple crate may call. It intentionally
//! contains no target-specific linker symbols: those belong to a backend artifact.

use std::collections::HashSet;

use crate::Type;

/// Stable identity of one compiled crate instance, chosen by the build system.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CrateIdentity {
    name: String,
    disambiguator: String,
}

impl CrateIdentity {
    /// Create an identity. Both components must be non-empty and deterministic.
    pub fn new(
        name: impl Into<String>,
        disambiguator: impl Into<String>,
    ) -> std::result::Result<Self, InterfaceError> {
        let name = name.into();
        let disambiguator = disambiguator.into();
        if name.is_empty() || disambiguator.is_empty() {
            return Err(InterfaceError::EmptyCrateIdentityComponent);
        }
        Ok(Self {
            name,
            disambiguator,
        })
    }

    /// Source-level name used to qualify paths such as `math::add`.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Distinguishes dependency instances with the same source-level name.
    pub fn disambiguator(&self) -> &str {
        &self.disambiguator
    }
}

/// One public function and its language-level signature.
///
/// `path` contains module segments followed by the function name; the crate name
/// is kept in [`CrateInterface::identity`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InterfaceFunction {
    path: Box<[String]>,
    parameters: Box<[Type]>,
    return_type: Type,
}

impl InterfaceFunction {
    /// Create one exported function signature.
    pub fn new(
        path: impl Into<Box<[String]>>,
        parameters: impl Into<Box<[Type]>>,
        return_type: Type,
    ) -> Self {
        Self {
            path: path.into(),
            parameters: parameters.into(),
            return_type,
        }
    }

    /// Module path followed by the function name.
    pub fn path(&self) -> &[String] {
        &self.path
    }

    /// Parameter types in declaration order.
    pub fn parameters(&self) -> &[Type] {
        &self.parameters
    }

    /// Function result type.
    pub fn return_type(&self) -> Type {
        self.return_type
    }
}

/// The public language surface of one compiled crate, independent of a backend.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CrateInterface {
    identity: CrateIdentity,
    functions: Box<[InterfaceFunction]>,
}

impl CrateInterface {
    /// Build a checked interface with unique, non-empty function paths.
    pub fn new(
        identity: CrateIdentity,
        functions: impl Into<Box<[InterfaceFunction]>>,
    ) -> std::result::Result<Self, InterfaceError> {
        let functions = functions.into();
        let mut paths = HashSet::with_capacity(functions.len());
        
        for function in functions.iter() {
            if function.path.is_empty() || function.path.iter().any(String::is_empty) {
                return Err(InterfaceError::InvalidFunctionPath);
            }
            // We get true if the value was newly inserted,
            // false if we have overwritten the value; aka duplicate
            if !paths.insert(function.path.to_vec()) {
                return Err(InterfaceError::DuplicateFunctionPath(
                    function.path.to_vec().into_boxed_slice(),
                ));
            }
        }
        Ok(Self {
            identity,
            functions,
        })
    }

    /// Identity used to qualify this dependency in source code.
    pub fn identity(&self) -> &CrateIdentity {
        &self.identity
    }

    /// Exported functions in deterministic artifact order.
    pub fn functions(&self) -> &[InterfaceFunction] {
        &self.functions
    }

    /// Find an exported function by its logical module/function path.
    pub fn function(&self, path: &[String]) -> Option<(usize, &InterfaceFunction)> {
        self.functions
            .iter()
            .position(|function| function.path() == path)
            .map(|index| (index, &self.functions[index]))
    }
}

/// Structural errors in a compiler-produced or decoded language interface.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InterfaceError {
    EmptyCrateIdentityComponent,
    InvalidFunctionPath,
    DuplicateFunctionPath(Box<[String]>),
}
