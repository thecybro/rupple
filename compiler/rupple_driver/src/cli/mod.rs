//! Parse user commands and orchestrate the requested compilation action.

mod args;
mod compilation;
mod driver;
pub(super) mod output;

pub(crate) use args::Cli;
pub(crate) use compilation::Compilation;
pub(crate) use driver::run_cli;
