//! Parse user commands and orchestrate the requested compilation action.

mod args;
mod driver;
mod compilation;
pub(super) mod output;

pub(crate) use args::Cli;
pub(crate) use driver::run_cli;
pub(crate) use compilation::Compilation;
