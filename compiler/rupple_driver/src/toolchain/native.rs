//! Host tool invocation for generic native artifacts.
//!
//! The compiler driver can compile generated C into a library archive and link an
//! application against caller-selected archives. Toolchain-component assembly
//! (copying std sources, compiling the native runtime, and installing metadata) is
//! owned by the repository bootstrap tool instead.

use std::{
    env,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use crate::{Error, Result, dependency::TemporaryArtifacts, toolchain::Sysroot};

/// Compile generated application C and link the supplied native archives in order.
pub(crate) fn link_program(
    output: &Path,
    c_source: &str,
    archives: &[PathBuf],
    sysroot: &Sysroot,
) -> Result<()> {
    let mut command = Command::new(c_compiler());
    command
        .arg("-I")
        .arg(sysroot.include_directory()) // local/include
        .arg("-x")
        .arg("c")
        .arg("-")
        .arg("-x")
        .arg("none")
        .args(archives)
        .arg("-o")
        .arg(output)
        .stdin(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = command
        .spawn()
        .map_err(|error| tool_start_error("C compiler/linker", error))?;
    child
        .stdin
        .take()
        .expect("stdin was configured as a pipe")
        .write_all(c_source.as_bytes())?;

    let result = child.wait_with_output()?;
    if result.status.success() {
        Ok(())
    } else {
        Err(Error::Toolchain(format!(
            "C compiler/linker failed ({command:?}):\n{}",
            String::from_utf8_lossy(&result.stderr)
        )))
    }
}

/// Link the application and run it with inherited terminal I/O.
pub(crate) fn run_program(
    output: &Path,
    c_source: &str,
    archives: &[PathBuf],
    sysroot: &Sysroot,
) -> Result<()> {
    link_program(output, c_source, archives, sysroot)?;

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

/// Compile one generated library C translation unit and archive its object file.
///
/// The caller supplies an existing output directory and an ABI include directory;
/// this routine does not create project build directories or discover dependencies.
pub(crate) fn build_library_archive(
    source: &str,
    archive: &Path,
    include_directory: &Path,
) -> Result<()> {
    let scratch = TemporaryArtifacts::new()?;
    let name = archive.with_extension("o");
    let object = scratch.path.join(
        name.file_name()
            .ok_or_else(|| Error::Toolchain("archive path has no filename".into()))?,
    );

    let mut compiler = Command::new(c_compiler());
    compiler
        .arg("-O2")
        .arg("-c")
        .arg("-x")
        .arg("c")
        .arg("-")
        .arg("-I")
        .arg(include_directory)
        .arg("-o")
        .arg(&object)
        .stdin(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = compiler
        .spawn()
        .map_err(|error| tool_start_error("C compiler", error))?;
    child
        .stdin
        .take()
        .expect("stdin was configured as a pipe")
        .write_all(source.as_bytes())?;
    let output = child.wait_with_output()?;
    if !output.status.success() {
        return Err(Error::Toolchain(format!(
            "failed to compile generated library C with {}:\n{}",
            c_compiler().display(),
            String::from_utf8_lossy(&output.stderr)
        )));
    }

    let mut archiver = Command::new(env::var_os("AR").unwrap_or_else(|| "ar".into()));
    archiver.arg("crs").arg(archive).arg(&object);
    run_tool(archiver, "archiver")?;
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
