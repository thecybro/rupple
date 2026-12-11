//! Rupple's host-side entry points. The frontend owns loading and checking;
//! the experimental interpreter consumes only the resulting typed crate.

use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

pub use rupple_c_codegen::{CCodegen, CodegenError};
pub use rupple_frontend::{
    ArithmeticOp, AssignOp, ComparisonOp, Diagnostic, FunctionId, ModuleId, SourceFile, SourceId,
    SourceLocation, SourceMap, Span, Spanned, Type, TypeDiagnostic, TypeError, TypedCrate,
    TypedExpr, TypedExprKind, TypedFunction, TypedModule, TypedStmt, TypedStmtKind, UnaryFixity,
    UnaryOp, Visibility,
};
use rupple_frontend::{
    DiagCtx, FrontendError, LoadedSource, SourceLoadError, SourceLoadErrorKind, SourceProvider,
    checked_crate,
};
pub use rupple_interpreter::{EvalError, Interpreter, Value};

const INFO: &str = concat!(env!("CARGO_PKG_NAME"), " v", env!("CARGO_PKG_VERSION"));

#[derive(Debug, PartialEq)]
pub enum Error {
    Frontend(FrontendError),
    Interpreter(EvalError),
    Io(String),
    Codegen(CodegenError),
}

impl From<FrontendError> for Error {
    fn from(error: FrontendError) -> Self {
        Self::Frontend(error)
    }
}

impl From<EvalError> for Error {
    fn from(error: EvalError) -> Self {
        Self::Interpreter(error)
    }
}

impl From<CodegenError> for Error {
    fn from(error: CodegenError) -> Self {
        Self::Codegen(error)
    }
}

impl From<std::io::Error> for Error {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error.to_string())
    }
}

pub type Result<T> = std::result::Result<T, Error>;

struct FileSystemSource;

impl SourceProvider for FileSystemSource {
    fn load(
        &mut self,
        requested_path: &Path,
    ) -> std::result::Result<LoadedSource, SourceLoadError> {
        let path = std::fs::canonicalize(requested_path).map_err(|error| SourceLoadError {
            kind: if error.kind() == std::io::ErrorKind::NotFound {
                SourceLoadErrorKind::NotFound
            } else {
                SourceLoadErrorKind::Other
            },
            message: error.to_string(),
        })?;
        let text = std::fs::read_to_string(&path).map_err(|error| SourceLoadError {
            kind: if error.kind() == std::io::ErrorKind::NotFound {
                SourceLoadErrorKind::NotFound
            } else {
                SourceLoadErrorKind::Other
            },
            message: error.to_string(),
        })?;
        Ok(LoadedSource { path, text })
    }
}

struct InMemorySource {
    path: PathBuf,
    text: String,
}

impl SourceProvider for InMemorySource {
    fn load(
        &mut self,
        requested_path: &Path,
    ) -> std::result::Result<LoadedSource, SourceLoadError> {
        if requested_path != self.path {
            return Err(SourceLoadError {
                kind: SourceLoadErrorKind::NotFound,
                message: format!(
                    "no in-memory source available at {}",
                    requested_path.display()
                ),
            });
        }
        Ok(LoadedSource {
            path: self.path.clone(),
            text: self.text.clone(),
        })
    }
}

/// Load, check, and interpret the file supplied as the first CLI argument.
/// The interpreter logs each binding store/update and the `main` return value.
pub fn run() -> Result<()> {
    let mut args = std::env::args_os();
    let _program = args.next();
    let Some(path) = args.next() else {
        println!("{INFO}");
        return Ok(());
    };
    let path = PathBuf::from(path);
    let mut provider = FileSystemSource;
    let mut diagnostics = DiagCtx::new();
    let typed_crate = match checked_crate(&path, &mut provider, &mut diagnostics) {
        Ok(typed_crate) => typed_crate,
        Err(error) => {
            report_diagnostics(&diagnostics);
            return Err(Error::Frontend(error));
        }
    };
    // let _result = Interpreter::new().evaluate(&typed_crate)?;
    let _generated_c: String = CCodegen::generate(&typed_crate)?;

    let path = Path::new("./build/main.c");

    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }

    let mut file = std::fs::File::create(path)?;

    file.write_all(_generated_c.as_bytes())?;

    Ok(())
}

/// Run source already held in memory through the same frontend/interpreter path
/// used by [`run`]. Returns the `main` value so tests and embedding callers can
/// inspect program results without adding a print builtin to the language.
pub fn run_from_source(filename: &str, source: &str) -> Result<Value> {
    let path = PathBuf::from(filename);
    let mut provider = InMemorySource {
        path: path.clone(),
        text: source.to_owned(),
    };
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

fn report_diagnostics(diagnostics: &DiagCtx) {
    for diagnostic in diagnostics.diagnostics() {
        eprintln!("{}", diagnostic.render(diagnostics.source_map()));
    }
}

#[cfg(test)]
mod tests;
