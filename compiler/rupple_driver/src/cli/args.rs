use std::{
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
};

use crate::{Error, Result};

const INFO: &str = concat!("rupple v", env!("CARGO_PKG_VERSION"));

/// The overall state of the Cli regardless of what mode the user chose
/// For example, Parts stores the overall unique fields/values that the cli
/// parses/holds.
/// So u could get lets say sysroot that the user defined, without having to
/// know whether they chose to emit_c or not.
/// This is a convenient struct to let callers act based on individual arguments
/// passed by user, regardless of modes (None, Build, Run etc)
pub(crate) struct Parts<'a> {
    pub(crate) source: Option<&'a Path>,
    pub(crate) output: Option<&'a Path>,
    pub(crate) emit_c: bool,
    pub(crate) run: bool,
    pub(crate) sysroot: Option<&'a Path>,
    pub(crate) dependencies: &'a [PathBuf],
}

/// What the Cli could return to you
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cli {
    None,
    Build {
        source: PathBuf,
        output: Option<PathBuf>,
        sysroot: Option<PathBuf>,
        dependencies: Vec<PathBuf>,
    },
    Run {
        source: PathBuf,
        output: Option<PathBuf>,
        sysroot: Option<PathBuf>,
        dependencies: Vec<PathBuf>,
    },
    EmitC {
        source: PathBuf,
        output: Option<PathBuf>,
        sysroot: Option<PathBuf>,
        dependencies: Vec<PathBuf>,
    },

    BuildLibrary {
        source: PathBuf,
        output: PathBuf,
        crate_name: String,
        crate_id: String,
        dependencies: Vec<PathBuf>,
        sysroot: Option<PathBuf>,
    },
}

impl Cli {
    /// Initialize a new cli to parse the arguments user passed while launching this executable
    /// Like `rupple run main.rpl`; here this will parse and return
    /// ```text
    /// Cli::Run {
    ///     source: Some(main.rpl),
    ///     output: None, // this means user didn't give output path
    ///     sysroot: None,
    ///     dependencies: vec![] // empty vec
    /// }
    /// ```
    pub(crate) fn new() -> Result<Cli> {
        let mut args = std::env::args_os();
        let _program = args.next();
        let Some(first) = args.next() else {
            println!("{INFO}");
            return Ok(Cli::None);
        };

        // --version and -V both work
        if first == OsString::from("--version") || first == OsString::from("-V") {
            let verbose = match (args.next(), args.next()) {
                (None, None) => false,
                (Some(argument), None) if argument == OsString::from("--verbose") => true,
                _ => {
                    return Err(Error::Toolchain(
                        "expected `--version` or `--version --verbose`".to_owned(),
                    ));
                }
            };
            println!("rupple {}", env!("CARGO_PKG_VERSION"));
            if verbose {
                println!("host: {}", env!("RUPPLE_HOST_TARGET"));
            }
            return Ok(Cli::None);
        }

        if first == OsString::from("build-library") {
            return Self::new_library(args);
        }

        let (run_after_build, source_argument) = if first == OsString::from("build") {
            (false, args.next())
        } else if first == OsString::from("run") {
            (true, args.next())
        } else {
            (true, Some(first))
        };
        let source_argument = source_argument
            .ok_or_else(|| Error::Toolchain("expected a root source file".to_owned()))?;
        let source = fs::canonicalize(PathBuf::from(source_argument))?;

        let mut output = None;
        let mut sysroot = None;
        let mut dependencies = Vec::new();
        let mut emit_c = false;
        while let Some(argument) = args.next() {
            if argument == OsString::from("--emit-c") {
                emit_c = true;
            } else if argument == OsString::from("--sysroot") {
                if sysroot.is_some() {
                    return Err(Error::Toolchain(
                        "the sysroot may only be specified once".to_owned(),
                    ));
                }
                sysroot = Some(PathBuf::from(args.next().ok_or_else(|| {
                    Error::Toolchain("expected a path after --sysroot".to_owned())
                })?));
            } else if argument == OsString::from("--dependency") {
                dependencies.push(PathBuf::from(required_os_string(
                    &mut args,
                    "--dependency",
                )?));
            } else if argument == OsString::from("-o") || argument == OsString::from("--output") {
                if output.is_some() {
                    return Err(Error::Toolchain(
                        "the output path may only be specified once".to_owned(),
                    ));
                }
                output = Some(PathBuf::from(args.next().ok_or_else(|| {
                    Error::Toolchain("expected a path after --output".to_owned())
                })?));
            } else {
                return Err(Error::Toolchain(format!(
                    "unexpected command-line argument {:?}",
                    argument
                )));
            }
        }

        if emit_c {
            return Ok(Cli::EmitC {
                source,
                output,
                sysroot,
                dependencies,
            });
        }
        if run_after_build {
            Ok(Cli::Run {
                source,
                output,
                sysroot,
                dependencies,
            })
        } else {
            Ok(Cli::Build {
                source,
                output,
                sysroot,
                dependencies,
            })
        }
    }

    /// Parse the commands that come after if user entered `rupple build-library ..`
    /// This will require users to enter
    /// - library name (after --name flag)
    /// - crate/library id (after --id flag)
    /// - output directory for library (after --output or -o flag)
    /// but sysroot is optional here
    fn new_library(mut args: impl Iterator<Item = OsString>) -> Result<Self> {
        let source = args
            .next()
            .map(PathBuf::from)
            .ok_or_else(|| Error::Toolchain("missing library root source path".to_owned()))?;

        let source = fs::canonicalize(source)?;
        let mut output = None;
        let mut crate_name = None;
        let mut crate_id = None;
        let mut sysroot = None;
        let mut dependencies = Vec::new();

        while let Some(argument) = args.next() {
            if argument == OsString::from("--name") {
                crate_name = Some(required_string(&mut args, "--name")?);
            } else if argument == OsString::from("--id") {
                crate_id = Some(required_string(&mut args, "--id")?);
            } else if argument == OsString::from("--output") || argument == OsString::from("-o") {
                if output.is_some() {
                    return Err(Error::Toolchain(
                        "library output may only be specified once".to_owned(),
                    ));
                }
                output = Some(PathBuf::from(required_os_string(&mut args, "--output")?));
            } else if argument == OsString::from("--sysroot") {
                if sysroot.is_some() {
                    return Err(Error::Toolchain(
                        "the sysroot may only be specified once".to_owned(),
                    ));
                }
                sysroot = Some(PathBuf::from(required_os_string(&mut args, "--sysroot")?));
            } else if argument == OsString::from("--dependency") {
                dependencies.push(PathBuf::from(required_os_string(
                    &mut args,
                    "--dependency",
                )?));
            } else {
                return Err(Error::Toolchain(format!(
                    "unexpected library argument {:?}",
                    argument
                )));
            }
        }

        Ok(Self::BuildLibrary {
            source,
            output: output.ok_or_else(|| {
                Error::Toolchain("build-library requires -o <archive>".to_owned())
            })?,
            crate_name: crate_name.ok_or_else(|| {
                Error::Toolchain("build-library requires --name <crate-name>".to_owned())
            })?,
            crate_id: crate_id.ok_or_else(|| {
                Error::Toolchain("build-library requires --id <stable-id>".to_owned())
            })?,
            dependencies,
            sysroot,
        })
    }

    /// Get the state of the Cli and return unique fields as [`Parts`] regardless
    /// of what mode user has chosen
    pub(crate) fn parts(&self) -> Parts<'_> {
        match self {
            Cli::None | Cli::BuildLibrary { .. } => Parts {
                source: None,
                output: None,
                emit_c: false,
                run: false,
                sysroot: None,
                dependencies: &[],
            },
            Cli::Build {
                source,
                output,
                sysroot,
                dependencies,
            } => Parts {
                source: Some(source),
                output: output.as_deref(),
                emit_c: false,
                run: false,
                sysroot: sysroot.as_deref(),
                dependencies,
            },
            Cli::Run {
                source,
                output,
                sysroot,
                dependencies,
            } => Parts {
                source: Some(source),
                output: output.as_deref(),
                emit_c: false,
                run: true,
                sysroot: sysroot.as_deref(),
                dependencies,
            },
            Cli::EmitC {
                source,
                output,
                sysroot,
                dependencies,
            } => Parts {
                source: Some(source),
                output: output.as_deref(),
                emit_c: true,
                run: false,
                sysroot: sysroot.as_deref(),
                dependencies,
            },
        }
    }
}

/// Helper to enforce that we need a value after a certain flag
fn required_os_string(args: &mut impl Iterator<Item = OsString>, flag: &str) -> Result<OsString> {
    args.next()
        .ok_or_else(|| Error::Toolchain(format!("expected a value after {flag}")))
}

/// Helper to enforce that we need a valid string after a certain flag
fn required_string(args: &mut impl Iterator<Item = OsString>, flag: &str) -> Result<String> {
    required_os_string(args, flag)?
        .into_string()
        .map_err(|_| Error::Toolchain(format!("{flag} value must be valid UTF-8")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn library_command_requires_identity_and_output_and_accepts_dependencies() {
        let source = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
        let parsed = Cli::new_library(
            [
                source.into_os_string(),
                OsString::from("--name"),
                OsString::from("math"),
                OsString::from("--id"),
                OsString::from("math-1"),
                OsString::from("-o"),
                OsString::from("libmath.a"),
                OsString::from("--dependency"),
                OsString::from("libcore.a"),
            ]
            .into_iter(),
        )
        .unwrap();
        assert!(
            matches!(parsed, Cli::BuildLibrary { dependencies, .. } if dependencies == [PathBuf::from("libcore.a")])
        );
    }
}
