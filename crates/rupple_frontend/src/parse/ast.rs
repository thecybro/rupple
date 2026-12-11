use crate::{
    module::{ModuleId, Visibility},
    source::{SourceId, Span},
};

use crate::language::{ArithmeticOp, AssignOp, ComparisonOp, Type, UnaryFixity, UnaryOp};

use crate::language::BooleanVal;
use crate::source::Spanned;

/// One parsed Source file with its SourceId
/// and the parsed items inside it
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ParsedModule {
    pub(crate) source: SourceId,
    pub(crate) items: Box<[RawItem]>,
}

/// Parsed crate assembled from the root source and all declared modules.
/// Modules remain separate instead of being flattened, so parent/child
/// relationships and each file's source identity are preserved.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RawCrate {
    /// ID of the entry module; indexes `modules`.
    pub(crate) root: ModuleId,
    /// Module table. A module's ID is its index in this slice.
    pub(crate) modules: Box<[RawModule]>,
}

/// The top-level items parsed from one source file.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RawModule {
    /// This module's index in `RawCrate::modules`.
    pub(crate) id: ModuleId,
    /// The module containing the declaration that loaded this one; absent for root.
    pub(crate) parent: Option<ModuleId>,
    /// The `mod name;` identifier that declared this module; absent for root.
    /// Its span points back to that declaration in the parent source file.
    pub(crate) name: Option<RawName>,
    /// Visilibity from the parent's module declaration; and root has no visibility/declaration
    pub(crate) visibility: Option<Visibility>,
    /// Span of the declaration in the parent module
    pub(crate) declaration_span: Option<Span>,
    /// Source file ID used by spans in this module's parsed items.
    pub(crate) source: SourceId,
    /// Functions and module declarations from this file, with their source spans.
    pub(crate) items: Box<[RawItem]>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RawFunctionParameter {
    pub name: RawName,
    pub data_type: Type,
}

pub(crate) type RawItem = Spanned<RawItemKind>;

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum RawItemKind {
    ModuleDecl {
        name: RawName,
        visibility: Visibility,
    },
    Function {
        name: RawName,
        visibility: Visibility,
        parameters: Box<[RawFunctionParameter]>,
        return_type: Type,
        body: Box<[RawStmt]>,
    },
    /// A foreign function declaration. Its source-level name is also the C symbol
    /// for now; an explicit link-name annotation can be added when needed.
    ExternalCFunction {
        name: RawName,
        visibility: Visibility,
        parameters: Box<[RawFunctionParameter]>,
        return_type: Type,
    },
}

/// Expression and Statement kinds with spans
pub type RawExpr = Spanned<RawExprKind>;
pub type RawStmt = Spanned<RawStmtKind>;

pub type RawName = Spanned<String>;

/// Syntax tree produced directly by the parser.
///
/// Raw nodes may still refer to undeclared names, contain invalid type
/// combinations, and call unknown functions. They must be checked by the
/// semantic phase before being passed to a backend.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum RawExprKind {
    Unit,
    Integer(i64),
    Float(f64),
    String(String),
    Identifier(String),
    Boolean(BooleanVal),
    Comparison {
        left: Box<RawExpr>,
        operator: ComparisonOp,
        right: Box<RawExpr>,
    },
    Arithmetic {
        left: Box<RawExpr>,
        operator: ArithmeticOp,
        right: Box<RawExpr>,
    },
    Unary {
        operator: UnaryOp,
        operand: Box<RawExpr>,
        fixity: UnaryFixity,
    },
    FunctionCall {
        /// Segments of a qualified function path, including the function name.
        /// `math::add` is represented as `[math, add]`.
        path: Box<[RawName]>,
        arguments: Box<[RawExpr]>,
    },
}

#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum RawStmtKind {
    Let {
        identifier: RawName,
        mutable: bool,
        annotation: Option<Type>,
        expression: RawExpr,
    },
    Assign {
        identifier: RawName,
        operator: AssignOp,
        expression: RawExpr,
    },
    If {
        condition: RawExpr,
        body: Box<[RawStmt]>,
    },
    While {
        condition: RawExpr,
        body: Box<[RawStmt]>,
    },
    Return(RawExpr),
    Expression(RawExpr),
}
