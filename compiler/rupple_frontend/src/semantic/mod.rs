mod ast;
mod checker;
mod environment;
mod error;
mod interface;

pub use ast::*;
pub(crate) use checker::TypeChecker;
pub use interface::*;
pub use error::*;

use crate::BooleanVal;

pub(super) fn raw_to_literal_bool(boolean: BooleanVal) -> bool {
    match boolean {
        BooleanVal::True => true,
        BooleanVal::False => false,
    }
}
