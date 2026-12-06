
use crate::{Span, Spanned, Diagnostic, ToDiagnostic, diagnostic_at};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LexError {
    InvalidCharacter(char),
    UnterminatedString(Option<char>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseError {
    InvalidStatementOutsideFunction(String),
    InvalidStatement(String),
    Eof(String),
    InvalidToken(String),
    Type(String),
    TokenExpected(String),
    NotAKeyword(String),
    KeywordNotSupported(String),
    UnsupportedConditionalStatement(String),
    StringToF64(String),
    StringToI64(String),
}

pub type LexDiagnostic = Spanned<LexError>;
pub type ParseDiagnostic = Spanned<ParseError>;

pub type LexResult<T> = std::result::Result<T, LexDiagnostic>;
pub type ParseResult<T> = std::result::Result<T, ParseDiagnostic>;

pub(super) fn lex_diagnostic(node: LexError, span: Span) -> LexDiagnostic {
    LexDiagnostic { node, span }
}

pub(super) fn parse_diagnostic(node: ParseError, span: Span) -> ParseDiagnostic {
    ParseDiagnostic { node, span }
}

/// Implements the `ToDiagnostic` trait for `LexDiagnostic`
/// which allows anything with instance of `LexDiagnostic` to 
/// call the `ToDiagnostic` methods on it
impl ToDiagnostic for LexDiagnostic {
    fn to_diagnostic(&self) -> Diagnostic {
        let (message, label) = match &self.node {
            LexError::InvalidCharacter(character) => (
                format!("invalid character `{character}`"),
                "character is not valid Rupple source",
            ),
            LexError::UnterminatedString(un_string) => {
                let msg = if let Some(u) = un_string {
                    format!("unterminated string literal `{u}`")
                } else {
                    "unterminated string literal".to_string()
                };
                (
                    msg,
                    "string starts here but is not terminated"
                )
            }
        };
        diagnostic_at(message, self.span, label)
    }
}

/// Implements the `ToDiagnostic` trait for `ParseDiagnostic`
/// which allows anything with instance of `ParseDiagnostic` to 
/// call the `ToDiagnostic` methods on it
impl ToDiagnostic for ParseDiagnostic {
    fn to_diagnostic(&self) -> Diagnostic {
        let message = match &self.node {
            ParseError::InvalidStatementOutsideFunction(token) => {
                format!("unexpected `{token}` outside a function")
            }
            ParseError::InvalidStatement(token) => {
                format!("invalid statement starting with `{token}`")
            }
            ParseError::Eof(message)
            | ParseError::InvalidToken(message)
            | ParseError::Type(message)
            | ParseError::TokenExpected(message)
            | ParseError::NotAKeyword(message)
            | ParseError::KeywordNotSupported(message)
            | ParseError::UnsupportedConditionalStatement(message) => message.clone(),
            ParseError::StringToF64(value) => format!("`{value}` is not a valid float"),
            ParseError::StringToI64(value) => format!("`{value}` is not a valid integer"),
        };

        diagnostic_at(message, self.span, "syntax error occured here")
    }
}