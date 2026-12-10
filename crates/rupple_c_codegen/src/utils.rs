use rupple_frontend::{BindingId, FunctionId, Type};

pub(crate) trait ToCType {
    fn to_c_type(&self) -> Option<&'static str>;
}

pub(crate) trait ToCBindingName {
    fn to_c_name(&self) -> String;
}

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
