use std::collections::HashMap;

use rupple_frontend::{BindingId, FunctionId, TypedFunction};

use crate::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct EnvId(pub usize);

#[derive(Debug, Clone)]
pub struct Environment {
    pub(super) parent: Option<EnvId>,
    pub(super) values: HashMap<BindingId, Value>,
}

impl Environment {
    pub(super) fn new(parent: Option<EnvId>) -> Self {
        Self {
            parent,
            values: HashMap::new(),
        }
    }
}

#[derive(Debug)]
pub struct Interpreter {
    pub(super) environments: Vec<Environment>,
    pub(super) globals: EnvId,
    pub(super) current: EnvId,
    pub(super) functions: HashMap<FunctionId, TypedFunction>,
}
