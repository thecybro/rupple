use rupple_frontend::TypedCrate;

use crate::emitter::CEmitter;

mod emitter;
mod utils;

mod tests;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CodegenError {
    InvalidModuleTable,
    InvalidRootModule,
    MissingEntryPoint,
    UnsupportedEntryPoint,
    UnsupportedStatement,
    UnsupportedArithmeticOperator,
    UnsupportedComparisonOperator,
    UnsupportedUnaryOperator,
    UnsupportedExpression,
    UnsupportedType(rupple_frontend::Type),
}

pub(crate) type Result<T> = std::result::Result<T, CodegenError>;

#[derive(Debug)]
pub struct CCodegen;

impl CCodegen {
    pub fn generate(krate: &TypedCrate) -> Result<String> {
        let mut emitter = CEmitter::new();
        emitter.emit_crate(krate)?;
        Ok(emitter.output())
    }
}
