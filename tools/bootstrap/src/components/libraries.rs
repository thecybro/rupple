use std::{ffi::OsString, fs, path::Path};

use crate::toolchain::{
    absolute_path, compiler_metadata, copy_tree, display_io, run_compiler, temporary_directory,
    workspace_root,
};

use super::runtime;

fn check_library_sources(core_source: &Path, std_source: &Path) -> Result<(), String> {
    let workspace = workspace_root();
    let core_source = absolute_path(core_source)?;
    let std_source = absolute_path(std_source)?;
    let (compiler_version, target) = compiler_metadata(&workspace)?;
    let temporary_sysroot = temporary_directory("rupple-check-std")?;
    
    let result = (|| {
        let include = temporary_sysroot.join("include");
        let library = temporary_sysroot.join("lib").join("rupple").join(&target);
        let source_crates = temporary_sysroot
            .join("share")
            .join("rupple")
            .join("crates");
        
        fs::create_dir_all(&include).map_err(display_io)?;
        fs::create_dir_all(&library).map_err(display_io)?;
        fs::create_dir_all(&source_crates).map_err(display_io)?;
        copy_tree(&core_source, &source_crates.join("core"))?;
        
        fs::write(
            library.join("rupple-toolchain.meta"),
            format!("format=rupple-toolchain-v1\ncompiler={compiler_version}\ntarget={target}\n"),
        )
        .map_err(display_io)?;
        fs::copy(
            workspace.join("library/runtime/c/ruppletype.h"),
            include.join("ruppletype.h"),
        )
        .map_err(display_io)?;

        run_compiler(
            &workspace,
            build_library_arguments(
                &std_source.join("mod.rpl"),
                &library.join("librupple_std.a"),
                "std",
                "rupple-std-v1",
                &temporary_sysroot,
            ),
        )
    })();
    let cleanup = fs::remove_dir_all(&temporary_sysroot).map_err(display_io);
    result?;
    cleanup?;
    println!("Core and standard-library source checked successfully.");
    Ok(())
}

pub(crate) fn check_libraries(
    core_source: &Path,
    std_source: &Path,
    runtime_source: &Path,
) -> Result<(), String> {
    check_library_sources(core_source, std_source)?;
    let runtime_source = absolute_path(runtime_source)?;
    
    let temporary = temporary_directory("rupple-check-runtime")?;
    let archive = temporary.join("librupple_runtime.a");
    
    let result = runtime::compile_runtime(&runtime_source, &runtime_source, &archive);
    let cleanup = fs::remove_dir_all(&temporary).map_err(display_io);
    result?;
    cleanup?;
    println!("Core, standard library, and runtime checked successfully.");
    Ok(())
}
/// Install Rupple source crates and build the native runtime for this toolchain.
///
/// Rupple libraries remain source crates and are compiled by `rupplec` only when
/// referenced. This repository tool installs their source manifests and files;
/// it separately compiles the fixed-ABI C runtime and installs the primitive ABI
/// header needed by generated C.
pub(crate) fn build_std_component(
    core_source: &Path,
    std_source: &Path,
    runtime_source: &Path,
    sysroot: &Path,
    compiler_version: &str,
    target: &str,
) -> Result<(), String> {
    let include_directory = sysroot.join("include");
    let target_library = sysroot.join("lib").join("rupple").join(target);
    let share_directory = sysroot.join("share").join("rupple");
    let runtime_archive = target_library.join("librupple_runtime.a");
    let stamp = target_library.join("rupple-toolchain.meta");

    check_library_sources(core_source, std_source)?;
    fs::create_dir_all(&include_directory).map_err(display_io)?;
    fs::create_dir_all(&target_library).map_err(display_io)?;
    fs::create_dir_all(&share_directory).map_err(display_io)?;

    // Invalidate a prior installation before replacing any constituent artifact.
    if stamp.exists() {
        fs::remove_file(&stamp).map_err(display_io)?;
    }

    copy_tree(runtime_source, &share_directory.join("runtime/c"))?;
    copy_tree(core_source, &share_directory.join("crates/core"))?;
    copy_tree(std_source, &share_directory.join("crates/std"))?;
    for old_source in [share_directory.join("std"), share_directory.join("core")] {
        if old_source.exists() {
            fs::remove_dir_all(old_source).map_err(display_io)?;
        }
    }
    for stale_artifact in [
        target_library.join("rupple-stdlib.meta"),
        target_library.join("librupple_std.a"),
        target_library.join("librupple_std.rmeta"),
        target_library.join("librupple_std.clink"),
        target_library.join("librupple_std.h"),
        include_directory.join("rupple_std.h"),
    ] {
        match fs::remove_file(&stale_artifact) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(display_io(error)),
        }
    }
    fs::copy(
        runtime_source.join("ruppletype.h"),
        include_directory.join("ruppletype.h"),
    )
    .map_err(display_io)?;

    runtime::compile_runtime(runtime_source, &include_directory, &runtime_archive)?;

    let metadata =
        format!("format=rupple-toolchain-v1\ncompiler={compiler_version}\ntarget={target}\n");
    
    fs::write(stamp, metadata).map_err(display_io)?;
    Ok(())
}

fn build_library_arguments(
    source: &Path,
    archive: &Path,
    crate_name: &str,
    crate_id: &str,
    sysroot: &Path,
) -> Vec<OsString> {
    [
        OsString::from("build-library"),
        source.as_os_str().to_owned(),
        OsString::from("--name"),
        OsString::from(crate_name),
        OsString::from("--id"),
        OsString::from(crate_id),
        OsString::from("--output"),
        archive.as_os_str().to_owned(),
        OsString::from("--sysroot"),
        sysroot.as_os_str().to_owned(),
    ]
    .into()
}
