use super::{
    LexedOutput, ParsedModule, RawExpr, RawExprKind, RawFunctionParameter, RawStmt, RawStmtKind,
    Token,
};
use crate::language::{
    ArithmeticOp, AssignOp, ComparisonOp, Keyword, TokenKind, Type, UnaryFixity, UnaryOp,
};
use crate::module::Visibility;
use crate::source::{SourceId, span, spanned};
use crate::{RawItem, RawItemKind};

#[derive(Debug)]
pub struct Parser<'a> {
    tokens: Box<[Token<'a>]>,
    source_id: SourceId,
    position: usize,
}

use super::{ParseError, ParseResult, parse_diagnostic};

/// Public methods for the parser
impl<'a> Parser<'a> {
    /// The method that the caller needs to first call by passing a vector of
    /// tokens to later parse those tokens
    ///
    /// Initialize the parser
    pub fn new(output: LexedOutput<'a>, source_id: SourceId) -> Self {
        Self {
            tokens: output.tokens,
            source_id,
            position: 0,
        }
    }

    /// Create an ast by calling the entry point parser function, which later
    /// leads to a recursive calling between itself, add operations parser,
    /// multiplication parser and primary parser which calls the add/multiplication
    /// parser or simply returns a number or identifier/variable by pattern matching
    pub(crate) fn parse_module(&mut self) -> ParseResult<ParsedModule> {
        let mut items = vec![];

        // Loop over the tokens and parse the statements until we reach
        // the end of the tokens
        loop {
            // Here; even though .is_at_end() already return `true`
            // if the current token is Eof, we have to check for it
            // explicitly to be able to consume it as well; which
            // would be a hazard if we consumed when there are no more tokens
            //
            // So we check for eof to consume it and then break
            if self.take_if(TokenKind::Eof) || self.is_at_end() {
                break;
            }

            items.push(self.parse_item()?)
        }

        // If somehow we didn't reach the end (which is unlikely cuz
        // the loop above ensures it runs until we reach the end)
        // But still, we aren't losing anything by keeping this,
        // are we?
        if !self.is_at_end() {
            return Err(parse_diagnostic(
                ParseError::InvalidToken(self.current()?.lexeme.to_string()),
                self.current()?.span,
            ));
        }

        // println!("{items:#?}");

        Ok(ParsedModule {
            source: self.source_id,
            items: items.into_boxed_slice(),
        })
    }
}

/// Private parsing methods for statements
impl<'a> Parser<'a> {
    /// Look at the tokens we have just gotten and see if we have any keywords
    /// in it, if we found any, call the respective parser to parse that keyword's
    /// section.
    ///
    /// Note that it returns after parsing the code/tokens associated with that statement
    /// like for example in the following code, if our position is 0, it will parse the
    /// let statement and then return, it won't parse the if statement
    ///
    /// ```text
    /// let x = a + b
    /// if x > 10 {
    ///     // do something
    /// }
    /// ```
    fn parse_item(&mut self) -> ParseResult<RawItem> {
        let start = self.current()?.span.start;
        let visibility = if self.take_if(TokenKind::Keyword(Keyword::Pub)) {
            Visibility::Public
        } else {
            Visibility::Private
        };

        let current = self.current()?;
        match current.kind {
            TokenKind::Keyword(Keyword::Mod) => {
                self.advance()?;
                let module = *self.expect_identifier()?;

                let end = self.expect_semicolon()?.span.end;

                let name = spanned(module.lexeme.to_string(), module.span);

                Ok(spanned(
                    RawItemKind::ModuleDecl { name, visibility },
                    span(self.source_id, start, end),
                ))
            }
            TokenKind::Keyword(Keyword::Fn) => self.parse_function_item(visibility, start),
            TokenKind::Keyword(Keyword::Extern) => {
                self.parse_external_function_item(visibility, start)
            }
            _ => Err(parse_diagnostic(
                ParseError::InvalidStatementOutsideFunction(current.lexeme.to_string()),
                span(self.source_id, start, current.span.end),
            )),
        }
    }

    fn parse_statement(&mut self) -> ParseResult<RawStmt> {
        let current = self.current()?;
        match current.kind {
            TokenKind::Keyword(Keyword::Let) => self.parse_let_stmt(),
            TokenKind::Keyword(Keyword::If) => self.parse_if_stmt(),
            TokenKind::Keyword(Keyword::While) => self.parse_while_stmt(),
            TokenKind::Keyword(Keyword::Return) => self.parse_return_stmt(),
            TokenKind::Identifier if self.peek_assign_operator().is_some() => {
                self.parse_assign_stmt()
            }
            TokenKind::Identifier => self.parse_expression_stmt(),
            _ => Err(parse_diagnostic(
                ParseError::InvalidStatement(current.lexeme.to_string()),
                current.span,
            )),
        }
    }

    /// Function parser
    /// A function statement is the declaration/implementation of a function; not the call to it.
    /// For example (statement)
    /// ```text
    /// // public function
    /// pub fn add_one(a: int) -> int {
    ///     return a + 1
    /// }
    ///
    /// // private function
    /// fn add_one(a: int) -> int {
    ///     return a + 1
    /// }
    /// ```
    ///
    /// The function expression looks like this
    /// ```text
    ///
    /// let x = add_one(1)
    /// ```
    fn parse_external_function_item(
        &mut self,
        visibility: Visibility,
        start: usize,
    ) -> ParseResult<RawItem> {
        self.expect_keyword(Keyword::Extern)?;
        let abi = self.expect(TokenKind::StringLiteral)?;
        if abi.lexeme != "\"C\"" {
            return Err(parse_diagnostic(
                ParseError::InvalidToken(format!("unsupported foreign ABI {}", abi.lexeme)),
                abi.span,
            ));
        }
        self.expect_keyword(Keyword::Fn)?;

        let ident = *self.expect_identifier()?;
        self.expect(TokenKind::LParen)?;
        let parameters = self
            .parse_comma_separated(|parser| {
                let param = *parser.expect_identifier()?;
                parser.expect(TokenKind::Colon)?;
                let data_type = parser.expect_type()?;
                Ok(RawFunctionParameter {
                    name: spanned(param.lexeme.to_string(), param.span),
                    data_type,
                })
            })?
            .into_boxed_slice();

        let return_type = if self.take_if(TokenKind::Arrow) {
            self.expect_type()?
        } else {
            Type::Unit
        };
        let end = self.expect_semicolon()?.span.end;

        Ok(spanned(
            RawItemKind::ExternalCFunction {
                name: spanned(ident.lexeme.to_string(), ident.span),
                visibility,
                parameters,
                return_type,
            },
            span(self.source_id, start, end),
        ))
    }

    fn parse_function_item(
        &mut self,
        visibility: Visibility,
        start: usize,
    ) -> ParseResult<RawItem> {
        self.expect_keyword(Keyword::Fn)?;

        let ident = *self.expect_identifier()?;

        self.expect(TokenKind::LParen)?;

        let parameters = self
            .parse_comma_separated(|parser| {
                let param = *parser.expect_identifier()?;

                parser.expect(TokenKind::Colon)?;

                let data_type = parser.expect_type()?;

                let spanned_name = spanned(param.lexeme.to_string(), param.span);

                Ok(RawFunctionParameter {
                    name: spanned_name,
                    data_type,
                })
            })?
            .into_boxed_slice();

        let mut return_type = Type::Unit;
        if self.take_if(TokenKind::Arrow) {
            return_type = self.expect_type()?;
        }

        self.expect(TokenKind::LBrace)?;

        let mut body = Vec::new();

        while !self.at(TokenKind::RBrace) {
            if self.is_at_end() {
                return Err(parse_diagnostic(
                    ParseError::TokenExpected("}".to_string()),
                    self.current()?.span,
                ));
            }

            body.push(self.parse_statement()?);
        }
        let end = self.expect(TokenKind::RBrace)?.span.end;

        let spanned_name = spanned(ident.lexeme.to_string(), ident.span);

        Ok(spanned(
            RawItemKind::Function {
                name: spanned_name,
                visibility,
                parameters,
                return_type,
                body: body.into_boxed_slice(),
            },
            span(self.source_id, start, end),
        ))
    }

    /// Parse the statement if it starts with let
    fn parse_let_stmt(&mut self) -> ParseResult<RawStmt> {
        let keyword_start = self.expect_keyword(Keyword::Let)?.span.start;

        let mut mutable = false;
        if self.take_if(TokenKind::Keyword(Keyword::Mut)) {
            mutable = true
        }
        let identifier = *self.expect_identifier()?;

        let mut annotation = None;
        if self.take_if(TokenKind::Colon) {
            annotation = Some(self.expect_type()?)
        }

        self.expect(TokenKind::Equals)?;

        let expression = self.parse_expression()?;

        let sem_end = self.expect_semicolon()?.span.end;

        let identifier = spanned(identifier.lexeme.to_string(), identifier.span);

        Ok(spanned(
            RawStmtKind::Let {
                identifier,
                mutable,
                annotation,
                expression,
            },
            span(self.source_id, keyword_start, sem_end),
        ))
    }

    /// Parse the statement if it starts with an identifier
    /// which is likely to be an assignment statement
    fn parse_assign_stmt(&mut self) -> ParseResult<RawStmt> {
        let identifier = *self.expect_identifier()?; // Consume the identifier

        let operator = self.expect_assign_operator()?;

        let expression = self.parse_expression()?;

        let sem_end = self.expect_semicolon()?.span.end;

        let span = span(self.source_id, identifier.span.start, sem_end);

        let identifier = spanned(identifier.lexeme.to_string(), identifier.span);

        Ok(spanned(
            RawStmtKind::Assign {
                identifier,
                operator,
                expression,
            },
            span,
        ))
    }

    /// If and while statements have same 2 things: a conditional expression and
    /// a code block, so they can be parsed in the same way
    ///
    /// Parse the section of the tokens that come under the if statement
    fn parse_if_stmt(&mut self) -> ParseResult<RawStmt> {
        self.parse_condition_stmt(Keyword::If)
    }

    /// Parse the section that the while loop should cover
    fn parse_while_stmt(&mut self) -> ParseResult<RawStmt> {
        self.parse_condition_stmt(Keyword::While)
    }

    /// Parse the statements starting with return
    /// # Example:
    /// ```text
    /// fn main() -> int {
    ///     return 1 // return statement
    /// }
    /// ```
    fn parse_return_stmt(&mut self) -> ParseResult<RawStmt> {
        let keyword_start = self.expect_keyword(Keyword::Return)?.span.start;

        let sem_end: usize;
        let value = match self.parse_expression() {
            Ok(val) => {
                sem_end = self.expect_semicolon()?.span.end;

                val
            }
            _ => {
                sem_end = self.expect_semicolon()?.span.end;

                spanned(
                    RawExprKind::Unit,
                    span(self.source_id, sem_end - 1, sem_end),
                )
            }
        };

        Ok(spanned(
            RawStmtKind::Return(value),
            span(self.source_id, keyword_start, sem_end),
        ))
    }

    /// Parse the expression statements
    /// # Example
    /// ```text
    /// // this is treated as an expression statement because this is standalone
    /// x++;
    ///
    /// // this (x++) is treated as a normal expression because it is part of a
    /// // statement
    /// let y = x++;
    /// ```
    ///
    /// Note that not all expressions are valid expression statements
    fn parse_expression_stmt(&mut self) -> ParseResult<RawStmt> {
        if self.at(TokenKind::Identifier) {
            let expr = self.parse_expression()?;

            let sem = *self.expect_semicolon()?;

            let span = span(self.source_id, expr.span.start, sem.span.end);

            Ok(spanned(RawStmtKind::Expression(expr), span))
        } else {
            Err(parse_diagnostic(
                ParseError::TokenExpected("foo/identifier".to_string()),
                self.current()?.span,
            ))
        }
    }
}

/// Private parsing methods for expressions
impl<'a> Parser<'a> {
    /// Start the parsing by calling the operation parser with least precedence;
    /// here, we called conditional cuz binary operations need to be done before
    /// conditional operations
    fn parse_expression(&mut self) -> ParseResult<RawExpr> {
        self.parse_comparison()
    }

    /// Since we need to make sure to parse the binary operations if there are any,
    /// we call them from inside the conditional parser
    ///
    /// If there are any binary operators, we would get binary tree,
    /// and if there are no binary operators, we would just get the identifiers or
    /// numbers
    fn parse_comparison(&mut self) -> ParseResult<RawExpr> {
        // get the expression to put at the left of the conditional operator
        let mut left = self.parse_addition()?;

        // If we haven't reached EOF yet (which is indicated by Ok()), check if
        // there are any conditional operators, if there are, get the operator
        // and move forward, if not, break the loop and just return the binary tree
        // or identifier or number we had gotten from the first time we called
        // self.parse_addition()?;
        while let Ok(current) = self.current() {
            let operator = match current.kind {
                TokenKind::EqualsEquals => ComparisonOp::IsEqualTo,
                TokenKind::GreaterThan => ComparisonOp::IsGreaterThan,
                TokenKind::LessThan => ComparisonOp::IsLessThan,
                TokenKind::GreaterOrEquals => ComparisonOp::IsGreaterOrEqualTo,
                TokenKind::LessOrEquals => ComparisonOp::IsLessOrEqualTo,
                TokenKind::NotEquals => ComparisonOp::IsNotEqualTo,
                _ => break,
            };

            // We reaching this line means we have gotten a comparison operator,
            // so consume it
            self.advance()?;

            // Now parse the right hand side expression (which will give either a
            // number or identifier or a binary)
            let right = self.parse_addition()?;

            let span = span(self.source_id, left.span.start, right.span.end);

            left = spanned(
                RawExprKind::Comparison {
                    left: Box::new(left),
                    operator,
                    right: Box::new(right),
                },
                span,
            );
        }
        Ok(left)
    }

    ///
    /// Since multiplication/division has higher precedence, we call parse_multiplication()
    /// to check if we have any multiplication/division operation, if there is any, it will
    /// set the return value in left expression
    ///
    /// If we haven't reached the end of file yet; meaning we still get the current token,
    /// we will look for plus/minus operator and then consume it (it's just the increase in
    /// our current positino actually).
    /// And then we will call the parse_multiplication() to do the operation again and set it
    /// in the right operation by putting plus/minus operator in between.
    ///
    /// The reason we dont have to check if there are still tokens left after consuming the operator
    /// is that; the parse_multiplication() already does that internally
    ///
    fn parse_addition(&mut self) -> ParseResult<RawExpr> {
        let mut left = self.parse_multiplication()?;

        while let Ok(token) = self.current() {
            let operator = match token.kind {
                TokenKind::Plus => ArithmeticOp::Add,
                TokenKind::Minus => ArithmeticOp::Subtract,
                _ => break,
            };

            self.advance()?;
            let right = self.parse_multiplication()?;

            let span = span(self.source_id, left.span.start, right.span.end);

            left = spanned(
                RawExprKind::Arithmetic {
                    left: Box::new(left),
                    operator,
                    right: Box::new(right),
                },
                span,
            );
        }

        Ok(left)
    }

    /// If there is multiplication of division operator in the remaining tokens,
    /// parse them and return the parsed expression
    fn parse_multiplication(&mut self) -> ParseResult<RawExpr> {
        /*
         * Call parse_unary() to get the numbers/identifiers
         * or a binary (either containing numbers/identifiers or other binaries)
         */
        let mut left = self.parse_unary()?;

        while let Ok(token) = self.current() {
            let operator = match token.kind {
                TokenKind::Slash => ArithmeticOp::Divide,
                TokenKind::Star => ArithmeticOp::Multiply,
                _ => break,
            };

            /*
             * Consume the operator and call again to get the right numbers/identifiers
             * or a binary
             */
            self.advance()?;
            let right = self.parse_unary()?;

            let span = span(self.source_id, left.span.start, right.span.end);

            left = spanned(
                RawExprKind::Arithmetic {
                    left: Box::new(left),
                    operator,
                    right: Box::new(right),
                },
                span,
            );
        }
        Ok(left)
    }

    /// Parse and return unary expressions if present
    /// # Example
    /// `x++`
    /// `+x` etc
    fn parse_unary(&mut self) -> ParseResult<RawExpr> {
        // We check for prefix unary operator first cuz they have higher
        // precedence than postfix ones
        if let Some(operator) = self.current_prefix_operator() {
            let consumed_operator = *self.advance()?;

            let operand = self.parse_unary()?;

            let span = span(
                self.source_id,
                consumed_operator.span.start,
                operand.span.end,
            );

            return Ok(spanned(
                RawExprKind::Unary {
                    operator,
                    operand: Box::new(operand),
                    fixity: UnaryFixity::Prefix,
                },
                span,
            ));
        }
        self.parse_postfix()
    }

    /// Parse postfix unary operators/operands if present and return expression
    fn parse_postfix(&mut self) -> ParseResult<RawExpr> {
        let mut operand = self.parse_primary()?;

        while let Some(current) = self.current_kind() {
            let operator = match current {
                TokenKind::PlusPlus => UnaryOp::Increment,
                TokenKind::MinusMinus => UnaryOp::Decrement,
                _ => break,
            };

            let source_id = self.source_id;
            let consumed_operator = self.advance()?;

            let span = span(source_id, operand.span.start, consumed_operator.span.end);

            operand = spanned(
                RawExprKind::Unary {
                    operator,
                    operand: Box::new(operand),
                    fixity: UnaryFixity::Postfix,
                },
                span,
            );
        }

        Ok(operand)
    }

    /// This is the actual fundamental function that identifies what we have and returns
    /// numbers or identifiers or expressions by pattern matching
    /// Others just indirectly call it and add respective operators;
    /// they dont do the underlying work
    fn parse_primary(&mut self) -> ParseResult<RawExpr> {
        let token = self.current()?;

        let token_span = span(self.source_id, token.span.start, token.span.end);

        match token.kind {
            TokenKind::IntegerLiteral => {
                if let Some(integer) = parse_to_i64(token.lexeme) {
                    self.advance()?;
                    Ok(spanned(RawExprKind::Integer(integer), token_span))
                } else {
                    Err(parse_diagnostic(
                        ParseError::StringToI64(token.lexeme.to_string()),
                        token_span,
                    ))
                }
            }
            TokenKind::FloatLiteral => {
                if let Some(float) = parse_to_f64(token.lexeme) {
                    self.advance()?;
                    Ok(spanned(RawExprKind::Float(float), token_span))
                } else {
                    Err(parse_diagnostic(
                        ParseError::StringToF64(token.lexeme.to_string()),
                        token_span,
                    ))
                }
            }
            TokenKind::StringLiteral => Ok(spanned(
                RawExprKind::String(self.advance()?.lexeme.to_string()),
                token_span,
            )),
            TokenKind::BooleanLiteral(boolean_val) => {
                self.advance()?;
                Ok(spanned(RawExprKind::Boolean(boolean_val), token_span))
            }
            TokenKind::Identifier => {
                let identifier = *self.advance()?;
                let mut path = vec![spanned(identifier.lexeme.to_string(), identifier.span)];

                while self.current_kind() == Some(TokenKind::DoubleColon) {
                    self.advance()?;
                    let segment = *self.expect_identifier()?;
                    path.push(spanned(segment.lexeme.to_string(), segment.span));
                }

                if self.current_kind() != Some(TokenKind::LParen) {
                    if path.len() == 1 {
                        return Ok(spanned(
                            RawExprKind::Identifier(identifier.lexeme.to_string()),
                            token_span,
                        ));
                    }
                    return Err(parse_diagnostic(
                        ParseError::TokenExpected(
                            "Expected '(' after qualified function path".to_string(),
                        ),
                        self.current()?.span,
                    ));
                }

                self.advance()?; // '('
                let arguments = self
                    .parse_comma_separated(|parser| parser.parse_expression())?
                    .into_boxed_slice();

                Ok(spanned(
                    RawExprKind::FunctionCall {
                        path: path.into_boxed_slice(),
                        arguments,
                    },
                    span(self.source_id, token_span.start, self.previous()?.span.end),
                ))
            }
            /*
             * This is the start of other expression inclosed in () so we have to consume the (
             * and parse the expression again, which will not touch the closing parenthesis ),
             * so we have to consume the closing parenthesis ) if we encountered it, consume it
             * and return the expression; indicating success.
             *
             * If we didn't encounter the closing parenthesis, we return error saying we expected
             * a closing parenthesis
             */
            TokenKind::LParen => {
                self.advance()?;

                // Parse the expression inside (
                let mut expr = self.parse_expression()?;

                if self.is_at_end() {
                    return Err(parse_diagnostic(
                        ParseError::TokenExpected(")".to_string()),
                        token_span,
                    ));
                }

                if self.current_kind() != Some(TokenKind::RParen) {
                    return Err(parse_diagnostic(
                        ParseError::TokenExpected(")".to_string()),
                        token_span,
                    ));
                }

                // We now consume the ) and mark it as the end of this expression
                let end = self.advance()?.span.end;

                expr.span = span(self.source_id, token_span.start, end);

                Ok(expr)
            }
            _ => Err(parse_diagnostic(
                ParseError::InvalidToken(token.lexeme.to_string()),
                token_span,
            )),
        }
    }
}

/// Major complimentary helpers method that do much of the work
impl<'a> Parser<'a> {
    fn parse_comma_separated<T, F>(
        &mut self,
        // The method to call to parse the item
        mut parse_item: F,
    ) -> ParseResult<Vec<T>>
    where
        F: FnMut(&mut Self) -> ParseResult<T>,
    {
        let mut items = Vec::new();

        // We do take_if() instead of at() because we want to consume and return if
        // we are already at )
        //
        // Another reason for us to take RParen instead of returning/letting the caller
        // consume is that the caller calls this method only if they have already found/consumed
        // LParen, so we dont make them think whether or not this method has finished parsing or not
        //
        // We always finish everything inside (), consume the last ) and only return
        if self.take_if(TokenKind::RParen) {
            return Ok(items);
        }

        loop {
            items.push(parse_item(self)?);

            if self.take_if(TokenKind::RParen) {
                break;
            }

            self.expect(TokenKind::Comma)?;
            // } is allowed after comma ,
        }

        Ok(items)
    }

    /// Parse any code block typically enclosed between {}}
    fn parse_block(&mut self) -> ParseResult<Box<[RawStmt]>> {
        // The block needs to start with a {
        self.expect(TokenKind::LBrace)?;

        let mut stmts = Vec::new();

        // Keep going until we get the stop kind or }
        while !self.at(TokenKind::RBrace) {
            if self.is_at_end() {
                return Err(parse_diagnostic(
                    ParseError::TokenExpected("}".to_string()),
                    self.current()?.span,
                ));
            }

            stmts.push(self.parse_statement()?);
        }

        // We must get a } or stop_kind after we have finished parsing a block
        self.expect(TokenKind::RBrace)?;

        Ok(stmts.into_boxed_slice())
    }

    fn parse_condition_stmt(&mut self, keyword: Keyword) -> ParseResult<RawStmt> {
        let consumed_span = self.expect_keyword(keyword)?.span;
        let consumed_start = consumed_span.start;

        match keyword {
            Keyword::If => Ok(RawStmt {
                node: RawStmtKind::If {
                    condition: self.parse_expression()?,
                    body: self.parse_block()?,
                },
                span: span(self.source_id, consumed_start, self.previous()?.span.end),
            }),

            Keyword::While => Ok(RawStmt {
                node: RawStmtKind::While {
                    condition: self.parse_expression()?,
                    body: self.parse_block()?,
                },
                span: span(self.source_id, consumed_start, self.previous()?.span.end),
            }),

            _ => Err(parse_diagnostic(
                ParseError::UnsupportedConditionalStatement(
                    "conditional statement (eg: if, while etc)".to_string(),
                ),
                consumed_span,
            )),
        }
    }
}

/// General token helper methods
impl<'a> Parser<'a> {
    /// Returns `true` if we are currently at the end
    fn is_at_end(&self) -> bool {
        self.position >= self.tokens.len() || self.current_kind() == Some(TokenKind::Eof)
    }

    /// Get the current but give None if there's non (eof)
    fn current_opt(&self) -> Option<&Token<'a>> {
        self.tokens.get(self.position)
    }

    /// Returns current token if present; error if not
    ///
    /// Maybe it has been caused by some issue somewhere
    /// but this currently checks if we have gotten an Eof
    /// token with 0 span; throws an error because we are
    /// not supposed to get Eof
    fn current(&self) -> ParseResult<&Token<'a>> {
        self.current_opt().ok_or(parse_diagnostic(
            ParseError::Eof("reached end of file!".to_string()),
            span(self.source_id, 0, 0),
        ))
    }

    /// Returns the kind of current token
    fn current_kind(&self) -> Option<TokenKind> {
        self.current_opt().map(|token| token.kind)
    }

    /// Returns next token without consuming if present
    fn peek_opt(&self) -> Option<&Token<'a>> {
        self.tokens.get(self.position + 1)
    }

    /// Returns kind of next token without consuming if present
    fn peek_kind(&self) -> Option<TokenKind> {
        self.peek_opt().map(|token| token.kind)
    }

    /// Returns previous token if present;
    ///
    /// If we are already past the end of file
    /// Confirmed if there is no token even in the
    /// previous position; then something has gone
    /// wrong; so panicing for now
    fn previous(&self) -> ParseResult<&Token<'a>> {
        match self.prev_opt() {
            Some(tk) => Ok(tk),
            _ => panic!("reached end of file too early"),
        }
    }

    /// Returns previous token if present; None if not
    fn prev_opt(&self) -> Option<&Token<'a>> {
        self.tokens.get(self.position - 1)
    }

    /// Are we at this tokenkind? True if yes
    fn at(&self, kind: TokenKind) -> bool {
        self.current_kind() == Some(kind)
    }

    /// Advance/consume if the current kind is this
    fn take_if(&mut self, kind: TokenKind) -> bool {
        if self.at(kind) {
            self.position += 1;
            true
        } else {
            false
        }
    }

    /// Consume (advance the cursor) the current token
    fn advance(&mut self) -> ParseResult<&Token<'a>> {
        if self.is_at_end() {
            return Err(parse_diagnostic(
                ParseError::Eof("reached end of file!".to_string()),
                self.previous()?.span,
            ));
        }

        self.position += 1;
        // Return the token from 1 position prior, which will be the one
        // which we just consumed, because we had just done +1
        self.tokens.get(self.position - 1).ok_or(parse_diagnostic(
            ParseError::Eof("reached end of file!".to_string()),
            self.previous()?.span,
        ))
    }
}

/// Specific token related helpers
impl<'a> Parser<'a> {
    /// We expect a certain kind.
    /// Consume and return if we got it;
    /// and throw an error if we didn't get it
    fn expect(&mut self, expected: TokenKind) -> ParseResult<&Token<'a>> {
        if self.take_if(expected) {
            self.previous()
        } else if self.is_at_end() {
            Err(parse_diagnostic(
                ParseError::TokenExpected(format!("Expected {expected:#?}")),
                self.previous()?.span,
            ))
        } else {
            let actual = self.current()?;
            let actual_lexeme = actual.lexeme.to_string();

            Err(parse_diagnostic(
                ParseError::TokenExpected(format!("Expected {expected:#?}, got '{actual_lexeme}'")),
                actual.span,
            ))
        }
    }

    /// If the current kind is an identifier (confirmed if expect() passed)
    /// we return the current token; being sure it's an identifier
    fn expect_identifier(&mut self) -> ParseResult<&Token<'a>> {
        self.expect(TokenKind::Identifier)
    }

    /// Consume and return the expected keyword, throw error if we didn't find it
    fn expect_keyword(&mut self, expected: Keyword) -> ParseResult<&Token<'a>> {
        let curr = self.current()?;
        match curr.kind {
            TokenKind::Keyword(keyword) if keyword == expected => Ok(self.advance()?),

            TokenKind::Keyword(keyword) => Err(parse_diagnostic(
                ParseError::TokenExpected(format!(
                    "Expected keyword '{expected:#?}', got '{keyword:#?}'"
                )),
                curr.span,
            )),

            _ => {
                let actual = curr.lexeme.to_string();

                Err(parse_diagnostic(
                    ParseError::TokenExpected(format!("Expected keyword, got '{actual}'")),
                    curr.span,
                ))
            }
        }
    }

    /// Consume and return the data type if we got it.
    /// But throw an error if there is no data type currently
    fn expect_type(&mut self) -> ParseResult<Type> {
        self.take_type().ok_or(parse_diagnostic(
            ParseError::TokenExpected("Expected a data type (eg: int, float, string)".to_string()),
            self.current()?.span,
        ))
    }

    /// Consume and return the assign operator if present,
    /// error otherwise
    fn expect_assign_operator(&mut self) -> ParseResult<AssignOp> {
        self.take_assign_operator().ok_or(parse_diagnostic(
            ParseError::TokenExpected("Expected an assign operator (eg: =, +=, -=)".to_string()),
            self.current()?.span,
        ))
    }

    /// Consume and return the semicolon if present;
    /// error otherwise
    fn expect_semicolon(&mut self) -> ParseResult<&Token<'a>> {
        self.expect(TokenKind::SemiColon)
    }

    /// Keyword data type means int, float etc
    fn current_type(&self) -> Option<Type> {
        match self.current_kind()? {
            TokenKind::Keyword(Keyword::Type(_type)) => Some(_type),
            _ => None,
        }
    }

    /// Consume the data type if present
    fn take_type(&mut self) -> Option<Type> {
        let dt = self.current_type()?;
        self.advance().ok();
        Some(dt)
    }

    /// Consume and return if current token is assign operator
    fn take_assign_operator(&mut self) -> Option<AssignOp> {
        let op = self.current_assign_operator()?;
        self.advance().ok();
        Some(op)
    }

    /// Returns the unary operator if present
    /// None otherwise
    fn current_prefix_operator(&self) -> Option<UnaryOp> {
        match self.current_kind()? {
            TokenKind::Plus => Some(UnaryOp::Plus),
            TokenKind::Minus => Some(UnaryOp::Minus),
            TokenKind::Not => Some(UnaryOp::Not),
            TokenKind::PlusPlus => Some(UnaryOp::Increment),
            TokenKind::MinusMinus => Some(UnaryOp::Decrement),
            _ => None,
        }
    }

    /// Returns the assign operator if present
    /// None otherwise
    fn current_assign_operator(&self) -> Option<AssignOp> {
        match self.current_kind()? {
            TokenKind::Equals => Some(AssignOp::Assign),
            TokenKind::PlusEquals => Some(AssignOp::AddAssign),
            TokenKind::MinusEquals => Some(AssignOp::SubtractAssign),
            _ => None,
        }
    }

    /// Returns the unary operator if the next one is that
    /// None otherwise
    fn peek_assign_operator(&self) -> Option<AssignOp> {
        match self.peek_kind()? {
            TokenKind::Equals => Some(AssignOp::Assign),
            TokenKind::PlusEquals => Some(AssignOp::AddAssign),
            TokenKind::MinusEquals => Some(AssignOp::SubtractAssign),
            _ => None,
        }
    }
}

/// An external helper for parsing strings to f64
fn parse_to_f64(input: &str) -> Option<f64> {
    input.parse::<f64>().ok()
}

/// An external helper for parsing strings to i64
fn parse_to_i64(input: &str) -> Option<i64> {
    input.parse::<i64>().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse_source;

    #[test]
    fn binary_expressions_nodes_preserve_spans() {
        let source = "
            fn main() {
                let result = a + b;
            }
            ";
        let program = parse_source("test", source);
        let statement = &program.items[0];

        let RawItemKind::Function { body, .. } = &statement.node else {
            panic!("\nexpected a function body!\n");
        };
        let RawStmtKind::Let { expression, .. } = &body[0].node else {
            panic!("\nexpected a let statement\n");
        };

        // Expression spans use absolute byte offsets into the complete source.
        let expression_start = source.find("a + b").unwrap();
        assert_eq!(
            expression.span,
            span(
                expression.span.source,
                expression_start,
                expression_start + 5
            )
        );

        let RawExprKind::Arithmetic { left, right, .. } = &expression.node else {
            panic!("\nexpected an arithmetic expression\n");
        };

        assert_eq!(
            left.span,
            span(left.span.source, expression_start, expression_start + 1)
        );
        assert_eq!(
            right.span,
            span(
                right.span.source,
                expression_start + 4,
                expression_start + 5
            )
        );
    }

    #[test]
    fn paren_expressions_nodes_preserve_spans() {
        let source = "
            fn main() {
                let x = (a+b);
            }";
        let program = parse_source("test", source);
        let statement = &program.items[0];

        let RawItemKind::Function { body, .. } = &statement.node else {
            panic!("\nexpected a function body\n")
        };
        let RawStmtKind::Let { expression, .. } = &body[0].node else {
            panic!("\nexpected a let statement\n")
        };

        // Parentheses are included in the expression's full span.
        let group_start = source.find("(a+b)").unwrap();
        assert_eq!(
            expression.span,
            span(expression.span.source, group_start, group_start + 5)
        );

        let RawExprKind::Arithmetic { left, right, .. } = &expression.node else {
            panic!("\nexpected an arithmetic expression\n");
        };

        assert_eq!(
            left.span,
            span(left.span.source, group_start + 1, group_start + 2)
        );
        assert_eq!(
            right.span,
            span(right.span.source, group_start + 3, group_start + 4)
        );
    }

    #[test]
    fn func_call_expressions_nodes_preserve_sapans() {
        let source = "
            fn main() {
            let x = add(a,b);
            }";
        let program = parse_source("test", source);
        let statement = &program.items[0];

        let RawItemKind::Function { body, .. } = &statement.node else {
            panic!("\nexpected a function body!\n")
        };
        let RawStmtKind::Let { expression, .. } = &body[0].node else {
            panic!("\nexpected a let statement\n");
        };

        let call_start = source.find("add(a,b)").unwrap();
        assert_eq!(
            expression.span,
            span(expression.span.source, call_start, call_start + 8)
        );

        let RawExprKind::FunctionCall { arguments, .. } = &expression.node else {
            panic!("\nexpected a function call expression\n");
        };

        let mut args = arguments.iter();

        let (Some(arg1), Some(arg2)) = (args.next(), args.next()) else {
            panic!("\nexpected arguments to be present in the function call expression\n");
        };

        assert_eq!(
            arg1.span,
            span(arg1.span.source, call_start + 4, call_start + 5)
        );
        assert_eq!(
            arg2.span,
            span(arg2.span.source, call_start + 6, call_start + 7)
        );
    }
}
