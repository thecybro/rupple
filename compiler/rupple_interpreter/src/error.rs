use rupple_frontend::{
    ArithmeticOp, BindingId, ComparisonOp, FunctionId, TypedExprKind, TypedStmtKind, UnaryFixity,
    UnaryOp,
};

use crate::Value;

pub(super) type Result<T> = std::result::Result<T, EvalError>;

#[derive(Debug, Clone, PartialEq)]
pub enum EvalError {
    MissingEntryPoint,
    EntryPointTakesArguments(usize),
    UnknownFunction(FunctionId),
    ExternalFunctionNotSupported(String),
    MissingBinding(BindingId),
    UnsupportedStatement(TypedStmtKind),
    UnsupportedExpression(TypedExprKind),
    WrongArgumentCount {
        expected: usize,
        found: usize,
    },
    ExpectedBoolean(Value),
    InvalidMutationTarget,
    IntegerOverflow,
    DivisionByZero,
    UnsupportedComparison(ComparisonOp),
    InvalidArithmeticOperation {
        left: Value,
        operator: ArithmeticOp,
        right: Value,
    },
    InvalidComparisonOperation {
        left: Value,
        operator: ComparisonOp,
        right: Value,
    },
    InvalidUnaryOperation {
        operator: UnaryOp,
        fixity: UnaryFixity,
    },
}
