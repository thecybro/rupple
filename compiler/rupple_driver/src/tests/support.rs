use std::path::PathBuf;

use rupple_frontend::{DiagCtx, checked_crate};
use rupple_interpreter::{Interpreter, Value};

use crate::{Error, Result, cli::output::report_diagnostics, source::InMemorySource};

/// Run in-memory source through the frontend and experimental interpreter.
/// Returns `main`'s value for tests and embedding callers.
#[cfg(test)]
pub(crate) fn run_from_source(filename: &str, source: &str) -> Result<Value> {
    let path = PathBuf::from(filename);
    let mut provider = InMemorySource::new(path.clone(), source.to_owned());
    let mut diagnostics = DiagCtx::new();
    let typed_crate = match checked_crate(&path, &mut provider, &mut diagnostics) {
        Ok(typed_crate) => typed_crate,
        Err(error) => {
            report_diagnostics(&diagnostics);
            return Err(Error::Frontend(error));
        }
    };
    Ok(Interpreter::new().evaluate(&typed_crate)?)
}
