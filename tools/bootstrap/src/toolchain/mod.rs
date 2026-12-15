//! Install and locate toolchains, using filesystem and native-tool helpers.

mod filesystem;
mod native;
mod paths;

pub(super) use filesystem::{
    copy_tree, display_io, path_contains, replace_with_staged_directory, temporary_directory,
};
pub(super) use native::{
    compiler_metadata, install_components, install_global_toolchain, install_local_toolchain,
    run_compiler, validate_installed_toolchain,
};
pub(super) use paths::{
    absolute_path, default_development_toolchain, default_global_bin_directory,
    default_global_install_root, default_std_source, executable_name, global_toolchain_path,
    workspace_root,
};
