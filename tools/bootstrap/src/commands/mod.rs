//! Parse and dispatch repository-only bootstrap commands.

use std::{env, ffi::OsString, path::PathBuf};

use crate::{
    components::check_libraries,
    toolchain::{
        absolute_path, compiler_metadata, default_development_toolchain,
        default_global_install_root, default_std_source, global_toolchain_path, install_components,
        install_global_toolchain, install_local_toolchain, validate_installed_toolchain,
        workspace_root,
    },
};

pub(super) fn run() -> Result<(), String> {
    let mut arguments = env::args_os().skip(1);
    let Some(command) = arguments.next() else {
        return Err(usage());
    };

    match command.to_str() {
        Some("check-libraries") | Some("check-std") => {
            let source = arguments
                .next()
                .map(PathBuf::from)
                .unwrap_or_else(default_std_source);
            reject_extra_arguments(arguments)?;
            check_libraries(
                &workspace_root().join("library/core"),
                &source,
                &workspace_root().join("library/runtime/c"),
            )
        }
        Some("build-std") => build_std(arguments),
        Some("install-std") => install_std(arguments),
        Some("install-local") => {
            reject_extra_arguments(arguments)?;
            install_local_toolchain()
        }
        Some("install-global") => {
            reject_extra_arguments(arguments)?;
            install_global_toolchain()
        }
        _ => Err(usage()),
    }
}

fn build_std(mut arguments: impl Iterator<Item = std::ffi::OsString>) -> Result<(), String> {
    let source = arguments
        .next()
        .map(PathBuf::from)
        .unwrap_or_else(default_std_source);
    reject_extra_arguments(arguments)?;

    let workspace = workspace_root();
    let (compiler_version, host_target) = compiler_metadata(&workspace)?;
    let sysroot = default_development_toolchain(&workspace);
    install_components(
        &workspace,
        &source,
        &sysroot,
        &compiler_version,
        &host_target,
    )?;
    println!(
        "Built repository-local core/std/runtime components in {}.",
        sysroot.display()
    );
    Ok(())
}

fn install_std(mut arguments: impl Iterator<Item = OsString>) -> Result<(), String> {
    let mut std_source = None;
    let mut sysroot = None;
    while let Some(argument) = arguments.next() {
        if argument == "--sysroot" {
            if sysroot.is_some() {
                return Err("`--sysroot` may only be specified once".to_owned());
            }
            sysroot =
                Some(PathBuf::from(arguments.next().ok_or_else(|| {
                    "expected a path after `--sysroot`".to_owned()
                })?));
        } else if std_source.is_none() && !argument.to_string_lossy().starts_with('-') {
            std_source = Some(PathBuf::from(argument));
        } else {
            return Err(format!("unexpected install-std argument {argument:?}"));
        }
    }

    let workspace = workspace_root();
    let (version, target) = compiler_metadata(&workspace)?;
    let sysroot = match sysroot {
        Some(path) => absolute_path(&path)?,
        None => {
            let install_root = env::var_os("RUPPLE_INSTALL_ROOT")
                .map(PathBuf::from)
                .or_else(default_global_install_root)
                .ok_or_else(|| "cannot determine the global installation root; set RUPPLE_INSTALL_ROOT or pass --sysroot".to_owned())?;
            global_toolchain_path(&absolute_path(&install_root)?, &version, &target)
        }
    };
    validate_installed_toolchain(&sysroot, &version, &target)?;
    install_components(
        &workspace,
        &std_source.unwrap_or_else(default_std_source),
        &sysroot,
        &version,
        &target,
    )?;
    println!(
        "Installed matching core/std/runtime components into {}",
        sysroot.display()
    );
    Ok(())
}

fn reject_extra_arguments(
    mut arguments: impl Iterator<Item = std::ffi::OsString>,
) -> Result<(), String> {
    if let Some(argument) = arguments.next() {
        return Err(format!("unexpected argument {argument:?}"));
    }
    Ok(())
}

fn usage() -> String {
    "usage: ./x <check-libraries [std-source-dir] | build-std [std-source-dir] | install-std [std-source-dir] [--sysroot path] | install-local | install-global>".to_owned()
}
