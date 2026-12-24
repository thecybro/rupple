use rupple_c_codegen::CodegenError;
use rupple_frontend::FrontendError;
use rupple_interpreter::EvalError;

#[derive(Debug, PartialEq)]
pub enum Error {
    Frontend(FrontendError),
    Interpreter(Box<EvalError>),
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
        Self::Interpreter(Box::new(error))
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
