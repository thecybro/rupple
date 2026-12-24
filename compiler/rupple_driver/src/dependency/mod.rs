//! Resolve crate dependencies from archives and installed source crates.

mod archive;
mod build;
mod graph;
mod source;

pub(crate) use archive::{DependencyResolver, collect_archives, interfaces};
pub(crate) use build::{DependencyBuild, TemporaryArtifacts};
pub(crate) use graph::ResolvedDependencyGraph;
pub(crate) use source::SourceCrateResolver;
