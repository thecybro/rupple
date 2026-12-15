//! Check and assemble the libraries and native runtime shipped with Rupple.

mod libraries;
mod runtime;

pub(super) use libraries::{build_std_component, check_libraries};
