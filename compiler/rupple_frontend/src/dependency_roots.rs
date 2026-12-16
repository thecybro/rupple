//! Collect crate roots referenced by qualified function calls in parsed syntax.
//!
//! The driver uses this information to load only the dependency interfaces a
//! crate actually names. This operates on the parsed crate, before type checking,
//! so dependency discovery does not require scanning source text or parsing twice.

use std::collections::BTreeSet;

use crate::parse::{RawCrate, RawExpr, RawExprKind, RawItemKind, RawStmt, RawStmtKind};

/// Return deterministic unique crate-name candidates used as the first segment
/// of a qualified call path, such as `std::io::print`.
/// 
/// Note that roots are present only in function calls or the import/use
/// statements (which we dont support yet), so we check for those only
/// as there are no roots in normal expressions (like there's no root in a + b)
pub(crate) fn referenced_crate_roots_internal(krate: &RawCrate) -> Vec<String> {
    // Collect the roots (like std in std::io::print etc) here
    let mut roots = BTreeSet::new();

    for module in krate.modules.iter() {
        for item in module.items.iter() {
            if let RawItemKind::Function { body, .. } = &item.node {
                for statement in body.iter() {
                    collect_statement_roots(statement, &mut roots);
                }
            }
        }
    }

    roots.into_iter().collect()
}

/// Collect the roots of statements (like core in core::cmp::max)
/// If we have statements which have just expression, check their expressions
/// to get the roots; if we have conditional statements like if/while,
/// we have to check for roots of paths/crates in their conditions
/// first, after we finish, we can move on to their bodies
fn collect_statement_roots(statement: &RawStmt, roots: &mut BTreeSet<String>) {
    match &statement.node {
        RawStmtKind::Let { expression, .. }
        | RawStmtKind::Assign { expression, .. }
        | RawStmtKind::Return(expression)
        | RawStmtKind::Expression(expression) => collect_expression_roots(expression, roots),
        RawStmtKind::If { condition, body } | RawStmtKind::While { condition, body } => {
            // first conditional expressions
            collect_expression_roots(condition, roots);
            // now bodies
            for statement in body.iter() {
                collect_statement_roots(statement, roots);
            }
        }
    }
}

/// The actual/primary root collector
fn collect_expression_roots(expression: &RawExpr, roots: &mut BTreeSet<String>) {
    match &expression.node {
        RawExprKind::FunctionCall { path, arguments } => {
            if path.len() > 1 {
                roots.insert(path[0].node.clone());
            }
            for argument in arguments.iter() {
                collect_expression_roots(argument, roots);
            }
        }
        RawExprKind::Comparison { left, right, .. }
        | RawExprKind::Arithmetic { left, right, .. } => {
            collect_expression_roots(left, roots);
            collect_expression_roots(right, roots);
        }
        RawExprKind::Unary { operand, .. } => collect_expression_roots(operand, roots),
        _ => {}
    }
}
