
use crate::{
    Diagnostic, LexDiagnostic, ParseDiagnostic,  ToDiagnostic, TypeDiagnostic,
    ModuleLoadError
};


#[derive(Debug, Clone, PartialEq)]
pub enum FrontendError {
    Lex(LexDiagnostic),
    Parse(ParseDiagnostic),
    ModuleLoad(ModuleLoadError),
    TypeCheck(TypeDiagnostic),
}

pub type Result<T> = std::result::Result<T, FrontendError>;


impl ToDiagnostic for FrontendError {
    fn to_diagnostic(&self) -> Diagnostic {
        match self {
            Self::Lex(error) => error.to_diagnostic(),
            Self::Parse(error) => error.to_diagnostic(),
            Self::ModuleLoad(error) => error.to_diagnostic(),
            Self::TypeCheck(error) => error.to_diagnostic(),
        }
    }
}

impl From<LexDiagnostic> for FrontendError {
    fn from(error: LexDiagnostic) -> FrontendError {
        FrontendError::Lex(error)
    }
}

impl From<ParseDiagnostic> for FrontendError {
    fn from(error: ParseDiagnostic) -> FrontendError {
        FrontendError::Parse(error)
    }
}

impl From<TypeDiagnostic> for FrontendError {
    fn from(error: TypeDiagnostic) -> FrontendError {
        FrontendError::TypeCheck(error)
    }
}
