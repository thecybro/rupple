use std::{
    env,
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use crate::components::build_std_component;

use super::{
    absolute_path, default_development_toolchain, default_global_bin_directory,
    default_global_install_root, default_std_source, display_io, executable_name,
    global_toolchain_path, path_contains, replace_with_staged_directory, workspace_root,
};

pub(crate) fn install_local_toolchain() -> Result<(), String> {
    let workspace = workspace_root();
    let (compiler_version, host_target) = compiler_metadata(&workspace)?;
    let toolchain = default_development_toolchain(&workspace);
    
    replace_with_staged_directory(&toolchain, |staging| {
        install_compiler(&workspace, staging)?;
        install_components(
            &workspace,
            &default_std_source(),
            staging,
            &compiler_version,
            &host_target,
        )
    })?;

    println!(
        "Installed repository-local Rupple {compiler_version} ({host_target}) at {}",
        toolchain.display()
    );
    println!(
        "Run it with: {}",
        toolchain
            .join("bin")
            .join(executable_name("rupple"))
            .display()
    );
    Ok(())
}

pub(crate) fn install_global_toolchain() -> Result<(), String> {
    let workspace = workspace_root();
    let (compiler_version, host_target) = compiler_metadata(&workspace)?;
    
    let install_root = env::var_os("RUPPLE_INSTALL_ROOT")
        .map(PathBuf::from)
        .or_else(default_global_install_root)
        .ok_or_else(|| {
            "cannot determine the global installation root; set RUPPLE_INSTALL_ROOT".to_owned()
        })?;
    
    let bin_directory = env::var_os("RUPPLE_BIN_DIR")
        .map(PathBuf::from)
        .or_else(default_global_bin_directory)
        .ok_or_else(|| {
            "cannot determine the global executable directory; set RUPPLE_BIN_DIR".to_owned()
        })?;
    fs::create_dir_all(&install_root).map_err(display_io)?;
    fs::create_dir_all(&bin_directory).map_err(display_io)?;
    
    let install_root = absolute_path(&install_root)?;
    let bin_directory = absolute_path(&bin_directory)?;
    
    let toolchain = global_toolchain_path(&install_root, &compiler_version, &host_target);
    
    replace_with_staged_directory(&toolchain, |staging| {
        install_compiler(&workspace, staging)?;
        install_components(
            &workspace,
            &default_std_source(),
            staging,
            &compiler_version,
            &host_target,
        )
    })?;

    let command_path = bin_directory.join(executable_name("rupple"));
    create_command_link(
        &toolchain.join("bin").join(executable_name("rupple")),
        &command_path,
    )?;
    println!(
        "Installed global Rupple {compiler_version} ({host_target}) at {}",
        toolchain.display()
    );
    if !path_contains(&bin_directory) {
        println!(
            "Add this directory to PATH to run `rupple` from anywhere: {}",
            bin_directory.display()
        );
    }
    Ok(())
}

pub(crate) fn validate_installed_toolchain(
    sysroot: &Path,
    version: &str,
    target: &str,
) -> Result<(), String> {
    let metadata_path = sysroot
        .join("lib")
        .join("rupple")
        .join(target)
        .join("rupple-toolchain.meta");
    
    let metadata = fs::read_to_string(&metadata_path).map_err(|error| {
        format!("cannot update standard-library components: no readable toolchain metadata at {}: {error}", metadata_path.display())
    })?;
    
    let expected = format!("format=rupple-toolchain-v1\ncompiler={version}\ntarget={target}\n");
    if !metadata.starts_with(&expected) {
        return Err(format!(
            "refusing to install libraries into {}: its compiler/target metadata does not match Rupple {version} ({target})",
            sysroot.display()
        ));
    }
    if !sysroot
        .join("bin")
        .join(executable_name("rupple"))
        .is_file()
    {
        return Err(format!(
            "refusing to install libraries into {}: matching compiler executable is missing",
            sysroot.display()
        ));
    }
    Ok(())
}

pub(crate) fn install_components(
    workspace: &Path,
    std_source: &Path,
    sysroot: &Path,
    version: &str,
    target: &str,
) -> Result<(), String> {
    let core_source = absolute_path(&workspace.join("library/core"))?;
    let std_source = absolute_path(std_source)?;
    let runtime_source = absolute_path(&workspace.join("library/runtime/c"))?;
    
    build_std_component(
        &core_source,
        &std_source,
        &runtime_source,
        sysroot,
        version,
        target,
    )
}

fn install_compiler(workspace: &Path, toolchain: &Path) -> Result<(), String> {
    let cargo = env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    
    let status = Command::new(cargo)
        .current_dir(workspace)
        .args(["install", "--quiet", "--path", "compiler/rupplec", "--root"])
        .arg(toolchain)
        .args(["--locked", "--force"])
        .status()
        .map_err(|error| format!("could not start Cargo: {error}"))?;
    
    if !status.success() {
        return Err(format!("Cargo failed to install rupple (status {status})"));
    }
    Ok(())
}

/// Ask Cargo to build and run the compiler executable for a repository operation.
/// The build tool intentionally crosses the compiler boundary through `rupple`,
/// never by depending on its implementation crates.
pub(crate) fn run_compiler(
    workspace: &Path,
    arguments: impl IntoIterator<Item = OsString>,
) -> Result<(), String> {
    let cargo = env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    
    let status = Command::new(cargo)
        .current_dir(workspace)
        .args(["run", "--quiet", "--manifest-path"])
        .arg(workspace.join("Cargo.toml"))
        .args(["-p", "rupplec", "--"])
        .args(arguments)
        .status()
        .map_err(|error| format!("could not start Cargo to run rupple: {error}"))?;
    
    if status.success() {
        Ok(())
    } else {
        Err(format!("rupple command failed with status {status}"))
    }
}

/// Obtain toolchain identity from the compiler rather than duplicating its
/// version/target constants in this repository tool.
pub(crate) fn compiler_metadata(workspace: &Path) -> Result<(String, String), String> {
    let cargo = env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    
    let output = Command::new(cargo)
        .current_dir(workspace)
        .args(["run", "--quiet", "--manifest-path"])
        .arg(workspace.join("Cargo.toml"))
        .args(["-p", "rupplec", "--", "--version", "--verbose"])
        .output()
        .map_err(|error| format!("could not start Cargo to query rupple: {error}"))?;
    
    if !output.status.success() {
        return Err(format!(
            "could not query compiler metadata: {}",
            String::from_utf8_lossy(&output.stderr)
        ));
    }

    let stdout = String::from_utf8(output.stdout)
        .map_err(|error| format!("rupple returned non-UTF-8 version information: {error}"))?;
    
    let version = stdout
        .lines()
        .find_map(|line| line.strip_prefix("rupple "))
        .ok_or_else(|| "rupple did not report its version".to_owned())?;
    
    let host = stdout
        .lines()
        .find_map(|line| line.strip_prefix("host: "))
        .ok_or_else(|| "rupple did not report its host target".to_owned())?;
    
    Ok((version.to_owned(), host.to_owned()))
}

fn create_command_link(target: &Path, link: &Path) -> Result<(), String> {
    if link.exists() || fs::symlink_metadata(link).is_ok() {
        if link.is_dir() {
            return Err(format!(
                "command link path is a directory: {}",
                link.display()
            ));
        }
        fs::remove_file(link).map_err(display_io)?;
    }

    #[cfg(unix)]
    std::os::unix::fs::symlink(target, link).map_err(display_io)?;
    #[cfg(windows)]
    fs::copy(target, link).map_err(display_io)?;
    Ok(())
}
