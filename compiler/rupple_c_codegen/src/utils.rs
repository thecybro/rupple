//! Small, deterministic conversions from resolved Rupple identities/types to C.
//!
//! These helpers do not perform name resolution or type checking. The frontend
//! has already established identity and type; codegen uses these conversions to
//! give C legal identifiers and spell the currently supported C types.

use rupple_frontend::{BindingId, FunctionId, ModuleId, Type, TypedCrate, Visibility};

/// Convert a Rupple type to a C type when this backend supports it.
pub(crate) trait ToCType {
    fn to_c_type(&self) -> Option<&'static str>;
}

/// Produce a deterministic C identifier for one resolved local binding.
pub(crate) trait ToCBindingName {
    fn to_c_name(&self) -> String;
}

/// Produce the ID-based C identifier used for application-local Rupple functions.
/// Exported library functions and foreign declarations are assigned through the
/// codegen symbol table instead of this fallback naming scheme.
pub(crate) trait ToCFunctionName {
    fn to_c_name(&self) -> String;
}

impl ToCType for Type {
    fn to_c_type(&self) -> Option<&'static str> {
        match self {
            Type::Int => Some("rupple_int"),
            Type::Bool => Some("rupple_bool"),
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

/// Get a module's logical path relative to the crate root, in source order.
pub(crate) fn module_path_segments<'a>(
    krate: &'a TypedCrate,
    module_id: ModuleId,
) -> Option<Vec<&'a str>> {
    let mut segments = Vec::new();
    let mut current = krate.module(module_id)?;

    // Keep going until we reach this crate's root
    while current.id != krate.root {
        segments.push(current.name.as_ref()?.node.as_str());
        current = krate.module(current.parent?)?;
    }
    segments.reverse();
    Some(segments)
}

/// Check that a module and all its ancestors are public from the crate root.
pub(crate) fn is_publicly_reachable(krate: &TypedCrate, module_id: ModuleId) -> Option<bool> {
    let mut current = krate.module(module_id)?;
    while current.id != krate.root {
        if current.visibility != Some(Visibility::Public) {
            return Some(false);
        }
        current = krate.module(current.parent?)?;
    }
    Some(true)
}
