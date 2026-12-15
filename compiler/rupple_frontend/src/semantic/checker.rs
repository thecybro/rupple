use std::collections::HashMap;

use crate::parse::{
    RawCrate, RawExpr, RawExprKind, RawFunctionParameter, RawItem, RawItemKind, RawModule, RawName,
    RawStmt, RawStmtKind,
};

use crate::{
    ArithmeticOp, AssignOp, BindingId, ComparisonOp, CrateInterface, DependencyFunctionId,
    FunctionId, FunctionImplementation, FunctionParameter, FunctionTarget, ModuleId, Span, Type,
    TypedCrate, TypedExpr, TypedExprKind, TypedFunction, TypedModule, TypedStmt, TypedStmtKind,
    UnaryFixity, UnaryOp, Visibility,
};

use super::environment::{TypeEnvironment, binding};
use super::error::{Result, TypeError, type_diagnostic};
use super::raw_to_literal_bool;

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TypeChecker {
    environment: TypeEnvironment,
    modules: HashMap<ModuleId, ModuleInfo>,
    functions: HashMap<(ModuleId, String), FunctionSignature>,
    current_function: Option<FunctionId>,
    current_return_type: Option<Type>,
    dependencies: Box<[CrateInterface]>,
    next_binding_index: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct FunctionSignature {
    target: FunctionTarget,
    visibility: Visibility,
    parameters: Box<[Type]>,
    return_type: Type,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ModuleInfo {
    parent: Option<ModuleId>,
    name: Option<String>,
    visibility: Option<Visibility>,
}

impl Default for TypeChecker {
    fn default() -> Self {
        Self::new()
    }
}

impl TypeChecker {
    pub(crate) fn new() -> Self {
        Self {
            environment: TypeEnvironment::new(),
            modules: HashMap::new(),
            functions: HashMap::new(),
            current_function: None,
            current_return_type: None,
            dependencies: Box::new([]),
            next_binding_index: 0,
        }
    }

    pub(crate) fn check_crate_with_dependencies(
        &mut self,
        raw_crate: RawCrate,
        dependencies: &[CrateInterface],
    ) -> Result<TypedCrate> {
        // A checker may be reused. No bindings or signatures from a prior crate
        // may leak into this one.
        self.environment = TypeEnvironment::new();
        self.modules.clear();
        self.functions.clear();
        self.current_function = None;
        self.current_return_type = None;
        self.dependencies = dependencies.to_vec().into_boxed_slice();
        self.next_binding_index = 0;

        self.collect_function_signatures(&raw_crate)?;
        // println!("After calling fun?ction signatures: {self:#?}");

        let modules = raw_crate
            .modules
            .iter()
            .map(|module| self.check_module(module))
            .collect::<Result<Vec<_>>>()?;

        Ok(TypedCrate {
            root: raw_crate.root,
            modules: modules.into_boxed_slice(),
            dependencies: self.dependencies.clone(),
        })
    }

    fn collect_function_signatures(&mut self, raw_crate: &RawCrate) -> Result<()> {
        for module in raw_crate.modules.iter() {
            self.modules.insert(
                module.id,
                ModuleInfo {
                    parent: module.parent,
                    name: module.name.as_ref().map(|name| name.node.clone()),
                    visibility: module.visibility,
                },
            );

            // FunctionId's index is the position among functions only. A
            // ModuleDecl occupies an item slot in the raw AST, not a function slot.
            let mut function_index = 0;
            for item in module.items.iter() {
                if matches!(
                    item.node,
                    RawItemKind::Function { .. } | RawItemKind::ExternalCFunction { .. }
                ) {
                    self.register_function_signature(module.id, function_index, item)?;
                    function_index += 1;
                }
            }
        }

        Ok(())
    }

    fn register_function_signature(
        &mut self,
        module_id: ModuleId,
        function_index: usize,
        item: &RawItem,
    ) -> Result<()> {
        let (name, visibility, parameters, return_type) = match &item.node {
            RawItemKind::Function {
                name,
                visibility,
                parameters,
                return_type,
                ..
            }
            | RawItemKind::ExternalCFunction {
                name,
                visibility,
                parameters,
                return_type,
            } => (name, visibility, parameters, return_type),
            RawItemKind::ModuleDecl { .. } => return Ok(()),
        };

        let key = (module_id, name.node.clone());
        if self.functions.contains_key(&key) {
            return Err(type_diagnostic(
                TypeError::DuplicateFunctionDeclaration(name.node.clone()),
                name.span,
            ));
        }

        let signature = FunctionSignature {
            target: FunctionTarget::Local(FunctionId::new(module_id, function_index)),
            visibility: *visibility,
            parameters: parameters
                .iter()
                .map(|parameter| parameter.data_type)
                .collect::<Vec<_>>()
                .into_boxed_slice(),
            return_type: *return_type,
        };
        self.functions.insert(key, signature);
        Ok(())
    }

    fn check_module(&mut self, module: &RawModule) -> Result<TypedModule> {
        let mut functions = Vec::new();

        for item in module.items.iter() {
            match &item.node {
                RawItemKind::Function {
                    name,
                    visibility,
                    parameters,
                    return_type,
                    body,
                } => functions.push(self.check_function(
                    module.id,
                    name,
                    *visibility,
                    parameters,
                    *return_type,
                    Some(body),
                    item.span,
                )?),
                RawItemKind::ExternalCFunction {
                    name,
                    visibility,
                    parameters,
                    return_type,
                } => functions.push(self.check_function(
                    module.id,
                    name,
                    *visibility,
                    parameters,
                    *return_type,
                    None,
                    item.span,
                )?),
                // Child modules are represented in RawCrate/TypedCrate's module
                // table, not as function entries in this module's typed AST.
                RawItemKind::ModuleDecl { .. } => {}
            }
        }

        Ok(TypedModule {
            id: module.id,
            parent: module.parent,
            name: module.name.clone(),
            visibility: module.visibility,
            declaration_span: module.declaration_span,
            source: module.source,
            functions: functions.into_boxed_slice(),
        })
    }

    fn check_function(
        &mut self,
        module_id: ModuleId,
        name: &RawName,
        visibility: Visibility,
        parameters: &[RawFunctionParameter],
        return_type: Type,
        body: Option<&[RawStmt]>,
        declaration_span: Span,
    ) -> Result<TypedFunction> {
        let signature = self
            .lookup_function(module_id, &name.node)
            .cloned()
            .ok_or_else(|| {
                type_diagnostic(TypeError::UndefinedFunction(name.node.clone()), name.span)
            })?;

        let FunctionTarget::Local(function_id) = signature.target else {
            return Err(type_diagnostic(
                TypeError::UndefinedFunction(name.node.clone()),
                name.span,
            ));
        };
        let previous_function = self.current_function.replace(function_id);
        let previous_return_type = self.current_return_type.replace(return_type);
        let previous_binding_index = std::mem::replace(&mut self.next_binding_index, 0);
        self.environment.enter_scope();

        // Parameters and the function's outer body share one function scope.
        // Nested if/while bodies create additional scopes in check_block().
        let result = (|| {
            let mut typed_parameters = Vec::with_capacity(parameters.len());
            for parameter in parameters {
                let binding_id = self.allocate_binding_id(parameter.name.span)?;
                self.environment
                    .define(
                        parameter.name.node.clone(),
                        binding(binding_id, parameter.data_type, false),
                    )
                    .map_err(|error| type_diagnostic(error, parameter.name.span))?;

                typed_parameters.push(FunctionParameter {
                    binding: binding_id,
                    name: parameter.name.clone(),
                    ty: parameter.data_type,
                });
            }

            let mut typed_body = Vec::with_capacity(body.map_or(0, <[RawStmt]>::len));
            if let Some(body) = body {
                for statement in body {
                    typed_body.push(self.check_statement(statement)?);
                }
            }

            if let Some(body) = body
                && return_type != Type::Unit
                && !block_guarantees_return(body)
            {
                return Err(type_diagnostic(
                    TypeError::InvalidReturnType {
                        expected: return_type,
                        found: Type::Unit,
                    },
                    declaration_span,
                ));
            }

            Ok(TypedFunction {
                id: function_id,
                name: name.clone(),
                span: declaration_span,
                visibility,
                parameters: typed_parameters.into_boxed_slice(),
                return_type,
                implementation: if body.is_some() {
                    FunctionImplementation::Rupple(typed_body.into_boxed_slice())
                } else {
                    FunctionImplementation::ExternalC {
                        symbol: name.node.clone(),
                    }
                },
            })
        })();

        self.environment.exit_scope();
        self.current_function = previous_function;
        self.current_return_type = previous_return_type;
        self.next_binding_index = previous_binding_index;

        result
    }

    fn allocate_binding_id(&mut self, span: Span) -> Result<BindingId> {
        let Some(function) = self.current_function else {
            return Err(type_diagnostic(TypeError::StatementOutsideFunction, span));
        };

        let id = BindingId::new(function, self.next_binding_index);
        self.next_binding_index += 1;
        Ok(id)
    }

    fn check_statement(&mut self, statement: &RawStmt) -> Result<TypedStmt> {
        let kind = match &statement.node {
            RawStmtKind::Let {
                identifier,
                mutable,
                annotation,
                expression,
            } => self.check_let_stmt(identifier, *mutable, *annotation, expression)?,
            RawStmtKind::Assign {
                identifier,
                operator,
                expression,
            } => self.check_assign_stmt(identifier, *operator, expression)?,
            RawStmtKind::If { condition, body } => self.check_if_stmt(condition, body)?,
            RawStmtKind::While { condition, body } => self.check_while_stmt(condition, body)?,
            RawStmtKind::Return(expression) => self.check_return_stmt(expression)?,
            RawStmtKind::Expression(expression) => {
                TypedStmtKind::Expression(self.check_expression(expression)?)
            }
        };

        // Every branch gets the full source span from the parser in one place.
        Ok(TypedStmt {
            kind,
            span: statement.span,
        })
    }

    fn check_expression(&mut self, expression: &RawExpr) -> Result<TypedExpr> {
        match &expression.node {
            RawExprKind::Unit => Ok(TypedExpr {
                kind: TypedExprKind::Unit,
                ty: Type::Unit,
                span: expression.span,
            }),
            RawExprKind::Integer(value) => Ok(TypedExpr {
                kind: TypedExprKind::Integer(*value),
                ty: Type::Int,
                span: expression.span,
            }),
            RawExprKind::Boolean(value) => Ok(TypedExpr {
                kind: TypedExprKind::Boolean(raw_to_literal_bool(*value)),
                ty: Type::Bool,
                span: expression.span,
            }),
            RawExprKind::Identifier(name) => {
                let binding = self.environment.lookup(name).ok_or_else(|| {
                    type_diagnostic(TypeError::UndefinedVariable(name.clone()), expression.span)
                })?;

                Ok(TypedExpr {
                    kind: TypedExprKind::Identifier {
                        binding: binding.id,
                        name: name.clone(),
                    },
                    ty: binding.ty,
                    span: expression.span,
                })
            }
            RawExprKind::FunctionCall { path, arguments } => {
                self.check_function_call_expression(path, arguments, expression.span)
            }
            RawExprKind::Arithmetic {
                left,
                operator,
                right,
            } => self.check_arithmetic_expression(left, *operator, right, expression.span),
            RawExprKind::Comparison {
                left,
                operator,
                right,
            } => self.check_comparison_expression(left, *operator, right, expression.span),
            RawExprKind::Unary {
                operator,
                operand,
                fixity,
            } => self.check_unary_expression(*operator, operand, *fixity, expression.span),
            RawExprKind::Float(_) | RawExprKind::String(_) => Err(type_diagnostic(
                TypeError::UnsupportedExpression(expression.clone()),
                expression.span,
            )),
        }
    }

    fn check_block(&mut self, body: &[RawStmt]) -> Result<Box<[TypedStmt]>> {
        self.environment.enter_scope();
        let result = body
            .iter()
            .map(|statement| self.check_statement(statement))
            .collect::<Result<Vec<_>>>();
        self.environment.exit_scope();
        result.map(Vec::into_boxed_slice)
    }

    fn check_let_stmt(
        &mut self,
        identifier: &RawName,
        mutable: bool,
        annotation: Option<Type>,
        expression: &RawExpr,
    ) -> Result<TypedStmtKind> {
        let typed_expression = self.check_expression(expression)?;
        let ty = match annotation {
            Some(expected) if expected != typed_expression.ty => {
                return Err(type_diagnostic(
                    TypeError::TypeMismatch {
                        expected,
                        found: typed_expression.ty,
                    },
                    expression.span,
                ));
            }
            Some(ty) => ty,
            None => typed_expression.ty,
        };

        let binding_id = self.allocate_binding_id(identifier.span)?;
        self.environment
            .define(identifier.node.clone(), binding(binding_id, ty, mutable))
            .map_err(|error| type_diagnostic(error, identifier.span))?;

        Ok(TypedStmtKind::Let {
            binding: binding_id,
            identifier: identifier.clone(),
            mutable,
            ty,
            expression: typed_expression,
        })
    }

    fn check_assign_stmt(
        &mut self,
        identifier: &RawName,
        operator: AssignOp,
        expression: &RawExpr,
    ) -> Result<TypedStmtKind> {
        let binding = self.environment.lookup(&identifier.node).ok_or_else(|| {
            type_diagnostic(
                TypeError::UndefinedVariable(identifier.node.clone()),
                identifier.span,
            )
        })?;

        if !binding.mutable {
            return Err(type_diagnostic(
                TypeError::ImmutableAssignment(identifier.node.clone()),
                identifier.span,
            ));
        }

        let typed_expression = self.check_expression(expression)?;
        if !operator.validates(binding.ty, typed_expression.ty) {
            return Err(type_diagnostic(
                TypeError::TypeMismatch {
                    expected: binding.ty,
                    found: typed_expression.ty,
                },
                expression.span,
            ));
        }

        Ok(TypedStmtKind::Assign {
            binding: binding.id,
            identifier: identifier.clone(),
            operator,
            expression: typed_expression,
        })
    }

    fn check_if_stmt(&mut self, condition: &RawExpr, body: &[RawStmt]) -> Result<TypedStmtKind> {
        let typed_condition = self.check_expression(condition)?;
        if typed_condition.ty != Type::Bool {
            return Err(type_diagnostic(
                TypeError::ConditionMustBeBoolean {
                    found: typed_condition.ty,
                },
                condition.span,
            ));
        }

        Ok(TypedStmtKind::If {
            condition: typed_condition,
            body: self.check_block(body)?,
        })
    }

    fn check_while_stmt(&mut self, condition: &RawExpr, body: &[RawStmt]) -> Result<TypedStmtKind> {
        let typed_condition = self.check_expression(condition)?;
        if typed_condition.ty != Type::Bool {
            return Err(type_diagnostic(
                TypeError::ConditionMustBeBoolean {
                    found: typed_condition.ty,
                },
                condition.span,
            ));
        }

        Ok(TypedStmtKind::While {
            condition: typed_condition,
            body: self.check_block(body)?,
        })
    }

    fn check_return_stmt(&mut self, expression: &RawExpr) -> Result<TypedStmtKind> {
        let expected = self
            .current_return_type
            .ok_or_else(|| type_diagnostic(TypeError::ReturnOutsideFunction, expression.span))?;
        let typed_expression = self.check_expression(expression)?;

        if typed_expression.ty != expected {
            return Err(type_diagnostic(
                TypeError::InvalidReturnType {
                    expected,
                    found: typed_expression.ty,
                },
                expression.span,
            ));
        }

        Ok(TypedStmtKind::Return(typed_expression))
    }

    fn check_function_call_expression(
        &mut self,
        path: &[RawName],
        arguments: &[RawExpr],
        span: Span,
    ) -> Result<TypedExpr> {
        let caller_module = self
            .current_function
            .map(FunctionId::module)
            .ok_or_else(|| type_diagnostic(TypeError::StatementOutsideFunction, span))?;
        let function = self.resolve_function_path(caller_module, path, span)?;
        let function_name = path
            .last()
            .ok_or_else(|| type_diagnostic(TypeError::UndefinedFunction(String::new()), span))?;

        if arguments.len() != function.parameters.len() {
            return Err(type_diagnostic(
                TypeError::WrongArgumentCount {
                    expected: function.parameters.len(),
                    found: arguments.len(),
                },
                function_name.span,
            ));
        }

        let mut typed_arguments = Vec::with_capacity(arguments.len());
        for (index, (argument, expected_type)) in
            arguments.iter().zip(function.parameters.iter()).enumerate()
        {
            let typed_argument = self.check_expression(argument)?;
            if typed_argument.ty != *expected_type {
                return Err(type_diagnostic(
                    TypeError::InvalidArgumentType {
                        parameter: index,
                        expected: *expected_type,
                        found: typed_argument.ty,
                    },
                    argument.span,
                ));
            }
            typed_arguments.push(typed_argument);
        }

        Ok(TypedExpr {
            kind: TypedExprKind::FunctionCall {
                function: function.target,
                path: path.to_vec().into_boxed_slice(),
                arguments: typed_arguments.into_boxed_slice(),
            },
            ty: function.return_type,
            span,
        })
    }

    fn resolve_function_path(
        &self,
        caller_module: ModuleId,
        path: &[RawName],
        call_span: Span,
    ) -> Result<FunctionSignature> {
        let Some(function_name) = path.last() else {
            return Err(type_diagnostic(
                TypeError::UndefinedFunction(String::new()),
                call_span,
            ));
        };

        if let Some(crate_name) = path.first() {
            let matching_dependencies = self
                .dependencies
                .iter()
                .enumerate()
                .filter(|(_, dependency)| dependency.identity().name() == crate_name.node)
                .collect::<Vec<_>>();
            if matching_dependencies.len() > 1 {
                return Err(type_diagnostic(
                    TypeError::AmbiguousDependency(crate_name.node.clone()),
                    crate_name.span,
                ));
            }
            if let Some((dependency_index, dependency)) = matching_dependencies.first() {
                let dependency_path = path[1..]
                    .iter()
                    .map(|segment| segment.node.clone())
                    .collect::<Vec<_>>();
                let Some((function_index, interface_function)) =
                    dependency.function(&dependency_path)
                else {
                    return Err(type_diagnostic(
                        TypeError::UndefinedFunction(
                            path.iter()
                                .map(|segment| segment.node.as_str())
                                .collect::<Vec<_>>()
                                .join("::"),
                        ),
                        function_name.span,
                    ));
                };
                return Ok(FunctionSignature {
                    target: FunctionTarget::Dependency(DependencyFunctionId::new(
                        *dependency_index,
                        function_index,
                    )),
                    visibility: Visibility::Public,
                    parameters: interface_function.parameters().into(),
                    return_type: interface_function.return_type(),
                });
            }
        }

        let mut target_module = caller_module;
        for segment in &path[..path.len() - 1] {
            let child = self.modules.iter().find(|(_, info)| {
                info.parent == Some(target_module) && info.name.as_deref() == Some(&segment.node)
            });
            let Some((&child_id, info)) = child else {
                return Err(type_diagnostic(
                    TypeError::UndefinedModule(segment.node.clone()),
                    segment.span,
                ));
            };

            if target_module != caller_module && info.visibility != Some(Visibility::Public) {
                return Err(type_diagnostic(
                    TypeError::PrivateModule(segment.node.clone()),
                    segment.span,
                ));
            }
            target_module = child_id;
        }

        let function = self
            .lookup_function(target_module, &function_name.node)
            .cloned()
            .ok_or_else(|| {
                type_diagnostic(
                    TypeError::UndefinedFunction(function_name.node.clone()),
                    function_name.span,
                )
            })?;

        if target_module != caller_module && function.visibility != Visibility::Public {
            return Err(type_diagnostic(
                TypeError::PrivateFunction(function_name.node.clone()),
                function_name.span,
            ));
        }

        Ok(function)
    }

    fn check_arithmetic_expression(
        &mut self,
        left: &RawExpr,
        operator: ArithmeticOp,
        right: &RawExpr,
        span: Span,
    ) -> Result<TypedExpr> {
        let typed_left = self.check_expression(left)?;
        let typed_right = self.check_expression(right)?;
        let left_type = typed_left.ty;
        let right_type = typed_right.ty;

        let ty = operator.result_type(left_type, right_type).ok_or_else(|| {
            type_diagnostic(
                TypeError::InvalidArithmeticOperation {
                    left: left_type,
                    operator,
                    right: right_type,
                },
                span,
            )
        })?;

        Ok(TypedExpr {
            kind: TypedExprKind::Arithmetic {
                left: Box::new(typed_left),
                operator,
                right: Box::new(typed_right),
            },
            ty,
            span,
        })
    }

    fn check_comparison_expression(
        &mut self,
        left: &RawExpr,
        operator: ComparisonOp,
        right: &RawExpr,
        span: Span,
    ) -> Result<TypedExpr> {
        let typed_left = self.check_expression(left)?;
        let typed_right = self.check_expression(right)?;
        let left_type = typed_left.ty;
        let right_type = typed_right.ty;

        let ty = operator.return_type(left_type, right_type).ok_or_else(|| {
            type_diagnostic(
                TypeError::InvalidComparisonOperation {
                    left: left_type,
                    operator,
                    right: right_type,
                },
                span,
            )
        })?;

        Ok(TypedExpr {
            kind: TypedExprKind::Comparison {
                left: Box::new(typed_left),
                operator,
                right: Box::new(typed_right),
            },
            ty,
            span,
        })
    }

    fn check_unary_expression(
        &mut self,
        operator: UnaryOp,
        operand: &RawExpr,
        fixity: UnaryFixity,
        span: Span,
    ) -> Result<TypedExpr> {
        let typed_operand = self.check_expression(operand)?;

        if matches!(operator, UnaryOp::Increment | UnaryOp::Decrement) {
            let RawExprKind::Identifier(name) = &operand.node else {
                return Err(type_diagnostic(
                    TypeError::InvalidMutationTarget,
                    operand.span,
                ));
            };
            let binding = self.environment.lookup(name).ok_or_else(|| {
                type_diagnostic(TypeError::UndefinedVariable(name.clone()), operand.span)
            })?;
            if !binding.mutable {
                return Err(type_diagnostic(
                    TypeError::ImmutableAssignment(name.clone()),
                    operand.span,
                ));
            }
        }

        let ty = operator
            .return_type(typed_operand.ty, fixity)
            .ok_or_else(|| {
                type_diagnostic(
                    TypeError::InvalidUnaryOperation {
                        operator,
                        found: typed_operand.ty,
                        fixity,
                    },
                    span,
                )
            })?;

        Ok(TypedExpr {
            kind: TypedExprKind::Unary {
                operator,
                operand: Box::new(typed_operand),
                fixity,
            },
            ty,
            span,
        })
    }

    fn lookup_function(&self, module_id: ModuleId, name: &str) -> Option<&FunctionSignature> {
        self.functions.get(&(module_id, name.to_owned()))
    }
}

/// With the current syntax, only an unconditional return directly in the
/// function body guarantees a return. `if` has no `else`, and a `while` may run
/// zero times, so returns nested in either cannot prove all paths return.
fn block_guarantees_return(body: &[RawStmt]) -> bool {
    body.iter()
        .any(|statement| matches!(statement.node, RawStmtKind::Return(_)))
}
