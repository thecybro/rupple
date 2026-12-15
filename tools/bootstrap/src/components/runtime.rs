use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

use crate::toolchain::{display_io, temporary_directory};

pub(super) fn compile_runtime(
    source_directory: &Path,
    include_directory: &Path,
    archive: &Path,
) -> Result<(), String> {
    let mut sources = Vec::new();
    collect_c_sources(source_directory, &mut sources)?;
    sources.sort();
    
    if sources.is_empty() {
        return Err(format!(
            "runtime source tree contains no C files: {}",
            source_directory.display()
        ));
    }

    let scratch = temporary_directory("rupple-runtime-build")?;
    let result = (|| {
        let compiler = env::var_os("CC").unwrap_or_else(|| "cc".into());
        let mut objects = Vec::with_capacity(sources.len());
        for (index, source) in sources.iter().enumerate() {
            let object = scratch.join(format!("runtime-{index}.o"));
            let output = Command::new(&compiler)
                .arg("-O2")
                .arg("-c")
                .arg(source)
                .arg("-I")
                .arg(source_directory)
                .arg("-I")
                .arg(include_directory)
                .arg("-o")
                .arg(&object)
                .output()
                .map_err(|error| {
                    format!(
                        "could not start C compiler {}: {error}",
                        Path::new(&compiler).display()
                    )
                })?;
            if !output.status.success() {
                return Err(format!(
                    "C compiler failed to build {} (status {}):\\n{}",
                    source.display(),
                    output.status,
                    String::from_utf8_lossy(&output.stderr)
                ));
            }
            objects.push(object);
        }

        let partial_archive = scratch.join("librupple_runtime.a");
        let archiver = env::var_os("AR").unwrap_or_else(|| "ar".into());
        let output = Command::new(&archiver)
            .arg("crs")
            .arg(&partial_archive)
            .args(&objects)
            .output()
            .map_err(|error| {
                format!(
                    "could not start archiver {}: {error}",
                    Path::new(&archiver).display()
                )
            })?;
        if !output.status.success() {
            return Err(format!(
                "archiver failed to build {} (status {}):\\n{}",
                archive.display(),
                output.status,
                String::from_utf8_lossy(&output.stderr)
            ));
        }

        fs::copy(&partial_archive, archive).map_err(display_io)?;
        Ok(())
    })();
    let cleanup = fs::remove_dir_all(&scratch).map_err(display_io);
    result?;
    cleanup?;
    Ok(())
}

/// Collect every C implementation below the runtime root. Headers and other
/// supporting files are copied separately and are not compilation inputs.
fn collect_c_sources(directory: &Path, sources: &mut Vec<PathBuf>) -> Result<(), String> {
    for entry in fs::read_dir(directory).map_err(display_io)? {
        let entry = entry.map_err(display_io)?;
        let path = entry.path();
        let kind = entry.file_type().map_err(display_io)?;
        if kind.is_dir() {
            collect_c_sources(&path, sources)?;
        } else if kind.is_file() && path.extension().is_some_and(|extension| extension == "c") {
            sources.push(path);
        } else if !kind.is_file() {
            return Err(format!(
                "unsupported file in runtime source tree: {}",
                path.display()
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn runtime_compilation_discovers_nested_c_files_but_not_headers() {
        let directory = env::temp_dir().join(format!(
            "rupple-runtime-sources-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let nested = directory.join("platform");
        fs::create_dir_all(&nested).unwrap();
        let top_level_source = directory.join("entry.c");
        let nested_source = nested.join("host.c");
        fs::write(&top_level_source, "").unwrap();
        fs::write(&nested_source, "").unwrap();
        fs::write(directory.join("runtime.h"), "").unwrap();

        let mut sources = Vec::new();
        collect_c_sources(&directory, &mut sources).unwrap();
        sources.sort();

        assert_eq!(sources, vec![top_level_source, nested_source]);
        fs::remove_dir_all(directory).unwrap();
    }
}
