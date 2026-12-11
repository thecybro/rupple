//! Host C compiler integration and runtime archive discovery.
//!
//! Codegen produces translation units; this module owns the next build stage:
//! invoking the host C compiler, locating a target-compatible Rupple runtime,
//! and linking the final executable. Runtime source is compiled once into the
//! user's compiler cache only if no installed archive is available.

use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use crate::{stdlib::HOSTED_RUNTIME, Error, Result};

const RUNTIME_ARCHIVE: &str = "librupple_runtime.a";

/// Compile the generated application and optional Rupple std translation unit.
///
/// The runtime is passed to the final link as an archive, never copied as C
/// source into the project's build directory. An explicitly configured sysroot
/// or compiler-relative installed runtime is preferred; a cached host runtime
/// is built from the bundled source as a development/first-run fallback.
pub(crate) fn link_program(
    output: &Path,
    application_c: &Path,
    standard_library_c: Option<&Path>,
    include_directory: &Path,
    needs_runtime: bool,
) -> Result<()> {
    let compiler = c_compiler();
    let mut command = Command::new(&compiler);
    command.arg(application_c);

    if let Some(std_c) = standard_library_c {
        command.arg(std_c);
    }

    command.arg("-I").arg(include_directory);

    if needs_runtime {
        command.arg(runtime_archive()?);
    }

    command.arg("-o").arg(output);
    run_tool(command, "C compiler/linker")
}

/// Link the whole code + run the executable immediately
pub(crate) fn run_program(
    output: &Path,
    application_c: &Path,
    standard_library_c: Option<&Path>,
    include_directory: &Path,
    needs_runtime: bool,
) -> Result<()> {
    let compiler = c_compiler();

    let mut link_command = Command::new(&compiler);
    link_command.arg(application_c);

    if let Some(std_c) = standard_library_c {
        link_command.arg(std_c);
    }

    link_command.arg("-I").arg(include_directory);

    if needs_runtime {
        link_command.arg(runtime_archive()?);
    }

    link_command.arg("-o").arg(output);
    run_tool(link_command, "C compiler/linker")?;

    // We dont call run_tool() here because we want to print result straight
    // to terminal
    let status = Command::new(output)
        .status()
        .map_err(|error| tool_start_error("generated program", error))?;

    if status.success() {
        Ok(())
    } else {
        Err(Error::Toolchain(format!(
            "generated program exited with status {status}"
        )))
    }
}

fn runtime_archive() -> Result<PathBuf> {
    let target = env!("RUPPLE_HOST_TARGET");

    if let Some(sysroot) = env::var_os("RUPPLE_SYSROOT") {
        let archive = runtime_library_path(Path::new(&sysroot), target);
        if archive.is_file() {
            return Ok(archive);
        }
        return Err(Error::Toolchain(format!(
            "RUPPLE_SYSROOT is set, but the target runtime archive was not found at {}",
            archive.display()
        )));
    }

    if let Some(sysroot) = installed_sysroot() {
        let archive = runtime_library_path(&sysroot, target);
        if archive.is_file() {
            return Ok(archive);
        }
    }

    let archive = cached_runtime_path(target)?;
    if !archive.is_file() {
        build_runtime_archive(&archive)?;
    }
    Ok(archive)
}

fn runtime_library_path(sysroot: &Path, target: &str) -> PathBuf {
    sysroot
        .join("lib")
        .join("rupple")
        .join(target)
        .join(RUNTIME_ARCHIVE)
}

fn installed_sysroot() -> Option<PathBuf> {
    let executable = env::current_exe().ok()?;
    let bin_directory = executable.parent()?;
    bin_directory.parent().map(Path::to_path_buf)
}

fn cached_runtime_path(target: &str) -> Result<PathBuf> {
    let cache_root = if let Some(path) = env::var_os("RUPPLE_CACHE_DIR") {
        PathBuf::from(path)
    } else if let Some(path) = env::var_os("XDG_CACHE_HOME") {
        PathBuf::from(path).join("rupple")
    } else if let Some(home) = env::var_os("HOME") {
        PathBuf::from(home).join(".cache").join("rupple")
    } else {
        return Err(Error::Toolchain(
            "cannot find a user cache directory; set RUPPLE_CACHE_DIR".to_owned(),
        ));
    };

    Ok(cache_root
        .join(env!("CARGO_PKG_VERSION"))
        .join(target)
        .join(runtime_fingerprint())
        .join(RUNTIME_ARCHIVE))
}

fn runtime_fingerprint() -> String {
    // A stable FNV-1a cache key invalidates the archive when either bundled
    // runtime source or its ABI header changes during development.
    let hash = HOSTED_RUNTIME
        .source
        .bytes()
        .chain(HOSTED_RUNTIME.header.bytes())
        .fold(0xcbf29ce484222325_u64, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3)
        });
    format!("{hash:016x}")
}

fn build_runtime_archive(archive: &Path) -> Result<()> {
    let directory = archive.parent().ok_or_else(|| {
        Error::Toolchain(format!(
            "runtime archive path has no parent directory: {}",
            archive.display()
        ))
    })?;
    fs::create_dir_all(directory)?;

    let process_id = std::process::id();

    let object = directory.join(format!(".rupple_runtime_{process_id}.o"));
    let partial_archive = directory.join(format!(".rupple_runtime_{process_id}.a"));

    fs::write(directory.join("rupple_runtime.h"), HOSTED_RUNTIME.header)?;

    let mut compile = Command::new(c_compiler());
    compile
        .arg("-O2")
        .arg("-c")
        .arg("-x")
        .arg("c")
        .arg("-I")
        .arg(directory)
        .arg("-o")
        .arg(&object)
        .arg("-")
        .stdin(Stdio::piped());

    let mut child = compile
        .spawn()
        .map_err(|error| tool_start_error("C compiler", error))?;

    child
        .stdin
        .take()
        .expect("stdin was configured as a pipe")
        .write_all(HOSTED_RUNTIME.source.as_bytes())?;

    let output = child.wait_with_output()?;

    if !output.status.success() {
        let _ = fs::remove_file(&object);

        return Err(Error::Toolchain(format!(
            "failed to compile the bundled Rupple runtime with {}:\n{}",
            c_compiler().display(),
            String::from_utf8_lossy(&output.stderr)
        )));
    }

    let mut archive_command = Command::new(env::var_os("AR").unwrap_or_else(|| "ar".into()));

    archive_command
        .arg("crs")
        .arg(&partial_archive)
        .arg(&object);

    run_tool(archive_command, "archiver")?;

    fs::remove_file(&object)?;

    fs::rename(&partial_archive, archive).map_err(|error| {
        Error::Toolchain(format!(
            "could not install runtime archive at {}: {error}",
            archive.display()
        ))
    })?;

    Ok(())
}

fn c_compiler() -> std::ffi::OsString {
    env::var_os("CC").unwrap_or_else(|| "cc".into())
}

fn run_tool(mut command: Command, tool_name: &str) -> Result<()> {
    let output = command
        .output()
        .map_err(|error| Error::Toolchain(format!("could not start {tool_name}: {error}")))?;

    if output.status.success() {
        return Ok(());
    }

    Err(Error::Toolchain(format!(
        "{tool_name} failed ({command:?}):\n{}",
        String::from_utf8_lossy(&output.stderr)
    )))
}

fn tool_start_error(tool_name: &str, error: std::io::Error) -> Error {
    Error::Toolchain(format!("could not start {tool_name}: {error}"))
}
