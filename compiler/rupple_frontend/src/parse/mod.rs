mod ast;
mod error;
mod lexer;
mod parser;
mod token;

pub use error::*;
pub use lexer::*;
pub use parser::*;
pub use token::*;

// Raw syntax nodes are available inside the frontend crate so the semantic
// checker can consume them, but they are not part of the public frontend API.
pub(crate) use ast::*;

#[cfg(test)]
use crate::source::DiagCtx;

#[cfg(test)]
pub(crate) fn parse_source(name: impl Into<String>, source: &str) -> ParsedModule {
    let mut diag_ctx = DiagCtx::new();
    let source_id = diag_ctx.add_source(name, source);
    let tokens = Lexer::new(source, source_id)
        .lex()
        .expect("test source should lex");

    Parser::new(tokens, source_id)
        .parse_module()
        .expect("test source should parse")
}

#[derive(Debug, Clone)]
pub struct LexedOutput<'a> {
    pub tokens: Box<[Token<'a>]>,
}
