mod ast;
mod checker;
mod environment;
mod error;
mod interface;

pub use ast::*;
pub(crate) use checker::TypeChecker;
pub use error::*;
pub use interface::*;

use crate::BooleanVal;

pub(super) fn raw_to_literal_bool(boolean: BooleanVal) -> bool {
    match boolean {
        BooleanVal::True => true,
        BooleanVal::False => false,
    }
}
