//! The [`CEmitter`] takes a TypedCrate and respective modules, statements, expressions
//! etc and creates a C code from them
//! 
//! Note that the function, variable, parameter/argument names are all mangled based on their
//! respective ids
//! 
//! For example a function would get the name involving the parent modules id, and its id from
//! inside that module
//! And a binding (variable, argument/parameter) would get names involving the parent modules id,
//! its id from inside that module and the binding id of that specific variable, argument/parameter

use rupple_frontend::{
    ArithmeticOp, AssignOp, ComparisonOp, FunctionId, Type, TypedCrate, TypedExpr, TypedExprKind,
    TypedFunction, TypedStmt, TypedStmtKind, FunctionParameter, UnaryFixity, UnaryOp,
};

use crate::{
    CodegenError, Result,
    utils::{ToCBindingName, ToCFunctionName, ToCType},
};

#[derive(Debug, Default)]
pub(crate) struct CEmitter {
    /// Headers actually needed by emitted C, kept in deterministic first-use order.
    headers: Vec<&'static str>,
    /// Where whole output actually goes
    output: String,
    /// Track of indentations for formatting;
    /// This is required to keep the code readable and wont having this
    /// wont cause any error/bugs
    indent: usize,
}

impl CEmitter {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    pub(crate) fn output(self) -> String {
        self.output
    }

    /// This returns an owned iterator of headers which the consumer
    /// can inspect to know which link commands to run
    pub fn headers(&self) -> Box<[String]> {
        let headers = self.headers
            .iter()
            .map(|header| header.to_string())
            .collect::<Vec<String>>();

        headers.into_boxed_slice()
    }

    /// Entry point method on the [`CEmitter`] to generate C code from the [`TypedCrate`]
    pub(crate) fn emit_crate(&mut self, krate: &TypedCrate) -> Result<()> {
        // Check if the modules are in right order;
        // meaning module with index `x` is actually at index `x` or not
        for (index, module) in krate.modules.iter().enumerate() {
            if module.id.index() != index {
                return Err(CodegenError::InvalidModuleTable);
            }
        }

        // Get the root module (typically `main.rpl` file)
        // Note that the root module can have any name; 
        // having `main` is not mandatory
        let root = krate
            .module(krate.root)
            .ok_or(CodegenError::InvalidRootModule)?;

        // The `main()` function from the root module.
        // The entry `main` function is compulsary tho
        let entry = root
            .functions
            .iter()
            .find(|function| function.name.node == "main")
            .ok_or(CodegenError::MissingEntryPoint)?;

        // For now; we are not supporting the main function to have any arguments
        // so we throw error if there is any
        if !entry.parameters.is_empty() || entry.return_type != Type::Unit {
            return Err(CodegenError::UnsupportedEntryPoint);
        }

        // C needs declarations before calls to functions defined later in this file.
        for module in krate.modules.iter() {
            for function in module.functions.iter() {
                self.emit_function_declaration(function)?;
            }
        }
        self.output.push('\n');

        for module in krate.modules.iter() {
            for function in module.functions.iter() {
                self.emit_function(function)?;
                self.output.push('\n');
            }
        }

        // Now finally we can emit the entry point main function
        self.emit_c_entry_point(entry.id);

        // Now the collected headers at last
        self.merge_headers_to_output();
        Ok(())
    }

    /// Emits the C's main() function and simply calls our root method
    /// which has a mangled name based on its `id`
    /// 
    /// ## For example
    /// ```no_run
    /// // This is almost exactly the main function emited by `rupple`'s
    /// // CCodegen
    /// int main(void) {
    ///     rpl_fn_m0_f0();
    ///     return 0;
    /// }
    /// ```
    fn emit_c_entry_point(&mut self, entry_id: FunctionId) {
        let entry_name = entry_id.to_c_name();
        
        self.output.push_str("int main(void) {\n");
        self.output.push_str("    ");
        self.output.push_str(&format!("{entry_name}();\n"));
        self.output.push_str("    return 0;\n}\n");
    }

    /// Emits only the function declarations
    /// ## For example
    /// ```no_run
    /// int64_t rpl_fn_m0_f1(int rpl_local_m0_f0_b0) {
    ///     return rpl_local_m0_f0_b0 + 1;
    /// }
    /// ```
    fn emit_function_declaration(&mut self, function: &TypedFunction) -> Result<()> {
        let return_type = self.c_type(function.return_type)?;
        let name = function.id.to_c_name();
        
        self.output.push_str(&format!("{return_type} {name}"));
                
        self.output.push('(');
        self.emit_parameters(&function.parameters)?;
        self.output.push_str(");\n");
        
        Ok(())
    }

    /// Emits the C parameters which are supposed to go inside the function signatures
    /// like int add(int num1, int num2), here `int num1, int num2` comes from this
    /// method
    fn emit_parameters(&mut self, parameters: &[FunctionParameter]) -> Result<()> {
        // No parameter means void in C
        if parameters.is_empty() {
            self.output.push_str("void");
            return Ok(());
        }

        for (index, parameter) in parameters.iter().enumerate() {
            if index > 0 {
                self.output.push_str(", ");
            }

            // A function can't accept an Unit type (no type) for any parameter
            if parameter.ty == Type::Unit {
                return Err(CodegenError::UnsupportedType(Type::Unit));
            }

            // Get the C type from rupple type; 
            let ty = self.c_type(parameter.ty)?;
            
            self.output.push_str(ty);
            self.output.push(' ');
            
            self.output.push_str(&parameter.binding.to_c_name());
        }
        Ok(())
    }

    /// Emits both function signature/body
    /// ## For example
    /// ```no_run
    /// int64_t rpl_fn_m0_f1(int rpl_local_m0_f0_b0, int rpl_local_m0_f0_b1) {
    ///     return rpl_local_m0_f0_b0 + rpl_local_m0_f0_b1;
    /// }
    /// ```
    fn emit_function(&mut self, function: &TypedFunction) -> Result<()> {
        let return_type = self.c_type(function.return_type)?;
        
        self.output.push_str(return_type);
        self.output.push(' ');
        
        self.output.push_str(&function.id.to_c_name());
        
        self.output.push('(');
        self.emit_parameters(&function.parameters)?;
        self.output.push_str(") {\n");

        self.indent += 1;
        for statement in function.body.iter() {
            self.emit_statement(statement)?;
        }
        self.indent -= 1;

        self.emit_line("}");
        Ok(())
    }
}

impl CEmitter {
    /// Emits the supported statements like `let`, `x +=`, `if`, `while` etc
    fn emit_statement(&mut self, statement: &TypedStmt) -> Result<()> {
        match &statement.kind {
            // Declares a variable
            // Returns smt like `int64_t rpl_local_m0_f0_b1 = 1;`
            TypedStmtKind::Let {
                binding,
                ty,
                expression,
                ..
            } => {

                // It is unlikely but if somehow the Typechecker hasn't put the appropriate type
                // into the identifiers type (which should be non unit); we must throw an error
                // here because we can't declare an identifier with no type
                if *ty == Type::Unit {
                    return Err(CodegenError::UnsupportedType(Type::Unit));
                }
                
                let c_ty = self.c_type(*ty)?;
                let name = binding.to_c_name();
                
                self.emit_indent();
                self.output.push_str(
                    &format!("{c_ty} {name} = ")
                );
                
                self.emit_expression(expression)?;
                self.output.push_str(";\n");
            }
            // Changes an existing variable's value
            // Returns smt like `rpl_local_m0_f0_b1 = 1;`
            TypedStmtKind::Assign {
                binding,
                operator,
                expression,
                ..
            } => {
                self.emit_indent();
                
                let name = binding.to_c_name();
                let op = match operator {
                    AssignOp::Assign => "=",
                    AssignOp::AddAssign => "+=",
                    AssignOp::SubtractAssign => "-=",
                };
                
                self.output.push_str(&format!("{name} {op} "));
                
                self.emit_expression(expression)?;
                self.output.push_str(";\n");
            }
            // If statement
            // Returns smt like `
            // if (rpl_local_m0_f0_b1 > 1 ) {
            //      // do something
            // }`
            TypedStmtKind::If { condition, body } => {
                self.emit_control_flow("if", condition, body)?;
            }
            // While statement
            // Returns smt like `
            // while (rpl_local_m0_f0_b1 > 1 ) {
            //      // do something
            // }`
            TypedStmtKind::While { condition, body } => {
                self.emit_control_flow("while", condition, body)?;
            }
            // Return statement
            // `return something;`
            TypedStmtKind::Return(expression) => {
                self.emit_return(expression)?;
            }
            // Expression like statements like being on their own
            // `func()`
            // `a++`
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

    /// Emits the statement which change the control flow like `if`, `while` etc
    /// ## For example
    /// ```no_run
    /// if ( 1 > 2 ) {
    ///     // do something
    /// }
    /// ```
    fn emit_control_flow(
        &mut self,
        keyword: &str,
        condition: &TypedExpr,
        body: &[TypedStmt],
    ) -> Result<()> {
        self.emit_indent();
        self.output.push_str(
            &format!("{keyword} (")
        );
        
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

    /// Emits the return statement
    /// ## For example
    /// ```no_run
    /// return idk + idk2;
    /// ```
    fn emit_return(&mut self, expression: &TypedExpr) -> Result<()> {
        if expression.ty == Type::Unit {
            // A unit-returning call may still have side effects; preserve it before `return;`.
            // Suppose a function just changes the global variable and doesn't return anything
            // aka returning `unit`; then there would be no expression in the return line
            // Like return; here the function is just exiting from the function; not returning anything
            if !matches!(&expression.kind, TypedExprKind::Unit) {
                self.emit_indent();
                self.emit_expression(expression)?;
                self.output.push_str(";\n");
            }
            self.emit_line("return;");
        } else {
            // This is the condition where the function is actualy returning something
            self.emit_indent();
            self.output.push_str("return ");
            self.emit_expression(expression)?;
            self.output.push_str(";\n");
        }
        Ok(())
    }
}

impl CEmitter {
    /// Emits the supported statements like `a`, `1`, `a+b`, `add()`, `add(a, b)` etc
    fn emit_expression(&mut self, expression: &TypedExpr) -> Result<()> {
        match &expression.kind {
            // We can't emit a unit expression; here, unit just means no expression
            // or () if we added it
            TypedExprKind::Unit => return Err(CodegenError::UnsupportedExpression),
            TypedExprKind::Integer(value) => self.output.push_str(&value.to_string()),
            TypedExprKind::Boolean(value) => {
                // We got a boolean value; so we have to emit the `stdbool` header
                self.emit_c_header("stdbool");
                self.output.push_str(if *value { "true" } else { "false" });
            }
            TypedExprKind::Identifier { binding, .. } => {
                self.output.push_str(&binding.to_c_name());
            }

            // Returns something like `
            // rpl_fn_m0_f1(rpl_local_m0_f0_b0, rpl_local_m0_f0_b1)
            // ` which is a function call
            TypedExprKind::FunctionCall {
                function,
                arguments,
                ..
            } => {
                self.output.push_str(&function.to_c_name());
                self.output.push('(');
                
                for (index, argument) in arguments.iter().enumerate() {
                    if index > 0 {
                        self.output.push_str(", ");
                    }
                    self.emit_expression(argument)?;
                }
                self.output.push(')');
            }

            // Arithmetic expression like `a+b` (converted to mangled name)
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

            // Comparison expression like `a>b` (converted to mangled name)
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

            // Unary expression like `a++` or `!a` (converted to mangled name)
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

    /// Emits any binary expression; which are just expressions involving 2 operands
    /// and an operator
    /// We take &str for operator because we want to support any type of binary operator
    /// which we can't do if we specified an operator's type
    fn emit_binary_expression(
        &mut self,
        left: &TypedExpr,
        operator: &str,
        right: &TypedExpr,
    ) -> Result<()> {
        self.output.push('(');
        self.emit_expression(left)?;
                
        self.output.push_str(
            &format!(" {operator} ")
        );
        
        self.emit_expression(right)?;
        self.output.push(')');
        
        Ok(())
    }
}

impl CEmitter {
    /// Wraps the [`ToCType::to_c_type`] and adds the relevant header file
    /// whenever this method is called
    /// Note that this throws an error if it encounters types other
    /// than these
    fn c_type(&mut self, ty: Type) -> Result<&'static str> {
        match ty {
            Type::Int => self.emit_c_header("stdint"),
            Type::Bool => self.emit_c_header("stdbool"),
            Type::Unit => {}
            _ => return Err(CodegenError::UnsupportedType(ty)),
        }

        ty.to_c_type().ok_or(CodegenError::UnsupportedType(ty))
    }

    /// Emits the given C header if not already present
    fn emit_c_header(&mut self, header: &'static str) {
        if !self.headers.contains(&header) {
            self.headers.push(header);
        }
    }

    /// Finally merge the headers into the final output
    fn merge_headers_to_output(&mut self) {
        if self.headers.is_empty() {
            return;
        }

        let mut headers = String::new();
        for header in &self.headers {
            headers.push_str(&format!("#include <{header}.h>\n"));
        }
        
        headers.push('\n');
        self.output.insert_str(0, &headers);
    }

    fn emit_indent(&mut self) {
        for _ in 0..self.indent {
            self.output.push_str("    ");
        }
    }

    fn emit_line(&mut self, text: &str) {
        self.emit_indent();
        self.output.push_str(text);
        self.output.push('\n');
    }
}
