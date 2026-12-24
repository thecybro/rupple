//! Build library artifacts and encode their compiler-facing metadata.

mod artifact;
mod metadata;

#[cfg(test)]
pub(crate) use artifact::build_library;
pub(crate) use artifact::{BuiltLibrary, LibraryDependency, write_library_artifacts};
pub(crate) use metadata::{decode_c_linkage, decode_dependencies, decode_interface};
#[cfg(test)]
pub(crate) use metadata::{encode_c_linkage, encode_dependencies, encode_interface};
