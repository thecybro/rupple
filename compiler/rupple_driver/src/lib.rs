//! Rupple's compiler driver library.
//!
//! The CLI executable is a thin wrapper around [`run`]. Toolchain component
//! assembly is handled by repository tooling; the driver owns the user-facing
//! compilation workflow and consumes the selected installed sysroot.

mod cli;
mod dependency;
mod error;
mod library;
mod source;
mod toolchain;

pub(crate) use error::{Error, Result};

use crate::cli::run_cli;

pub fn run() {
    if let Err(error) = run_cli() {
        match error {
            Error::Toolchain(m) | Error::Io(m) => eprintln!("rupple: {m}"),
            other => eprintln!("rupple: {other:?}"),
        }
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests;
