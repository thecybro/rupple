//! Resolve the installed Rupple toolchain prefix and its target-specific files.
//!
//! The sysroot is a distribution boundary: application builds may read its
//! standard-library/runtime artifacts, but do not install, update, or download
//! them. An explicit CLI path takes precedence, followed by `RUPPLE_SYSROOT`,
//! then the prefix inferred from the compiler executable's `bin/` location.

use std::{env, fs, path::PathBuf};

use crate::{Error, Result};

/// The system root for Rupple (typically home/<user>/.rupple/ on linux)
#[derive(Debug, Clone)]
pub(crate) struct Sysroot {
    root: PathBuf, // our sysroot (local/)

    // the target on any particular machine,
    // which is at local/lib/<target>
    // on my machine, it's local/bin/x86_64-unknown-linux-gnu
    // you might have something different
    // 
    // We use target directory to find the runtime libraries we
    // need to run on this machine, and since runtime code depends
    // on OS, we have one type of target for each machine
    // And maybe target can be different with our different compiler
    // versions as well.
    // 
    // Inside target, we store a .meta file so our driver/package manager
    // or whatever reading can know the exact compiler version, toolchain version,
    // and the target machine (and whatever else we put in there)
    // And the .a file is a pre-compiled library we will later statically link
    // while creating executable
    target: String,
}

impl Sysroot {
    /// How it resolves the sysroot (in short);
    /// 1. If user has given sysroot via cli? Use it cuz it's an override from user
    /// 2. If user hasn't given sysroot, check for RUPPLE_SYSROOT environment variable,
    ///    (which the user might have set (we don't)), use it if we found it.
    /// 3. If user didn't give + there's no RUPPLE_SYSROOT however;
    ///    we need to get to local in .rupple/toolchains/local;
    /// 
    ///    so, check for the executable (rupple)'s full path,
    ///    which should be in local/bin/rupple
    /// 
    ///    if that succeded, we go one step up (at local/bin)
    /// 
    ///     if that succeded, we go one more step up (at local)
    ///     which is our sysroot for the rupple and its libraries
    ///     etc
    ///     
    ///     if we are finally at local, we use it
    pub(crate) fn resolve(cli_root: Option<PathBuf>) -> Result<Self> {
        let root = if let Some(root) = cli_root {
            root
        } else if let Some(root) = env::var_os("RUPPLE_SYSROOT") {
            PathBuf::from(root)
        } else {
            let executable = env::current_exe().map_err(|error| {
                Error::Toolchain(format!("cannot locate the running compiler: {error}"))
            })?;
            let bin_directory = executable.parent().ok_or_else(|| {
                Error::Toolchain("compiler executable has no containing directory".to_owned())
            })?;
            let prefix = bin_directory.parent().ok_or_else(|| {
                Error::Toolchain("cannot infer compiler installation prefix".to_owned())
            })?;
            prefix.to_path_buf()
        };

        Ok(Self {
            root,
            target: env!("RUPPLE_HOST_TARGET").to_owned(),
        })
    }

    pub(crate) fn target_library_directory(&self) -> PathBuf {
        self.root.join("lib").join("rupple").join(&self.target)
    }

    pub(crate) fn runtime_archive(&self) -> PathBuf {
        self.target_library_directory().join("librupple_runtime.a")
    }

    /// Directory containing source crates installed with this toolchain.
    pub(crate) fn source_crate_directory(&self) -> PathBuf {
        self.root.join("share").join("rupple").join("crates")
    }

    /// Validate the compatibility stamp shared by installed sysroot artifacts.
    /// This is checked only when a dependency is resolved from this sysroot; local
    /// and package-manager-supplied archives remain independent of it.
    pub(crate) fn validate_toolchain_metadata(&self) -> Result<()> {
        let metadata_path = self
            .target_library_directory()
            .join("rupple-toolchain.meta");
        
        let metadata = fs::read_to_string(&metadata_path).map_err(|error| {
            Error::Toolchain(format!(
                "cannot read sysroot compatibility metadata at {}: {error}",
                metadata_path.display()
            ))
        })?;
        let expected_prefix = format!(
            "format=rupple-toolchain-v1\ncompiler={}\ntarget={}\n",
            env!("CARGO_PKG_VERSION"),
            env!("RUPPLE_HOST_TARGET")
        );
        if !metadata.starts_with(&expected_prefix) {
            return Err(Error::Toolchain(format!(
                "sysroot artifacts in {} do not match compiler version {} or target {}; rebuild/install matching toolchain components",
                self.root.display(),
                env!("CARGO_PKG_VERSION"),
                env!("RUPPLE_HOST_TARGET")
            )));
        }
        Ok(())
    }

    pub(crate) fn validate_primitive_header(&self) -> Result<()> {
        if !self.primitive_header().is_file() {
            return Err(Error::Toolchain(format!(
                "the Rupple primitive ABI header is missing at {}; install/build the matching toolchain component",
                self.primitive_header().display()
            )));
        }
        Ok(())
    }

    pub(crate) fn include_directory(&self) -> PathBuf {
        self.root.join("include")
    }

    pub(crate) fn primitive_header(&self) -> PathBuf {
        self.include_directory().join("ruppletype.h")
    }
}
