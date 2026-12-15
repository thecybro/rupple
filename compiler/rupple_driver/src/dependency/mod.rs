//! Resolve crate dependencies from archives and installed source crates.

mod archive;
mod build;
mod source;

pub(crate) use archive::{DependencyResolver, interfaces, collect_archives};
pub(crate) use build::DependencyBuild;
pub(crate) use source::SourceCrateResolver;
