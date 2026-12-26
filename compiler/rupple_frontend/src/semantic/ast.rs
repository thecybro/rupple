use crate::{
    language::{ArithmeticOp, AssignOp, ComparisonOp, Type, UnaryFixity, UnaryOp},
    module::{ModuleId, Visibility},
    source::{SourceId, Span, Spanned},
};

use super::interface::{CrateInterface, InterfaceFunction};

/// A source name together with the location of that name in its source file.
pub type TypedName = Spanned<String>;

/// A semantically checked crate. Its module structure mirrors the loaded crate,
/// while references inside function bodies point to resolved declarations.
#[derive(Debug, Clone, PartialEq)]
pub struct TypedCrate {
    /// ID of the entry module; indexes [`TypedCrate::modules`].
    pub root: ModuleId,
    /// Modules are stored in module-ID order.
    pub modules: Box<[TypedModule]>,
    /// Interfaces used to type-check calls into separately compiled dependencies.
    pub dependencies: Box<[CrateInterface]>,
}

impl TypedCrate {
    /// Find a module by its stable ID.
    #[must_use]
    pub fn module(&self, id: ModuleId) -> Option<&TypedModule> {
        self.modules.get(id.index())
    }

    /// Find a function by its module-local ID.
    #[must_use]
    pub fn function(&self, id: FunctionId) -> Option<&TypedFunction> {
        self.module(id.module())?.functions.get(id.index())
    }

    /// Resolve a dependency function ID against the retained interface table.
    #[must_use]
    pub fn dependency_function(&self, id: DependencyFunctionId) -> Option<&InterfaceFunction> {
        self.dependencies
            .get(id.dependency_index())?
            .functions()
            .get(id.function_index())
    }
}

/// One source module in the checked crate.
#[derive(Debug, Clone, PartialEq)]
pub struct TypedModule {
    pub id: ModuleId,
    pub parent: Option<ModuleId>,
    /// Name as written in the parent's module declaration; absent for the root.
    pub name: Option<TypedName>,
    /// Visibility from the parent's declaration; the root has no declaration.
    pub visibility: Option<Visibility>,
    /// Full span of the parent's module declaration; absent for the root.
    pub declaration_span: Option<Span>,
    /// Source file containing this module's function items.
    pub source: SourceId,
    /// Functions from this module, kept in source order.
    pub functions: Box<[TypedFunction]>,
}

/// Stable reference to a function. The index is local to its module.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FunctionId {
    module: ModuleId,
    index: usize,
}

impl FunctionId {
    pub(crate) fn new(module: ModuleId, index: usize) -> Self {
        Self { module, index }
    }

    #[must_use]
    pub fn module(self) -> ModuleId {
        self.module
    }

    #[must_use]
    pub fn index(self) -> usize {
        self.index
    }
}

/// A checked function declaration.
#[derive(Debug, Clone, PartialEq)]
pub struct TypedFunction {
    pub id: FunctionId,
    pub name: TypedName,
    pub span: Span,
    pub visibility: Visibility,
    pub parameters: Box<[FunctionParameter]>,
    /// Always explicit in the checked tree; omitted source annotations have
    /// already been resolved to the language's default return type.
    pub return_type: Type,
    pub implementation: FunctionImplementation,
}

/// Whether a function is implemented in Rupple or supplied by a foreign ABI.
#[derive(Debug, Clone, PartialEq)]
pub enum FunctionImplementation {
    Rupple(Box<[TypedStmt]>),
    /// The declared name is the external C symbol. This is an explicit ABI
    /// boundary, not a Rupple function body.
    ExternalC {
        symbol: String,
    },
}

/// Identity of a local binding, unique within its function.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BindingId {
    function: FunctionId,
    index: usize,
}

impl BindingId {
    pub(crate) fn new(function: FunctionId, index: usize) -> Self {
        Self { function, index }
    }

    #[must_use]
    pub fn function(self) -> FunctionId {
        self.function
    }

    #[must_use]
    pub fn index(self) -> usize {
        self.index
    }
}

/// A target of a checked call: a function in this crate or one in a dependency.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FunctionTarget {
    Local(FunctionId),
    Dependency(DependencyFunctionId),
}

/// Stable index of an exported function in one dependency interface.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DependencyFunctionId {
    dependency_index: usize,
    function_index: usize,
}

impl DependencyFunctionId {
    /// Construct a reference to an exported function in a dependency interface.
    #[must_use]
    pub fn new(dependency_index: usize, function_index: usize) -> Self {
        Self {
            dependency_index,
            function_index,
        }
    }

    #[must_use]
    pub fn dependency_index(self) -> usize {
        self.dependency_index
    }

    #[must_use]
    pub fn function_index(self) -> usize {
        self.function_index
    }
}

/// A checked function parameter and its resolved local-binding identity.
#[derive(Debug, Clone, PartialEq)]
pub struct FunctionParameter {
    pub binding: BindingId,
    pub name: TypedName,
    pub ty: Type,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TypedExpr {
    pub kind: TypedExprKind,
    /// Every successful expression has one definite type.
    pub ty: Type,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TypedStmt {
    pub kind: TypedStmtKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum TypedExprKind {
    Unit,
    Integer(i64),
    /// `span` identifies the use site; `binding` identifies its declaration.
    Identifier {
        binding: BindingId,
        name: String,
    },
    Boolean(bool),
    Comparison {
        left: Box<TypedExpr>,
        operator: ComparisonOp,
        right: Box<TypedExpr>,
    },
    Arithmetic {
        left: Box<TypedExpr>,
        operator: ArithmeticOp,
        right: Box<TypedExpr>,
    },
    Unary {
        operator: UnaryOp,
        operand: Box<TypedExpr>,
        fixity: UnaryFixity,
    },
    FunctionCall {
        /// The resolved local or dependency target; backends do no name lookup.
        function: FunctionTarget,
        /// Source-spanned call path, e.g. `math::add`.
        path: Box<[TypedName]>,
        arguments: Box<[TypedExpr]>,
    },
}

#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum TypedStmtKind {
    Let {
        binding: BindingId,
        identifier: TypedName,
        mutable: bool,
        /// The inferred or checked type; raw optional annotations are gone.
        ty: Type,
        expression: TypedExpr,
    },
    Assign {
        binding: BindingId,
        identifier: TypedName,
        operator: AssignOp,
        expression: TypedExpr,
    },
    If {
        condition: TypedExpr,
        body: Box<[TypedStmt]>,
    },
    While {
        condition: TypedExpr,
        body: Box<[TypedStmt]>,
    },
    Return(TypedExpr),
    Expression(TypedExpr),
}

impl std::fmt::Display for FunctionParameter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.name.node, self.ty)
    }
}
