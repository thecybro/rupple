//! Rupple's host-side entry points. The frontend owns loading and checking;
//! the experimental interpreter consumes only the resulting typed crate.

use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

pub use rupple_c_codegen::{CArtifacts, CCodegen, CodegenError};
pub use rupple_frontend::{
    ArithmeticOp, AssignOp, ComparisonOp, Diagnostic, FunctionId, ModuleId, SourceFile, SourceId,
    SourceLocation, SourceMap, Span, Spanned, Type, TypeDiagnostic, TypeError, TypedCrate,
    TypedExpr, TypedExprKind, TypedFunction, TypedModule, TypedStmt, TypedStmtKind, UnaryFixity,
    UnaryOp, Visibility,
};
use rupple_frontend::{DiagCtx, FrontendError, checked_crate};
pub use rupple_interpreter::{EvalError, Interpreter, Value};

mod provider;
mod stdlib;
use provider::{BundledStdProvider, FileSystemSource, InMemorySource};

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

/// Load, check, and interpret the file supplied as the first CLI argument.
/// The interpreter logs each binding store/update and the `main` return value.
pub fn run() -> Result<()> {
    let mut args = std::env::args_os();
    let _program = args.next();
    let Some(path) = args.next() else {
        println!("{INFO}");
        return Ok(());
    };
    let path = fs::canonicalize(PathBuf::from(path))?;
    let filesystem = FileSystemSource;
    let mut provider = BundledStdProvider::new(filesystem, &path);
    let mut diagnostics = DiagCtx::new();
    let typed_crate = match checked_crate(&path, &mut provider, &mut diagnostics) {
        Ok(typed_crate) => typed_crate,
        Err(error) => {
            report_diagnostics(&diagnostics);
            return Err(Error::Frontend(error));
        }
    };
    // let _result = Interpreter::new().evaluate(&typed_crate)?;
    // Codegen deliberately returns distinct translation units: application code,
    // Rupple std code, and (when required) the hosted C runtime are not merged.
    let artifacts = CCodegen::generate(&typed_crate)?;
    let build_dir = Path::new("./build");

    fs::create_dir_all(build_dir)?;
    write_artifact(&build_dir.join("main.c"), &artifacts.application)?;

    if let Some(source) = artifacts.standard_library {
        write_artifact(&build_dir.join("rupple_std.c"), &source)?;
    }
    if let Some(header) = artifacts.standard_header {
        write_artifact(&build_dir.join("rupple_std.h"), &header)?;
    }

    let has_runtime = CCodegen::has_runtime_in_std(&typed_crate);

    // Runtime assets belong to the compiler driver, not language codegen. The
    // driver writes the hosted runtime bundle only if std's typed module tree
    // actually declares an external C function.
    if has_runtime {
        write_artifact(
            &build_dir.join("rupple_runtime.c"),
            stdlib::HOSTED_RUNTIME.source,
        )?;
        write_artifact(
            &build_dir.join("rupple_runtime.h"),
            stdlib::HOSTED_RUNTIME.header,
        )?;
    }

    Ok(())
}

/// Run source already held in memory through the same frontend/interpreter path
/// used by [`run`]. Returns the `main` value so tests and embedding callers can
/// inspect program results without adding a print builtin to the language.
pub fn run_from_source(filename: &str, source: &str) -> Result<Value> {
    let path = PathBuf::from(filename);
    let in_memory = InMemorySource::new(path.clone(), source.to_owned());
    let mut provider = BundledStdProvider::new(in_memory, &path);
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

/// Create or replace one generated file with the contents returned by codegen.
/// The CLI owns artifact paths; the codegen crate only describes artifact contents.
fn write_artifact(path: &Path, contents: &str) -> Result<()> {
    let mut file = std::fs::File::create(path)?;
    file.write_all(contents.as_bytes())?;
    Ok(())
}

fn report_diagnostics(diagnostics: &DiagCtx) {
    for diagnostic in diagnostics.diagnostics() {
        eprintln!("{}", diagnostic.render(diagnostics.source_map()));
    }
}

#[cfg(test)]
mod tests;
