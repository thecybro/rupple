//! Resolve crate dependencies from archives and installed source crates.

mod archive;
mod build;
mod source;

pub(crate) use archive::{DependencyResolver, interfaces};
pub(crate) use build::{DependencyBuild, check_with_resolver};
pub(crate) use source::SourceCrateResolver;
