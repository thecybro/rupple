mod ast;
mod checker;
mod dependency_roots;
mod environment;
mod error;
mod interface;

pub use ast::*;
pub(crate) use checker::TypeChecker;
pub(crate) use dependency_roots::referenced_crate_roots;
pub use interface::*;
// pub use environment::*;
pub use error::*;

use crate::BooleanVal;

pub(super) fn raw_to_literal_bool(boolean: BooleanVal) -> bool {
    match boolean {
        BooleanVal::True => true,
        BooleanVal::False => false,
    }
}
