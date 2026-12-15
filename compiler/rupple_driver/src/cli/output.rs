use std::{
    io::Write,
    path::{Path, PathBuf},
};

use rupple_frontend::DiagCtx;

use crate::{Result, library::LibraryDependency, toolchain::Sysroot};

/// Write anything to a path;
/// This is mainly used to write one generated C translation unit at the caller-selected path.
pub(crate) fn write_artifact(path: &Path, contents: &str) -> Result<()> {
    let mut file = std::fs::File::create(path)?;
    file.write_all(contents.as_bytes())?;
    Ok(())
}

/// What path to choose(derived from source path) if user doesn't give output path
/// It also asks for whether or not user has asked to emit_c because if they have
/// Our output path is a C file(so we return a .c file with name same as user's file);
/// if they haven't, our output path is a binary, so we update extension to make it
/// a binary
pub(crate) fn default_output_path(source: &Path, emit_c: bool) -> PathBuf {
    if emit_c {
        source.with_extension("c")
    } else {
        // We need a .exe executable on windows, don't we?
        // I dont use windows, so I can't test it
        if cfg!(target_os = "windows") {
            source.with_extension(".exe")
        } else {
            source.with_extension("")
        }
    }
}

pub(crate) fn uses_sysroot_dependency(
    dependencies: &[LibraryDependency],
    sysroot: &Sysroot,
) -> bool {
    let Ok(sysroot_library_directory) = sysroot.target_library_directory().canonicalize() else {
        return false;
    };
    dependencies
        .iter()
        .any(|dependency| dependency.archive.parent() == Some(sysroot_library_directory.as_path()))
}

pub(crate) fn report_diagnostics(diagnostics: &DiagCtx) {
    for diagnostic in diagnostics.diagnostics() {
        eprintln!("{}", diagnostic.render(diagnostics.source_map()));
    }
}
