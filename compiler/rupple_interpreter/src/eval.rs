use std::collections::HashMap;

use rupple_frontend::{
    ArithmeticOp, AssignOp, BindingId, ComparisonOp, FunctionId, FunctionImplementation,
    FunctionTarget, TypedCrate, TypedExpr, TypedExprKind, TypedStmt, TypedStmtKind, UnaryFixity,
    UnaryOp,
};

use super::{EnvId, Environment, EvalError, Flow, Interpreter, Result, Value};

impl Default for Interpreter {
    fn default() -> Self {
        Self::new()
    }
}

impl Interpreter {
    pub fn new() -> Self {
        let global = EnvId(0);
        Self {
            environments: vec![Environment::new(None)],
            globals: global,
            current: global,
            functions: HashMap::new(),
        }
    }

    /// Install the checked crate's functions and execute its root `main`.
    ///
    /// The checker has already resolved calls and local references to IDs, so
    /// runtime evaluation uses those IDs directly rather than repeating name
    /// resolution or type checking.
    pub fn evaluate(&mut self, krate: &TypedCrate) -> Result<Value> {
        self.functions.clear();
        self.environments.truncate(1);
        self.current = self.globals;
        self.environments[0].values.clear();

        for module in krate.modules.iter() {
            for function in module.functions.iter() {
                self.functions.insert(function.id, function.clone());
            }
        }

        let root = krate
            .module(krate.root)
            .ok_or(EvalError::MissingEntryPoint)?;
        let main = root
            .functions
            .iter()
            .find(|function| function.name.node == "main")
            .ok_or(EvalError::MissingEntryPoint)?;

        if !main.parameters.is_empty() {
            return Err(EvalError::EntryPointTakesArguments(main.parameters.len()));
        }

        let result = self.call_function(main.id, &[])?;
        println!("[interpreter] main() returned {result}");
        Ok(result)
    }

    /// Read a binding by its checker-assigned identity.
    pub fn get_binding(&self, binding: BindingId) -> Result<&Value> {
        self.get(binding)
    }

    fn create_env(&mut self, parent: Option<EnvId>) -> EnvId {
        let id = EnvId(self.environments.len());
        self.environments.push(Environment::new(parent));
        id
    }

    fn define(&mut self, binding: BindingId, name: &str, value: Value) {
        self.environments[self.current.0]
            .values
            .insert(binding, value.clone());
        println!("[interpreter] stored {name} ({binding:?}) = {value}");
    }

    fn get(&self, binding: BindingId) -> Result<&Value> {
        let mut current = Some(self.current);
        while let Some(id) = current {
            let environment = &self.environments[id.0];
            if let Some(value) = environment.values.get(&binding) {
                return Ok(value);
            }
            current = environment.parent;
        }
        Err(EvalError::MissingBinding(binding))
    }

    fn assign(&mut self, binding: BindingId, name: &str, value: Value) -> Result<()> {
        let mut current = Some(self.current);
        while let Some(id) = current {
            let environment = &mut self.environments[id.0];
            if let Some(stored) = environment.values.get_mut(&binding) {
                *stored = value.clone();
                println!("[interpreter] updated {name} ({binding:?}) = {value}");
                return Ok(());
            }
            current = environment.parent;
        }
        Err(EvalError::MissingBinding(binding))
    }

    fn eval_block(&mut self, body: &[TypedStmt], new_scope: bool) -> Result<Flow> {
        let previous = self.current;
        if new_scope {
            self.current = self.create_env(Some(previous));
        }

        let result = (|| {
            for statement in body {
                match self.eval_stmt(statement)? {
                    Flow::Continue => {}
                    returned @ Flow::Return(_) => return Ok(returned),
                }
            }
            Ok(Flow::Continue)
        })();

        self.current = previous;
        result
    }

    fn eval_stmt(&mut self, statement: &TypedStmt) -> Result<Flow> {
        match &statement.kind {
            TypedStmtKind::Let {
                binding,
                identifier,
                expression,
                ..
            } => {
                let value = self.eval_expression(expression)?;
                self.define(*binding, &identifier.node, value);
                Ok(Flow::Continue)
            }
            TypedStmtKind::Assign {
                binding,
                identifier,
                operator,
                expression,
            } => {
                let value = match operator {
                    AssignOp::Assign => self.eval_expression(expression)?,
                    AssignOp::AddAssign | AssignOp::SubtractAssign => {
                        let left = self.get(*binding)?.clone();
                        let right = self.eval_expression(expression)?;
                        let op = if *operator == AssignOp::AddAssign {
                            ArithmeticOp::Add
                        } else {
                            ArithmeticOp::Subtract
                        };
                        self.eval_arithmetic_values(left, op, right)?
                    }
                };
                self.assign(*binding, &identifier.node, value)?;
                Ok(Flow::Continue)
            }
            TypedStmtKind::If { condition, body } => {
                if self.eval_expression(condition)?.as_bool()? {
                    self.eval_block(body, true)
                } else {
                    Ok(Flow::Continue)
                }
            }
            TypedStmtKind::While { condition, body } => {
                while self.eval_expression(condition)?.as_bool()? {
                    match self.eval_block(body, true)? {
                        Flow::Continue => {}
                        returned @ Flow::Return(_) => return Ok(returned),
                    }
                }
                Ok(Flow::Continue)
            }
            TypedStmtKind::Return(expression) => {
                Ok(Flow::Return(self.eval_expression(expression)?))
            }
            TypedStmtKind::Expression(expression) => {
                self.eval_expression(expression)?;
                Ok(Flow::Continue)
            }
            _ => Err(EvalError::UnsupportedStatement(statement.kind.clone())),
        }
    }

    fn call_function(&mut self, id: FunctionId, arguments: &[TypedExpr]) -> Result<Value> {
        let function = self
            .functions
            .get(&id)
            .cloned()
            .ok_or(EvalError::UnknownFunction(id))?;
        if arguments.len() != function.parameters.len() {
            return Err(EvalError::WrongArgumentCount {
                expected: function.parameters.len(),
                found: arguments.len(),
            });
        }

        // Evaluate arguments in the caller's environment before switching to
        // the callee frame, then bind each value to its resolved parameter ID.
        let values = arguments
            .iter()
            .map(|argument| self.eval_expression(argument))
            .collect::<Result<Vec<_>>>()?;

        let caller = self.current;
        let call_env = self.create_env(Some(self.globals));
        self.current = call_env;
        for (parameter, value) in function.parameters.iter().zip(values) {
            self.define(parameter.binding, &parameter.name.node, value);
        }

        let result = match &function.implementation {
            FunctionImplementation::Rupple(body) => self.eval_block(body, false),
            FunctionImplementation::ExternalC { symbol } => {
                Err(EvalError::ExternalFunctionNotSupported(symbol.clone()))
            }
        };
        self.current = caller;
        match result? {
            Flow::Return(value) => Ok(value),
            Flow::Continue => Ok(Value::Unit),
        }
    }

    fn eval_expression(&mut self, expression: &TypedExpr) -> Result<Value> {
        match &expression.kind {
            TypedExprKind::Unit => Ok(Value::Unit),
            TypedExprKind::Integer(value) => Ok(Value::Integer(*value)),
            TypedExprKind::Boolean(value) => Ok(Value::Boolean(*value)),
            TypedExprKind::Identifier { binding, .. } => Ok(self.get(*binding)?.clone()),
            TypedExprKind::Arithmetic {
                left,
                operator,
                right,
            } => {
                let left = self.eval_expression(left)?;
                if *operator == ArithmeticOp::LogicalAnd && !left.as_bool()? {
                    return Ok(Value::Boolean(false));
                }
                if *operator == ArithmeticOp::LogicalOr && left.as_bool()? {
                    return Ok(Value::Boolean(true));
                }
                let right = self.eval_expression(right)?;
                self.eval_arithmetic_values(left, *operator, right)
            }
            TypedExprKind::Comparison {
                left,
                operator,
                right,
            } => {
                let left = self.eval_expression(left)?;
                let right = self.eval_expression(right)?;
                self.eval_comparison_values(left, *operator, right)
            }
            TypedExprKind::Unary {
                operator,
                operand,
                fixity,
            } => self.eval_unary(*operator, operand, *fixity),
            TypedExprKind::FunctionCall {
                function,
                path,
                arguments,
            } => match function {
                FunctionTarget::Local(id) => self.call_function(*id, arguments),
                FunctionTarget::Dependency(_) => Err(EvalError::ExternalFunctionNotSupported(
                    path.iter()
                        .map(|segment| segment.node.as_str())
                        .collect::<Vec<_>>()
                        .join("::"),
                )),
            },
            _ => Err(EvalError::UnsupportedExpression(expression.kind.clone())),
        }
    }

    fn eval_arithmetic_values(
        &self,
        left: Value,
        operator: ArithmeticOp,
        right: Value,
    ) -> Result<Value> {
        match (left, operator, right) {
            (Value::Integer(a), ArithmeticOp::Add, Value::Integer(b)) => a
                .checked_add(b)
                .map(Value::Integer)
                .ok_or(EvalError::IntegerOverflow),
            (Value::Integer(a), ArithmeticOp::Subtract, Value::Integer(b)) => a
                .checked_sub(b)
                .map(Value::Integer)
                .ok_or(EvalError::IntegerOverflow),
            (Value::Integer(a), ArithmeticOp::Multiply, Value::Integer(b)) => a
                .checked_mul(b)
                .map(Value::Integer)
                .ok_or(EvalError::IntegerOverflow),
            (Value::Integer(_), ArithmeticOp::Divide, Value::Integer(0)) => {
                Err(EvalError::DivisionByZero)
            }
            (Value::Integer(a), ArithmeticOp::Divide, Value::Integer(b)) => a
                .checked_div(b)
                .map(Value::Integer)
                .ok_or(EvalError::IntegerOverflow),
            (Value::Boolean(a), ArithmeticOp::LogicalAnd, Value::Boolean(b)) => {
                Ok(Value::Boolean(a && b))
            }
            (Value::Boolean(a), ArithmeticOp::LogicalOr, Value::Boolean(b)) => {
                Ok(Value::Boolean(a || b))
            }
            (left, operator, right) => Err(EvalError::InvalidArithmeticOperation {
                left,
                operator,
                right,
            }),
        }
    }

    fn eval_comparison_values(
        &self,
        left: Value,
        operator: ComparisonOp,
        right: Value,
    ) -> Result<Value> {
        let result = match (left, right) {
            (Value::Integer(a), Value::Integer(b)) => match operator {
                ComparisonOp::IsEqualTo => a == b,
                ComparisonOp::IsNotEqualTo => a != b,
                ComparisonOp::IsGreaterThan => a > b,
                ComparisonOp::IsLessThan => a < b,
                ComparisonOp::IsGreaterOrEqualTo => a >= b,
                ComparisonOp::IsLessOrEqualTo => a <= b,
                _ => return Err(EvalError::UnsupportedComparison(operator)),
            },
            (Value::Boolean(a), Value::Boolean(b)) => match operator {
                ComparisonOp::IsEqualTo => a == b,
                ComparisonOp::IsNotEqualTo => a != b,
                _ => return Err(EvalError::UnsupportedComparison(operator)),
            },
            (left, right) => {
                return Err(EvalError::InvalidComparisonOperation {
                    left,
                    operator,
                    right,
                });
            }
        };
        Ok(Value::Boolean(result))
    }

    fn eval_unary(
        &mut self,
        operator: UnaryOp,
        operand: &TypedExpr,
        fixity: UnaryFixity,
    ) -> Result<Value> {
        let value = self.eval_expression(operand)?;
        match (operator, fixity, value) {
            (UnaryOp::Plus, UnaryFixity::Prefix, Value::Integer(value)) => {
                Ok(Value::Integer(value))
            }
            (UnaryOp::Minus, UnaryFixity::Prefix, Value::Integer(value)) => value
                .checked_neg()
                .map(Value::Integer)
                .ok_or(EvalError::IntegerOverflow),
            (UnaryOp::Not, UnaryFixity::Prefix, Value::Boolean(value)) => {
                Ok(Value::Boolean(!value))
            }
            (
                UnaryOp::Increment | UnaryOp::Decrement,
                UnaryFixity::Postfix,
                Value::Integer(old),
            ) => {
                let TypedExprKind::Identifier { binding, name } = &operand.kind else {
                    return Err(EvalError::InvalidMutationTarget);
                };
                let new = if operator == UnaryOp::Increment {
                    old.checked_add(1)
                } else {
                    old.checked_sub(1)
                }
                .ok_or(EvalError::IntegerOverflow)?;
                self.assign(*binding, name, Value::Integer(new))?;
                Ok(Value::Integer(old))
            }
            _ => Err(EvalError::InvalidUnaryOperation { operator, fixity }),
        }
    }
}

impl Value {
    fn as_bool(&self) -> Result<bool> {
        match self {
            Value::Boolean(value) => Ok(*value),
            other => Err(EvalError::ExpectedBoolean(other.clone())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Interpreter;
    use rupple_frontend::{
        DiagCtx, LoadedSource, SourceLoadError, SourceLoadErrorKind, SourceProvider, checked_crate,
    };
    use std::path::{Path, PathBuf};

    struct MemorySource {
        path: PathBuf,
        text: String,
    }

    impl SourceProvider for MemorySource {
        fn load(
            &mut self,
            requested_path: &Path,
        ) -> std::result::Result<LoadedSource, SourceLoadError> {
            if requested_path != self.path {
                return Err(SourceLoadError {
                    kind: SourceLoadErrorKind::NotFound,
                    message: format!("no in-memory source for {}", requested_path.display()),
                });
            }
            Ok(LoadedSource {
                path: self.path.clone(),
                text: self.text.clone(),
            })
        }
    }

    fn run(source: &str) -> Result<Value> {
        let path = PathBuf::from("main.rpl");
        let mut provider = MemorySource {
            path: path.clone(),
            text: source.to_string(),
        };
        let mut diag_ctx = DiagCtx::new();
        let checked = checked_crate(&path, &mut provider, &mut diag_ctx)
            .expect("test input should pass through loader, parser and checker");
        Interpreter::new().evaluate(&checked)
    }

    #[test]
    fn evaluates_checked_crate_and_returns_entry_point_result() {
        let result = run("fn main() -> int {\n\
                 let mut first = 1;\n\
                 let second = 1 + 2;\n\
                 first += second;\n\
                 if first > 3 { first++; }\n\
                 return first * 2;\n\
             }")
        .expect("checked main should evaluate");
        assert_eq!(result, Value::Integer(10));
    }

    #[test]
    fn executes_a_resolved_function_call() {
        let result = run("fn main() -> int { return add(2, 3); }\n\
             fn add(a: int, b: int) -> int { return a + b; }")
        .expect("resolved call should evaluate");
        assert_eq!(result, Value::Integer(5));
    }

    #[test]
    fn reports_runtime_division_by_zero_instead_of_panicking() {
        let path = PathBuf::from("main.rpl");
        let mut provider = MemorySource {
            path: path.clone(),
            text: "fn main() -> int { return 1 / 0; }".to_string(),
        };
        let mut diag_ctx = DiagCtx::new();
        let checked = checked_crate(&path, &mut provider, &mut diag_ctx)
            .expect("division by zero is a runtime error, not a type error");
        assert_eq!(
            Interpreter::new().evaluate(&checked),
            Err(EvalError::DivisionByZero)
        );
    }
}
