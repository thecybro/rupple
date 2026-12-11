//! Small, deterministic conversions from resolved Rupple identities/types to C.
//!
//! These helpers do not perform name resolution or type checking. The frontend
//! has already established identity and type; codegen uses these conversions to
//! give C legal identifiers and spell the currently supported C types.

use rupple_frontend::{BindingId, FunctionId, Type};

/// Convert a Rupple type to a C type when this backend supports it.
pub(crate) trait ToCType {
    fn to_c_type(&self) -> Option<&'static str>;
}

/// Produce a deterministic C identifier for one resolved local binding.
pub(crate) trait ToCBindingName {
    fn to_c_name(&self) -> String;
}

/// Produce the ID-based C identifier used for ordinary user functions.
/// Public std functions and foreign declarations are assigned through the
/// codegen symbol table instead of this fallback naming scheme.
pub(crate) trait ToCFunctionName {
    fn to_c_name(&self) -> String;
}

impl ToCType for Type {
    fn to_c_type(&self) -> Option<&'static str> {
        match self {
            Type::Int => Some("int64_t"),
            Type::Bool => Some("bool"),
            Type::Unit => Some("void"),
            _ => None,
        }
    }
}

impl ToCBindingName for BindingId {
    fn to_c_name(&self) -> String {
        let function = self.function();
        format!(
            "rpl_local_m{}_f{}_b{}",
            function.module().index(),
            function.index(),
            self.index()
        )
    }
}

impl ToCFunctionName for FunctionId {
    fn to_c_name(&self) -> String {
        format!("rpl_fn_m{}_f{}", self.module().index(), self.index())
    }
}
