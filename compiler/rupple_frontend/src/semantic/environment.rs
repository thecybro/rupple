use std::collections::HashMap;

use crate::{BindingId, Type};

use super::error::TypeError;

#[derive(Debug, Clone, PartialEq)]
pub(super) struct TypeEnvironment {
    scopes: Vec<HashMap<String, Binding>>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Binding {
    pub(super) id: BindingId,
    pub(super) ty: Type,
    pub(super) mutable: bool,
}

pub(super) fn binding(id: BindingId, ty: Type, mutable: bool) -> Binding {
    Binding { id, ty, mutable }
}

impl Default for TypeEnvironment {
    fn default() -> Self {
        Self::new()
    }
}

impl TypeEnvironment {
    pub(super) fn new() -> Self {
        Self {
            scopes: vec![HashMap::new()],
        }
    }

    pub(super) fn enter_scope(&mut self) {
        self.scopes.push(HashMap::new());
    }

    pub(super) fn exit_scope(&mut self) {
        // We need to make sure the length is more than 1
        // because if we popped the element when the element is
        // 0 for example, it would lead to a crash while trying to
        // get the last(current) scope (see the define() method)
        assert!(self.scopes.len() > 1);
        self.scopes.pop();
    }

    pub(super) fn define(&mut self, name: String, binding: Binding) -> Result<(), TypeError> {
        // We use .unwrap() here despite it being able to crash our program because
        // if we already have the TypeChecker instance initialized, we sure have
        // atleast the scope vector with an empty HashMap, meaning vector having
        // one element at index 0, which is our current scope, which we are gonna modify
        let current = self.scopes.last_mut().unwrap();

        if current.contains_key(&name) {
            return Err(TypeError::DuplicateVariable(name));
        }

        current.insert(name, binding);
        Ok(())
    }

    pub(super) fn lookup(&self, name: &str) -> Option<Binding> {
        self.scopes
            .iter()
            .rev()
            .find_map(|scope| scope.get(name).copied())
    }
}
