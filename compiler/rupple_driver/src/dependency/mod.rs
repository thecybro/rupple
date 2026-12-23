//! Resolve crate dependencies from archives and installed source crates.

mod archive;
mod build;
mod source;
mod graph;

pub(crate) use archive::{DependencyResolver, collect_archives, interfaces};
pub(crate) use build::DependencyBuild;
pub(crate) use source::SourceCrateResolver;
pub(crate) use graph::ResolvedDependencyGraph;
