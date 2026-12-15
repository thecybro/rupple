//! Resolve the installed sysroot and invoke native build tools.

mod native;
mod sysroot;

pub(crate) use native::{build_library_archive, link_program, run_program};
pub(crate) use sysroot::Sysroot;
