//! The textual C emission layer used by the public codegen API.
//!
//! Each `CEmitter` handles exactly one output unit. It writes function bodies
//! and declarations into a buffer while collecting the C system headers needed
//! by that unit. The final [`CEmitter::output`] call prepends those collected
//! headers. The caller supplies one precomputed `FunctionId -> C symbol` map so
//! every emitted file uses identical names for the same typed function.

use std::collections::{HashMap, HashSet};

use rupple_frontend::{
    ArithmeticOp, AssignOp, ComparisonOp, FunctionId, FunctionImplementation, FunctionParameter,
    ModuleId, Type, TypedCrate, TypedExpr, TypedExprKind, TypedFunction, TypedModule, TypedStmt,
    TypedStmtKind, UnaryFixity, UnaryOp, Visibility,
};

use crate::{
    CodegenError, Result,
    utils::{ToCBindingName, ToCFunctionName, ToCType},
};

/// Selects which part of a checked crate one emitter writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OutputUnit {
    /// User modules and the generated C `main` entry point.
    Application,
    /// Rupple-authored functions belonging to the `std` module tree.
    StandardLibrary,
    /// C prototypes for public Rupple functions in the `std` module tree.
    StandardHeader,
}

/// Emits one C translation unit (or the generated public std header).
///
/// `output` accumulates C text. `headers` records system headers lazily as the
/// emitted types and expressions require them. `indent` tracks block nesting.
/// `unit` chooses the module set and wrapper declarations to emit, while
/// `symbols` is the crate-wide resolved function-name table shared across units.
#[derive(Debug)]
pub(crate) struct CEmitter<'a> {
    output: String,
    headers: Vec<&'static str>,
    indent: usize,
    unit: OutputUnit,
    symbols: &'a HashMap<FunctionId, String>,
}

impl<'a> CEmitter<'a> {
    /// Start a fresh emitter for one output unit using the crate's symbol table.
    pub(crate) fn new(unit: OutputUnit, symbols: &'a HashMap<FunctionId, String>) -> Self {
        Self {
            output: String::new(),
            headers: Vec::new(),
            indent: 0,
            unit,
            symbols,
        }
    }

    /// Finish the output by prepending system headers collected during emission.
    pub(crate) fn output(mut self) -> String {
        self.merge_headers_to_output();
        self.output
    }

    /// Validate module references and emit the portion selected by `self.unit`.
    ///
    /// Application emission checks the root `main`, emits non-std functions, and
    /// creates the C entry-point wrapper. Std emission writes std implementations
    /// plus foreign-runtime includes. Header emission writes only public std
    /// prototypes. No path performs type checking; the input is already typed.
    pub(crate) fn emit_crate(&mut self, krate: &TypedCrate) -> Result<()> {
        self.validate_modules(krate)?;

        let has_std = krate
            .modules
            .iter()
            .any(|module| is_standard_module(krate, module.id));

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

                if has_std {
                    self.output.push_str("#include \"rupple_std.h\"\n\n");
                }
                self.emit_functions(krate)?;
                self.emit_c_entry_point(entry.id)?;
            }
            OutputUnit::StandardLibrary => {
                self.output.push_str("#include \"rupple_std.h\"\n");

                // Foreign declarations are emitted from checked signatures. The
                // runtime archive is linked by the driver and needs no generated header.
                self.output.push('\n');
                self.emit_functions(krate)?;
            }
            OutputUnit::StandardHeader => {
                self.output
                    .push_str("#ifndef RUPPLE_STD_H\n#define RUPPLE_STD_H\n\n");

                self.emit_standard_api_declarations(krate)?;
                self.output.push_str("\n#endif /* RUPPLE_STD_H */\n");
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
        let standard_modules = self.unit == OutputUnit::StandardLibrary;

        let functions = krate
            .modules
            .iter()
            .filter(|module| is_standard_module(krate, module.id) == standard_modules)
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

    /// Emit only public Rupple-defined std functions into `rupple_std.h`.
    /// External C declarations are private implementation details, not Rupple API.
    fn emit_standard_api_declarations(&mut self, krate: &TypedCrate) -> Result<()> {
        for module in krate
            .modules
            .iter()
            .filter(|module| is_standard_module(krate, module.id))
        {
            for function in module.functions.iter().filter(|function| {
                function.visibility == Visibility::Public
                    && matches!(function.implementation, FunctionImplementation::Rupple(_))
            }) {
                self.emit_function_declaration(function)?;
            }
        }
        Ok(())
    }

    /// Emit a C prototype using the resolved symbol and typed parameter list.
    fn emit_function_declaration(&mut self, function: &TypedFunction) -> Result<()> {
        let return_type = self.c_type(function.return_type)?;

        let name = self.function_name(function.id)?.to_owned();

        if matches!(
            function.implementation,
            FunctionImplementation::ExternalC { .. }
        ) {
            self.output.push_str("extern ");
        }

        self.output.push_str(&format!("{return_type} {name} ("));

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

        let function_name = self.function_name(function.id)?.to_owned();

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
        let entry_name = self.function_name(entry_id)?.to_owned();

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
                self.emit_c_header("stdbool");
                self.output.push_str(if *value { "true" } else { "false" });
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

    /// Convert a supported Rupple type to C and register any required system header.
    fn c_type(&mut self, ty: Type) -> Result<&'static str> {
        match ty {
            Type::Int => self.emit_c_header("stdint"),
            Type::Bool => self.emit_c_header("stdbool"),
            Type::Unit => {}
            _ => return Err(CodegenError::UnsupportedType(ty)),
        }
        ty.to_c_type().ok_or(CodegenError::UnsupportedType(ty))
    }

    /// Look up the precomputed C symbol for a typed function reference.
    fn function_name(&self, id: FunctionId) -> Result<&str> {
        self.symbols
            .get(&id)
            .map(String::as_str)
            .ok_or(CodegenError::UnknownFunction(id))
    }

    /// Record a C standard header once; it is emitted when this unit is finalized.
    fn emit_c_header(&mut self, header: &'static str) {
        if !self.headers.contains(&header) {
            self.headers.push(header);
        }
    }

    /// Prepend the collected system includes without disturbing generated body order.
    fn merge_headers_to_output(&mut self) {
        if self.headers.is_empty() {
            return;
        }
        let mut headers = String::new();
        for header in &self.headers {
            headers.push_str(&format!("#include<{header}.h>\n"));
        }
        headers.push('\n');
        self.output.insert_str(0, &headers);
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

/// Assign every function one C symbol before any output is emitted.
///
/// User functions use ID-based names. Public Rupple functions under the root
/// `std` module use a stable symbol derived from their logical module path.
/// External C declarations preserve their explicitly specified ABI symbol. A
/// duplicate is rejected here, before it can produce conflicting C declarations.
pub(crate) fn generate_symbols(krate: &TypedCrate) -> Result<HashMap<FunctionId, String>> {
    let mut symbols = HashMap::new();
    let mut unique_symbols = HashSet::new();

    for module in krate.modules.iter() {
        for function in module.functions.iter() {
            let symbol = match &function.implementation {
                FunctionImplementation::ExternalC { symbol } => symbol.clone(),
                FunctionImplementation::Rupple(_)
                    // If it's a standard module written in Rupple; use the standard symbol for it
                    if is_standard_module(krate, module.id)
                        && function.visibility == Visibility::Public =>
                {
                    standard_symbol(krate, module, function)
                        .ok_or(CodegenError::InvalidModuleHierarchy)?
                }
                // It is normal user code written in rupple; so derive names from the respective ids
                FunctionImplementation::Rupple(_) => function.id.to_c_name(),
            };
            // In the unique_symbols hashset, check if we have the symbol generated
            // which is already present in the `unique_symbols`
            if !unique_symbols.insert(symbol.clone()) {
                return Err(CodegenError::DuplicateSymbol(symbol));
            }
            // Insert the symbol in the symbols HashMap
            symbols.insert(function.id, symbol);
        }
    }
    Ok(symbols)
}

/// Return whether a module is the root's `std` module or one of its descendants.
/// The decision follows module ancestry, not source file names or directory paths.
pub(crate) fn is_standard_module(krate: &TypedCrate, module_id: ModuleId) -> bool {
    let mut current = module_id;
    loop {
        // Get the module first; if we didn't get any, it's simply no std module
        let Some(module) = krate.module(current) else {
            return false;
        };
        // If it's the root of the typed crate
        if current == krate.root {
            return false;
        }
        if module.parent == Some(krate.root) {
            return module.name.as_ref().is_some_and(|name| name.node == "std");
        }
        let Some(parent) = module.parent else {
            return false;
        };
        current = parent;
    }
}

/// Encode the public std function's logical path into a stable C identifier.
///
/// Each UTF-8 path segment is length-prefixed and hex-encoded, preventing
/// ambiguous concatenations and avoiding assumptions about C identifier-safe
/// characters. File paths and module/function numeric IDs are deliberately not
/// part of this public symbol.
fn standard_symbol(
    krate: &TypedCrate,
    module: &TypedModule,
    function: &TypedFunction,
) -> Option<String> {
    // Get the name of the function first
    let mut segments = vec![function.name.node.as_str()];

    let mut current = module;
    // Keep pushing into segments until we reach the root of the project
    while current.id != krate.root {
        segments.push(&current.name.as_ref()?.node);
        // This module is done; get its parent module now
        current = krate.module(current.parent?)?;
    }
    // Till now; the vector includes [func_name, parent1_name, root_parent_name];
    // We do .reverse() to make it [root_parent_name, parent1_name, func_name];
    //
    // Because name should start from the root and goto the last child;
    // not the otherway around
    segments.reverse();

    let mut symbol = String::from("rpl_v1");
    for segment in segments {
        symbol.push_str(&format!("_{segment}_"));

        for byte in segment.as_bytes() {
            // Adds the 2 digit hex of the u8(byte) segment
            symbol.push_str(&format!("{byte:02x}"));
        }
    }
    Some(symbol)
}

/// Report whether std contains an external C declaration requiring the hosted runtime.
pub(crate) fn has_external_c_functions_in_std(krate: &TypedCrate) -> bool {
    krate.modules.iter().any(|module| {
        is_standard_module(krate, module.id)
            && module.functions.iter().any(|function| {
                matches!(
                    function.implementation,
                    FunctionImplementation::ExternalC { .. }
                )
            })
    })
}
