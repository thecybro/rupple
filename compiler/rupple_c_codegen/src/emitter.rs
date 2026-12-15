//! The textual C emission layer used by the public codegen API.
//!
//! Each `CEmitter` handles exactly one output unit. It writes function bodies
//! and declarations into a buffer while collecting the C system headers needed
//! by that unit. The final [`CEmitter::output`] call prepends those collected
//! headers. The caller supplies one precomputed `FunctionTarget -> C symbol` map
//! so each output unit uses the same names for resolved calls.

use std::collections::HashMap;

use rupple_frontend::{
    ArithmeticOp, AssignOp, ComparisonOp, FunctionId, FunctionImplementation, FunctionParameter,
    FunctionTarget, Type, TypedCrate, TypedExpr, TypedExprKind, TypedFunction, TypedStmt,
    TypedStmtKind, UnaryFixity, UnaryOp, Visibility,
};

use crate::{
    CodegenError, Result,
    utils::{ToCBindingName, ToCType, is_publicly_reachable},
};

/// Selects which part of a checked crate one emitter writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OutputUnit {
    /// One executable crate and its generated C `main` entry point.
    Application,
    /// Every Rupple module in a separately compiled crate, without C `main`.
    Library,
    /// Public Rupple ABI declarations for a separately compiled crate.
    LibraryHeader,
}

/// Emits one C translation unit or one generated public C header.
///
/// `output` accumulates C text. `headers` records system headers lazily as the
/// emitted types and expressions require them. `indent` tracks block nesting.
/// `unit` chooses the module set and wrapper declarations to emit, while
/// `symbols` is the crate-wide resolved function-name table shared across units.
#[derive(Debug)]
pub(crate) struct CEmitter<'a> {
    output: String,
    indent: usize,
    unit: OutputUnit,
    symbols: &'a HashMap<FunctionTarget, String>,
}

impl<'a> CEmitter<'a> {
    /// Start a fresh emitter for one output unit using the crate's symbol table.
    pub(crate) fn new(unit: OutputUnit, symbols: &'a HashMap<FunctionTarget, String>) -> Self {
        Self {
            output: String::new(),
            indent: 0,
            unit,
            symbols,
        }
    }

    /// Finish and return the emitted C translation unit.
    pub(crate) fn output(self) -> String {
        self.output
    }

    /// Validate module references and emit this crate's selected artifact.
    /// Application emission checks the root `main` and creates the C entry point;
    /// library emission writes all crate functions without a C entry point.
    pub(crate) fn emit_crate(&mut self, krate: &TypedCrate) -> Result<()> {
        self.validate_modules(krate)?;

        match self.unit {
            OutputUnit::Application => {
                let root = krate
                    .module(krate.root)
                    .ok_or(CodegenError::InvalidRootModule)?;

                let entry = root
                    .functions
                    .iter()
                    .find(|function| function.name.node == "main")
                    .ok_or(CodegenError::MissingEntryPoint)?;

                if !entry.parameters.is_empty() || entry.return_type != Type::Unit {
                    return Err(CodegenError::UnsupportedEntryPoint);
                }

                self.output.push_str("#include <ruppletype.h>\n\n");
                self.emit_dependency_declarations(krate)?;
                self.emit_functions(krate)?;
                self.emit_c_entry_point(entry.id)?;
            }

            OutputUnit::Library => {
                self.output.push_str("#include <ruppletype.h>\n\n");
                self.emit_dependency_declarations(krate)?;
                self.emit_functions(krate)?;
            }
            OutputUnit::LibraryHeader => {
                self.output.push_str("#include <ruppletype.h>\n\n");
                self.emit_public_api_declarations(krate)?;
            }
        }
        Ok(())
    }

    /// Ensure module IDs index the module table and parent IDs are valid.
    fn validate_modules(&self, krate: &TypedCrate) -> Result<()> {
        for (index, module) in krate.modules.iter().enumerate() {
            if module.id.index() != index {
                return Err(CodegenError::InvalidModuleTable);
            }
            if module.id != krate.root && module.parent.is_some_and(|id| krate.module(id).is_none())
            {
                return Err(CodegenError::InvalidModuleHierarchy);
            }
        }
        if krate.module(krate.root).is_none() {
            return Err(CodegenError::InvalidRootModule);
        }
        Ok(())
    }

    /// Emit prototypes first, then bodies, for the module set selected by this emitter.
    ///
    /// Prototypes precede definitions so calls can target functions that appear
    /// later in source order. Foreign C functions get prototypes but no body here.
    fn emit_functions(&mut self, krate: &TypedCrate) -> Result<()> {
        let functions = krate
            .modules
            .iter()
            .flat_map(|module| module.functions.iter())
            .collect::<Vec<_>>();

        for function in &functions {
            self.emit_function_declaration(function)?;
        }
        if !functions.is_empty() {
            self.output.push('\n');
        }

        for function in functions {
            if matches!(function.implementation, FunctionImplementation::Rupple(_)) {
                self.emit_function(function)?;
                self.output.push('\n');
            }
        }
        Ok(())
    }

    /// Emit extern prototypes for every function exposed by used crate interfaces.
    ///
    /// Applications and library implementations need declarations even though the
    /// dependency implementations are compiled separately. The header is generated
    /// from frontend metadata; no dependency source or C header is reopened here.
    fn emit_dependency_declarations(&mut self, krate: &TypedCrate) -> Result<()> {
        for (dependency_index, dependency) in krate.dependencies.iter().enumerate() {
            for (function_index, function) in dependency.functions().iter().enumerate() {
                self.output.push_str("extern ");
                self.output.push_str(
                    &format!(
                        "{} ", 
                        self.c_type(function.return_type())?
                    )
                );
                let symbol = self
                    .function_name(FunctionTarget::Dependency(
                        rupple_frontend::DependencyFunctionId::new(
                            dependency_index,
                            function_index,
                        ),
                    ))?
                    .to_owned();
                self.output.push_str(
                    &format!("{symbol} (")
                );
                
                if function.parameters().is_empty() {
                    self.output.push_str("void");
                } else {
                    for (index, ty) in function.parameters().iter().enumerate() {
                        if *ty == Type::Unit {
                            return Err(CodegenError::UnsupportedType(Type::Unit));
                        }
                        if index > 0 {
                            self.output.push_str(", ");
                        }
                        self.output.push_str(&format!(
                            "{} rpl_arg_{}",
                            self.c_type(*ty)?,
                            index
                        ));
                    }
                }
                self.output.push_str(");\n");
            }
        }
        if !krate.dependencies.is_empty() {
            self.output.push('\n');
        }
        Ok(())
    }

    /// Emit public Rupple-defined functions from every module into a library header.
    /// The generated declarations use the same resolved symbols as the implementation.
    fn emit_public_api_declarations(&mut self, krate: &TypedCrate) -> Result<()> {
        for module in krate
            .modules
            .iter()
            .filter(|module| is_publicly_reachable(krate, module.id).unwrap_or(false))
        {
            for function in module
                .functions
                .iter()
                .filter(|function| function.visibility == Visibility::Public)
            {
                self.emit_function_declaration(function)?;
            }
        }
        Ok(())
    }

    /// Emit a C prototype using the resolved symbol and typed parameter list.
    fn emit_function_declaration(&mut self, function: &TypedFunction) -> Result<()> {
        let return_type = self.c_type(function.return_type)?;

        let name = self
            .function_name(FunctionTarget::Local(function.id))?
            .to_owned();

        // If the user had used extern C, that means they are going to
        // supply C function(s) externally, so we mark C in our generated 
        // C as well, to indicate
        if matches!(
            function.implementation,
            FunctionImplementation::ExternalC { .. }
        ) {
            self.output.push_str("extern ");
        }

        self.output.push_str(
            &format!("{return_type} {name} ("));

        self.emit_parameters(&function.parameters)?;
        self.output.push_str(");\n");

        Ok(())
    }

    /// Emit C parameter types and binding-derived names; C uses `void` for no parameters.
    fn emit_parameters(&mut self, parameters: &[FunctionParameter]) -> Result<()> {
        if parameters.is_empty() {
            self.output.push_str("void");
            return Ok(());
        }

        for (index, parameter) in parameters.iter().enumerate() {
            if index > 0 {
                self.output.push_str(", ");
            }
            if parameter.ty == Type::Unit {
                return Err(CodegenError::UnsupportedType(Type::Unit));
            }

            let ty = self.c_type(parameter.ty)?;
            self.output
                .push_str(&format!("{} {}", ty, parameter.binding.to_c_name()));
        }

        Ok(())
    }

    /// Emit a Rupple function definition. External declarations intentionally have no body.
    fn emit_function(&mut self, function: &TypedFunction) -> Result<()> {
        let FunctionImplementation::Rupple(body) = &function.implementation else {
            return Ok(());
        };

        let return_type = self.c_type(function.return_type)?;

        self.output.push_str(&format!("{return_type} "));

        let function_name = self
            .function_name(FunctionTarget::Local(function.id))?
            .to_owned();

        self.output.push_str(&format!("{function_name}("));

        self.emit_parameters(&function.parameters)?;
        self.output.push_str(") {\n");

        self.indent += 1;
        for statement in body.iter() {
            self.emit_statement(statement)?;
        }
        self.indent -= 1;
        self.emit_line("}");

        Ok(())
    }

    /// Emit the host C `main` wrapper that invokes Rupple's root `main` and returns success.
    fn emit_c_entry_point(&mut self, entry_id: FunctionId) -> Result<()> {
        let entry_name = self
            .function_name(FunctionTarget::Local(entry_id))?
            .to_owned();

        self.output.push_str("int main(void) {\n    ");
        self.output.push_str(&entry_name);
        self.output.push_str("();\n    return 0;\n}\n");
        Ok(())
    }

    /// Lower one typed statement. Bindings are already resolved, so C names come from IDs.
    fn emit_statement(&mut self, statement: &TypedStmt) -> Result<()> {
        match &statement.kind {
            TypedStmtKind::Let {
                binding,
                ty,
                expression,
                ..
            } => {
                if *ty == Type::Unit {
                    return Err(CodegenError::UnsupportedType(Type::Unit));
                }
                let c_ty = self.c_type(*ty)?;
                self.emit_indent();

                self.output
                    .push_str(&format!("{} {} = ", c_ty, binding.to_c_name(),));

                self.emit_expression(expression)?;
                self.output.push_str(";\n");
            }
            TypedStmtKind::Assign {
                binding,
                operator,
                expression,
                ..
            } => {
                self.emit_indent();
                self.output.push_str(&format!("{} ", binding.to_c_name()));
                self.output.push_str(match operator {
                    AssignOp::Assign => "=",
                    AssignOp::AddAssign => "+=",
                    AssignOp::SubtractAssign => "-=",
                });

                self.output.push(' ');
                self.emit_expression(expression)?;
                self.output.push_str(";\n");
            }
            TypedStmtKind::If { condition, body } => {
                self.emit_control_flow("if", condition, body)?;
            }
            TypedStmtKind::While { condition, body } => {
                self.emit_control_flow("while", condition, body)?;
            }
            TypedStmtKind::Return(expression) => self.emit_return(expression)?,
            TypedStmtKind::Expression(expression) => {
                if !matches!(&expression.kind, TypedExprKind::Unit) {
                    self.emit_indent();
                    self.emit_expression(expression)?;
                    self.output.push_str(";\n");
                }
            }
            _ => return Err(CodegenError::UnsupportedStatement),
        }
        Ok(())
    }

    /// Emit an `if` or `while` statement and recursively emit its body.
    fn emit_control_flow(
        &mut self,
        keyword: &str,
        condition: &TypedExpr,
        body: &[TypedStmt],
    ) -> Result<()> {
        self.emit_indent();

        self.output.push_str(&format!("{keyword} ("));

        self.emit_expression(condition)?;
        self.output.push_str(") {\n");

        self.indent += 1;
        for statement in body {
            self.emit_statement(statement)?;
        }
        self.indent -= 1;
        self.emit_line("}");

        Ok(())
    }

    /// Emit a typed return, distinguishing unit returns from value returns.
    fn emit_return(&mut self, expression: &TypedExpr) -> Result<()> {
        if expression.ty == Type::Unit {
            if !matches!(&expression.kind, TypedExprKind::Unit) {
                self.emit_indent();
                self.emit_expression(expression)?;
                self.output.push_str(";\n");
            }
            self.emit_line("return;");
        } else {
            self.emit_indent();
            self.output.push_str("return ");
            self.emit_expression(expression)?;
            self.output.push_str(";\n");
        }
        Ok(())
    }

    /// Lower one typed expression, following resolved function and binding identities.
    fn emit_expression(&mut self, expression: &TypedExpr) -> Result<()> {
        match &expression.kind {
            TypedExprKind::Unit => return Err(CodegenError::UnsupportedExpression),
            TypedExprKind::Integer(value) => self.output.push_str(&value.to_string()),
            TypedExprKind::Boolean(value) => {
                self.output.push_str(if *value { "1" } else { "0" });
            }
            TypedExprKind::Identifier { binding, .. } => {
                self.output.push_str(&binding.to_c_name());
            }
            TypedExprKind::FunctionCall {
                function,
                arguments,
                ..
            } => {
                let function_name = self.function_name(*function)?.to_owned();
                self.output.push_str(&format!("{function_name}("));

                for (index, argument) in arguments.iter().enumerate() {
                    if index > 0 {
                        self.output.push_str(", ");
                    }
                    self.emit_expression(argument)?;
                }
                self.output.push(')');
            }
            TypedExprKind::Arithmetic {
                left,
                operator,
                right,
            } => {
                let operator = match operator {
                    ArithmeticOp::Add => "+",
                    ArithmeticOp::Subtract => "-",
                    ArithmeticOp::Multiply => "*",
                    ArithmeticOp::Divide => "/",
                    ArithmeticOp::LogicalAnd => "&&",
                    ArithmeticOp::LogicalOr => "||",
                    _ => return Err(CodegenError::UnsupportedArithmeticOperator),
                };
                self.emit_binary_expression(left, operator, right)?;
            }
            TypedExprKind::Comparison {
                left,
                operator,
                right,
            } => {
                let operator = match operator {
                    ComparisonOp::IsEqualTo => "==",
                    ComparisonOp::IsNotEqualTo => "!=",
                    ComparisonOp::IsGreaterThan => ">",
                    ComparisonOp::IsLessThan => "<",
                    ComparisonOp::IsGreaterOrEqualTo => ">=",
                    ComparisonOp::IsLessOrEqualTo => "<=",
                    _ => return Err(CodegenError::UnsupportedComparisonOperator),
                };
                self.emit_binary_expression(left, operator, right)?;
            }
            TypedExprKind::Unary {
                operator,
                operand,
                fixity,
            } => {
                let operator = match operator {
                    UnaryOp::Not => "!",
                    UnaryOp::Plus => "+",
                    UnaryOp::Minus => "-",
                    UnaryOp::Increment => "++",
                    UnaryOp::Decrement => "--",
                    _ => return Err(CodegenError::UnsupportedUnaryOperator),
                };
                self.output.push('(');
                if *fixity == UnaryFixity::Prefix {
                    self.output.push_str(operator);
                    self.emit_expression(operand)?;
                } else {
                    self.emit_expression(operand)?;
                    self.output.push_str(operator);
                }
                self.output.push(')');
            }
            _ => return Err(CodegenError::UnsupportedExpression),
        }
        Ok(())
    }

    /// Parenthesize a binary C expression to preserve the typed AST's grouping.
    fn emit_binary_expression(
        &mut self,
        left: &TypedExpr,
        operator: &str,
        right: &TypedExpr,
    ) -> Result<()> {
        self.output.push('(');
        self.emit_expression(left)?;

        self.output.push_str(&format!(" {operator} "));

        self.emit_expression(right)?;
        self.output.push(')');

        Ok(())
    }

    /// Convert a supported Rupple type to its Rupple C ABI spelling.
    fn c_type(&self, ty: Type) -> Result<&'static str> {
        ty.to_c_type().ok_or(CodegenError::UnsupportedType(ty))
    }

    /// Look up the precomputed C symbol for a typed function reference.
    fn function_name(&self, target: FunctionTarget) -> Result<&str> {
        self.symbols
            .get(&target)
            .map(String::as_str)
            .ok_or_else(|| match target {
                FunctionTarget::Local(id) => CodegenError::UnknownFunction(id),
                FunctionTarget::Dependency(id) => CodegenError::MissingDependencyLinkage(id),
            })
    }

    /// Write the current indentation level to the output buffer.
    fn emit_indent(&mut self) {
        for _ in 0..self.indent {
            self.output.push_str("    ");
        }
    }

    /// Write one indented line and its trailing newline.
    fn emit_line(&mut self, text: &str) {
        self.emit_indent();
        self.output.push_str(&format!("{text}\n"));
    }
}
