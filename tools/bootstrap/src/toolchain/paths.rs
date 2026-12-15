use std::{
    env,
    path::{Path, PathBuf},
};

use super::filesystem::display_io;

fn target_directory(workspace: &Path) -> PathBuf {
    let target = env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| workspace.join("target"));
    
    if target.is_absolute() {
        target
    } else {
        workspace.join(target)
    }
}

pub(crate) fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("bootstrap manifest lives beneath the workspace root")
        .to_path_buf()
}

pub(crate) fn absolute_path(path: &Path) -> Result<PathBuf, String> {
    let current = env::current_dir().map_err(display_io)?;
    Ok(if path.is_absolute() {
        path.to_path_buf()
    } else {
        current.join(path)
    })
}

pub(crate) fn executable_name(stem: &str) -> &'static str {
    // The compiler is currently distributed for the build host. The Unix name is
    // the common development case; Windows gets Cargo's `.exe` suffix.
    if cfg!(windows) && stem == "rupple" {
        "rupple.exe"
    } else {
        "rupple"
    }
}

pub(crate) fn default_std_source() -> PathBuf {
    workspace_root().join("library/std")
}

pub(crate) fn default_development_toolchain(workspace: &Path) -> PathBuf {
    target_directory(workspace)
        .join(".rupple")
        .join("toolchains")
        .join("local")
}

pub(crate) fn global_toolchain_path(root: &Path, version: &str, target: &str) -> PathBuf {
    root.join("toolchains")
        .join(format!("rupple-{version}-{target}"))
}

#[cfg(windows)]
pub(crate) fn default_global_install_root() -> Option<PathBuf> {
    env::var_os("USERPROFILE").map(|home| PathBuf::from(home).join(".rupple"))
}

#[cfg(unix)]
pub(crate) fn default_global_install_root() -> Option<PathBuf> {
    env::var_os("HOME").map(|home| PathBuf::from(home).join(".rupple"))
}

#[cfg(windows)]
pub(crate) fn default_global_bin_directory() -> Option<PathBuf> {
    env::var_os("USERPROFILE").map(|home| PathBuf::from(home).join(".local").join("bin"))
}

#[cfg(unix)]
pub(crate) fn default_global_bin_directory() -> Option<PathBuf> {
    env::var_os("HOME").map(|home| PathBuf::from(home).join(".local").join("bin"))
}
