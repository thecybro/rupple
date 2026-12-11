//! Rupple's host-side entry points. The frontend owns loading and checking;
//! the experimental interpreter consumes only the resulting typed crate.

use std::{
    ffi::OsString,
    fs,
    io::Write,
    path::{Path, PathBuf},
};

pub use rupple_c_codegen::{CArtifacts, CCodegen, CodegenError};
use rupple_frontend::{checked_crate, DiagCtx, FrontendError};
pub use rupple_frontend::{
    ArithmeticOp, AssignOp, ComparisonOp, Diagnostic, FunctionId, ModuleId, SourceFile, SourceId,
    SourceLocation, SourceMap, Span, Spanned, Type, TypeDiagnostic, TypeError, TypedCrate,
    TypedExpr, TypedExprKind, TypedFunction, TypedModule, TypedStmt, TypedStmtKind, UnaryFixity,
    UnaryOp, Visibility,
};
pub use rupple_interpreter::{EvalError, Interpreter, Value};

mod provider;
mod stdlib;
mod toolchain;
use provider::{BundledStdProvider, FileSystemSource, InMemorySource};

const INFO: &str = concat!(env!("CARGO_PKG_NAME"), " v", env!("CARGO_PKG_VERSION"));

#[derive(Debug, PartialEq)]
pub enum Error {
    Frontend(FrontendError),
    Interpreter(EvalError),
    Io(String),
    Codegen(CodegenError),
    Toolchain(String),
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    None,
    Build(PathBuf),
    Run(PathBuf),
}

/// Load and check the file supplied as the first CLI argument, emit C, and link it.
/// The executable and intermediate Rupple C files are written under `./build`.
pub fn run() -> Result<()> {
    let action = Action::new()?;
    if action.is_none() {
        return Ok(());
    }

    let path = action.path().unwrap();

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
    // Codegen emits the application and Rupple std translation units. The
    // driver links them with a target-compatible runtime archive when required.
    let artifacts = CCodegen::generate(&typed_crate)?;
    let build_dir = Path::new("./build");
    fs::create_dir_all(build_dir)?;

    let application_c = build_dir.join("main.c");
    write_artifact(&application_c, &artifacts.application)?;

    let standard_library_c = if let Some(source) = artifacts.standard_library {
        let path = build_dir.join("rupple_std.c");
        write_artifact(&path, &source)?;
        Some(path)
    } else {
        None
    };
    if let Some(header) = artifacts.standard_header {
        write_artifact(&build_dir.join("rupple_std.h"), &header)?;
    }

    let executable = build_dir.join("main");

    if action.is_build() {
        toolchain::link_program(
            &executable,
            &application_c,
            standard_library_c.as_deref(),
            build_dir,
            CCodegen::has_runtime_in_std(&typed_crate),
        )
    } else {
        toolchain::run_program(
            &executable,
            &application_c,
            standard_library_c.as_deref(),
            build_dir,
            CCodegen::has_runtime_in_std(&typed_crate),
        )
    }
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

impl Action {
    fn new() -> Result<Action> {
        let mut args = std::env::args_os();
        let _program = args.next();
        let Some(arg) = args.next() else {
            println!("{INFO}");
            return Ok(Action::None);
        };

        if arg == OsString::from("build") {
            return Ok(Action::Build(fs::canonicalize(PathBuf::from(
                args.next()
                    .ok_or_else(|| Error::Toolchain("Expected a file to build".to_string()))?,
            ))?));
        } else if arg == OsString::from("run") {
            return Ok(Action::Run(fs::canonicalize(PathBuf::from(
                args.next()
                    .ok_or_else(|| Error::Toolchain("Expected a file to build".to_string()))?,
            ))?));
        }

        Ok(Action::Run(fs::canonicalize(PathBuf::from(arg))?))
    }

    fn is_none(&self) -> bool {
        matches!(*self, Action::None)
    }

    fn is_build(&self) -> bool {
        matches!(*self, Action::Build(_))
    }

    fn is_run(&self) -> bool {
        matches!(*self, Action::Run(_))
    }

    fn path(&self) -> Option<&PathBuf> {
        match self {
            Action::Build(p) => Some(&p),
            Action::Run(p) => Some(&p),
            _ => None,
        }
    }
}

fn report_diagnostics(diagnostics: &DiagCtx) {
    for diagnostic in diagnostics.diagnostics() {
        eprintln!("{}", diagnostic.render(diagnostics.source_map()));
    }
}

#[cfg(test)]
mod tests;
