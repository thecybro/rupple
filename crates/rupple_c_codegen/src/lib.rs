
use std::{
    fs::{self, File}, 
    io::Write, path::{Path, PathBuf},
};

use rupple_frontend::{ArithmeticOp, AssignOp, Type, TypedCrate, TypedExpr, TypedExprKind, TypedName, TypedStmt, TypedStmtKind};

const OUTPUT_DIR: &str = "./build";
const OUTPUT_FILE: &str = "main.c";


pub fn generate(krate: &TypedCrate) {
    let mut output = String::new();
    output.push_str("#include<stdio.h>\n\n");
    
    for module in krate.modules.iter() {
        for func in module.functions.iter() {
            let ret = &func.return_type;
            let ret_type = if *ret != Type::Unit {
                *ret
            } else {
                Type::Int
            };
            output.push_str(&ret_type.to_string());
            let name = &func.name.node;
            output.push_str(&format!(" {name}("));
            
            for (index, param) in func.parameters.iter().enumerate() {
                output.push_str(&param.ty.to_string());
                let name = &param.name.node;
                if index >= func.parameters.len() {
                    output.push_str(&format!(" {name}"));
                } else {
                    output.push_str(&format!(" {name}, "));
                }
            }

            output.push_str(") {\n");

            for body in func.body.iter() {
                output.push_str(&write_statement(body));
            }

            output.push_str("}\n");
        }
    }

    fs::create_dir_all(OUTPUT_DIR).unwrap();
    fs::write(PathBuf::from(OUTPUT_DIR).join(OUTPUT_FILE), output).unwrap();
}

pub fn write_expression(expr: &TypedExpr) -> String {
    let mut buffer = String::new();
    
    match &expr.kind {
        TypedExprKind::Integer(num) => {
            buffer.push_str(&num.to_string());
            buffer.push_str(" ");
        },
        TypedExprKind::Boolean(boolean) => {
            buffer.push_str(&boolean.to_string());
            buffer.push_str(" ");
        },
        TypedExprKind::Arithmetic { left, operator, right } => {
            buffer.push_str(&write_expression(&left));
            match operator {
                ArithmeticOp::Add => buffer.push_str("+"),
                ArithmeticOp::Subtract => buffer.push_str("-"),
                ArithmeticOp::Multiply => buffer.push_str("*"),
                ArithmeticOp::Divide => buffer.push_str("/"),
                _ => todo!()
            }
            buffer.push_str(&write_expression(&right));
        },
        _ => todo!()
    }

    buffer
}

pub fn write_statement(stmt: &TypedStmt) -> String {
    let mut buffer = String::new();
    
    match &stmt.kind {
        TypedStmtKind::Let {
            identifier,
            ty,
            expression,
            ..
        } => {
            buffer.push_str(&ty.to_string());
            buffer.push_str(" ");
            let name = &identifier.node;
            buffer.push_str(&name);
            buffer.push_str(" = ");
            buffer.push_str(&write_expression(expression));
            buffer.push_str(";\n");
        }

        TypedStmtKind::Assign {
            identifier,
            operator,
            expression,
            ..
        } => {
            buffer.push_str(&identifier.node);
            match operator {
                AssignOp::Assign => buffer.push_str(" = "),
                AssignOp::AddAssign => buffer.push_str(" += "),
                AssignOp::SubtractAssign => buffer.push_str(" -= "),
            }
            buffer.push_str(&write_expression(expression));
            buffer.push_str(";\n");
        }

        TypedStmtKind::If { condition, body } => {
            buffer.push_str("if ");
            buffer.push_str("(");
            buffer.push_str(&write_expression(condition));
            buffer.push_str(") {\n");

            for stmt in body.iter() {
                buffer.push_str(&write_statement(stmt));
                buffer.push_str("\n");
            }
            buffer.push_str("} \n");
        }

        TypedStmtKind::While { condition, body } => {
            buffer.push_str("while ");
            buffer.push_str("(");
            buffer.push_str(&write_expression(condition));
            buffer.push_str(") {\n");

            for stmt in body.iter() {
                buffer.push_str(&write_statement(stmt));
                buffer.push_str("\n");
            }
            buffer.push_str("} \n");
        }

        TypedStmtKind::Return(expr) => {
            buffer.push_str("return ");
            buffer.push_str(&write_expression(expr));
            buffer.push_str(";\n");
        }

        TypedStmtKind::Expression(expr) => {
            buffer.push_str(&write_expression(expr));
            buffer.push_str(";\n");
        }

        _ => todo!()
    }

    buffer
}
