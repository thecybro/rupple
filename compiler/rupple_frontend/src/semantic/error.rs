use crate::{Diagnostic, RawExpr, Span, Spanned, ToDiagnostic, UnaryFixity, diagnostic_at};

use crate::{
    ArithmeticOp, Type,
    language::{ComparisonOp, UnaryOp},
};

pub type TypeDiagnostic = Spanned<TypeError>;

pub(super) type Result<T> = std::result::Result<T, TypeDiagnostic>;

pub(crate) fn type_diagnostic(node: TypeError, span: Span) -> TypeDiagnostic {
    TypeDiagnostic { node, span }
}

#[derive(Debug, Clone, PartialEq)]
pub enum TypeError {
    UndefinedVariable(String),

    UndefinedFunction(String),

    AmbiguousDependency(String),

    UndefinedModule(String),

    PrivateModule(String),

    PrivateFunction(String),

    DuplicateVariable(String),

    DuplicateFunctionDeclaration(String),

    InvalidMutationTarget,

    ImmutableAssignment(String),

    UnsupportedExpression(RawExpr),

    TypeMismatch {
        expected: Type,
        found: Type,
    },

    InvalidArithmeticOperation {
        left: Type,
        operator: ArithmeticOp,
        right: Type,
    },

    InvalidComparisonOperation {
        left: Type,
        operator: ComparisonOp,
        right: Type,
    },

    InvalidUnaryOperation {
        operator: UnaryOp,
        found: Type,
        fixity: UnaryFixity,
    },

    ConditionMustBeBoolean {
        found: Type,
    },

    WrongArgumentCount {
        expected: usize,
        found: usize,
    },

    InvalidArgumentType {
        parameter: usize,
        expected: Type,
        found: Type,
    },

    ReturnOutsideFunction,
    StatementOutsideFunction,

    InvalidReturnType {
        expected: Type,
        found: Type,
    },
}

/// Implements the `ToDiagnostic` trait for `TypeDiagnostic`
/// which allows anything with instance of `TypeDiagnostic` to
/// call the `ToDiagnostic` methods on it
impl ToDiagnostic for TypeDiagnostic {
    fn to_diagnostic(&self) -> Diagnostic {
        let message = match &self.node {
            TypeError::UndefinedVariable(name) => format!("cannot find variable `{name}`"),
            TypeError::UndefinedFunction(name) => format!("cannot find function `{name}`"),
            TypeError::AmbiguousDependency(name) => {
                format!("dependency name `{name}` is ambiguous; multiple versions are available")
            }
            TypeError::UndefinedModule(name) => format!("cannot find module `{name}`"),
            TypeError::PrivateModule(name) => format!("module `{name}` is private"),
            TypeError::PrivateFunction(name) => format!("function `{name}` is private"),
            TypeError::DuplicateVariable(name) => {
                format!("variable `{name}` is declared more than once in this scope")
            }
            TypeError::DuplicateFunctionDeclaration(name) => {
                format!("function `{name}` is declared more than once in this module")
            }
            TypeError::InvalidMutationTarget => "this expression cannot be mutated".to_string(),
            TypeError::ImmutableAssignment(name) => {
                format!("cannot assign to immutable variable `{name}`")
            }
            TypeError::UnsupportedExpression(expression) => {
                format!("unsupported expression: {:?}", expression.node)
            }
            TypeError::TypeMismatch { expected, found } => {
                format!("expected type `{expected}`, found `{found}`")
            }
            TypeError::InvalidArithmeticOperation {
                left,
                operator,
                right,
            } => format!("operator `{operator:?}` cannot be applied to `{left}` and `{right}`"),
            TypeError::InvalidComparisonOperation {
                left,
                operator,
                right,
            } => format!(
                "comparison operator `{operator:?}` cannot be applied to `{left}` and `{right}`"
            ),
            TypeError::InvalidUnaryOperation {
                operator,
                found,
                fixity,
            } => {
                format!("{fixity:?} operator `{operator:?}` cannot be applied to `{found}`")
            }
            TypeError::ConditionMustBeBoolean { found } => {
                format!("condition must have type `bool`, found `{found}`")
            }
            TypeError::WrongArgumentCount { expected, found } => {
                format!("function expects {expected} argument(s), found {found}")
            }
            TypeError::InvalidArgumentType {
                parameter,
                expected,
                found,
            } => format!(
                "argument {} must have type `{expected}`, found `{found}`",
                parameter + 1
            ),
            TypeError::ReturnOutsideFunction => {
                "return statement is only valid inside a function".to_string()
            }
            TypeError::StatementOutsideFunction => {
                "statement is only valid inside a function".to_string()
            }
            TypeError::InvalidReturnType { expected, found } => {
                format!("function return type is `{expected}`, found `{found}`")
            }
        };
        diagnostic_at(message, self.span, "error occurs here")
    }
}
