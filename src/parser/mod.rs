//! Recursive-descent parser for PIL. `parse` is a pure function from source to syntax tree.
//!
//! Program shapes accepted, all seen in published scripts:
//! - declarations then a main `begin … end` (ending in `.`, `;` or nothing);
//! - an older plain statement list with no main block (0.82-era scripts);
//! - either of those followed by text after the final `end`, which PIRCH ignored.

mod expr;
mod stmt;

use crate::ast::{
    ConstDecl, Decl, Param, Program, Routine, RoutineKind, StmtKind, TypeRef, VarDecl,
};
use crate::lexer::{LexError, tokenize_prefix};
use crate::stack;
use crate::token::{Keyword as K, Location, Symbol as S, Token, TokenKind as T};
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    pub message: String,
    pub location: Location,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.location, self.message)
    }
}

impl std::error::Error for ParseError {}

impl From<LexError> for ParseError {
    fn from(e: LexError) -> Self {
        Self {
            message: e.message,
            location: e.location,
        }
    }
}

/// Parses PIL source into a program.
pub fn parse(source: &str) -> Result<Program, ParseError> {
    let (tokens, lex_error) = tokenize_prefix(source);
    let _mark = stack::Mark::here();
    let mut parser = Parser {
        tokens,
        pos: 0,
        expressions: 0,
        operators: 0,
    };
    let result = parser.program();
    match (result, lex_error) {
        (Ok((program, _)), None) => Ok(program),
        // The program ended at its final `end`; whatever follows (even unlexable) is ignored.
        (Ok((program, true)), Some(_)) => Ok(program),
        (Ok((_, false)), Some(lex)) => Err(lex.into()),
        // A parse error at or after an unlexable character is really about that character.
        (Err(e), Some(lex)) if e.location >= lex.location => Err(lex.into()),
        (Err(e), _) => Err(e),
    }
}

/// What the top-level loop should do after one item.
enum Item {
    Continue,
    BlockWithoutSemicolon,
    Finished { early: bool },
}

pub(crate) struct Parser {
    tokens: Vec<Token>,
    pos: usize,
    /// How many expressions we're inside of.
    expressions: usize,
    /// Operators seen so far in the outermost of them.
    operators: usize,
}

impl Parser {
    // ---- Token helpers ---------------------------------------------------------------------

    fn peek(&self) -> &T {
        &self.tokens[self.pos].kind
    }

    fn peek_at(&self, offset: usize) -> &T {
        &self.tokens[(self.pos + offset).min(self.tokens.len() - 1)].kind
    }

    fn location(&self) -> Location {
        self.tokens[self.pos].location
    }

    fn advance(&mut self) {
        if self.pos + 1 < self.tokens.len() {
            self.pos += 1;
        }
    }

    fn at_keyword(&self, k: K) -> bool {
        *self.peek() == T::Keyword(k)
    }

    fn at_symbol(&self, s: S) -> bool {
        *self.peek() == T::Symbol(s)
    }

    fn eat(&mut self, s: S) -> bool {
        let found = self.at_symbol(s);
        if found {
            self.advance();
        }
        found
    }

    fn eat_keyword(&mut self, k: K) -> bool {
        let found = self.at_keyword(k);
        if found {
            self.advance();
        }
        found
    }

    fn expect(&mut self, s: S) -> Result<(), ParseError> {
        if self.eat(s) {
            Ok(())
        } else {
            Err(self.unexpected(&format!("'{}'", s.text())))
        }
    }

    fn expect_keyword(&mut self, k: K) -> Result<(), ParseError> {
        if self.eat_keyword(k) {
            Ok(())
        } else {
            Err(self.unexpected(&format!("'{}'", format!("{k:?}").to_ascii_lowercase())))
        }
    }

    fn identifier(&mut self) -> Result<String, ParseError> {
        match self.peek().clone() {
            T::Identifier(name) => {
                self.advance();
                Ok(name)
            }
            _ => Err(self.unexpected("a name")),
        }
    }

    fn unexpected(&self, wanted: &str) -> ParseError {
        ParseError {
            message: format!("expected {wanted}, found {}", self.peek()),
            location: self.location(),
        }
    }

    /// Refuses code nested deeper than the stack allows.
    fn check_depth(&self) -> Result<(), ParseError> {
        if stack::exhausted() {
            return Err(ParseError {
                message: "nested too deeply".to_string(),
                location: self.location(),
            });
        }
        Ok(())
    }

    // ---- Program ---------------------------------------------------------------------------

    /// Returns the program and whether parsing stopped at a final `end` before the end of file.
    ///
    /// Text after a script's final `end` is ignored, like PIRCH did (WARCARDS.PIL has install
    /// notes there). Because `;` is optional, a top-level `begin … end` without `;` may be
    /// followed either by more code or by such text. So we keep parsing but remember that point
    /// (a checkpoint); if the rest fails to parse, we roll back and treat it as trailing text.
    fn program(&mut self) -> Result<(Program, bool), ParseError> {
        let mut decls = Vec::new();
        let mut body = Vec::new();
        let mut checkpoint: Option<(usize, usize, usize)> = None; // (pos, decls, body)
        let stopped_early = loop {
            match self.program_item(&mut decls, &mut body) {
                Ok(Item::Continue) => {}
                Ok(Item::BlockWithoutSemicolon) => {
                    if self.at_statement_start()
                        || matches!(
                            self.peek(),
                            T::Keyword(K::Var | K::Const | K::Procedure | K::Function)
                        )
                    {
                        checkpoint.get_or_insert((self.pos, decls.len(), body.len()));
                    } else {
                        self.eat(S::Dot); // `end.`
                        break *self.peek() != T::EndOfFile;
                    }
                }
                Ok(Item::Finished { early }) => break early,
                Err(e) => match checkpoint {
                    Some((pos, d, b)) => {
                        self.pos = pos;
                        decls.truncate(d);
                        body.truncate(b);
                        break true;
                    }
                    None => return Err(e),
                },
            }
        };
        // A single main block is the program body.
        if let [stmt] = body.as_slice()
            && let StmtKind::Block(inner) = &stmt.kind
        {
            body = inner.clone();
        }
        Ok((Program { decls, body }, stopped_early))
    }

    /// Parses one top-level declaration or statement into `decls` or `body`.
    fn program_item(
        &mut self,
        decls: &mut Vec<Decl>,
        body: &mut Vec<crate::ast::Stmt>,
    ) -> Result<Item, ParseError> {
        match self.peek() {
            T::EndOfFile => Ok(Item::Finished { early: false }),
            T::Keyword(K::Var | K::Const | K::Procedure | K::Function) => {
                decls.push(self.declaration()?);
                Ok(Item::Continue)
            }
            T::Keyword(K::End) => {
                // A stray `end` closes an old-style statement list (blocks.pil).
                self.advance();
                self.eat(S::Dot);
                self.eat(S::Semicolon);
                Ok(Item::Finished {
                    early: *self.peek() != T::EndOfFile,
                })
            }
            _ => {
                let stmt = self.statement()?;
                let is_block = matches!(stmt.kind, StmtKind::Block(_));
                body.push(stmt);
                if self.eat(S::Semicolon) || *self.peek() == T::EndOfFile {
                    Ok(Item::Continue)
                } else if is_block {
                    Ok(Item::BlockWithoutSemicolon)
                } else if self.at_statement_start() {
                    Ok(Item::Continue)
                } else {
                    Err(self.unexpected("';'"))
                }
            }
        }
    }

    // ---- Declarations ----------------------------------------------------------------------

    fn declaration(&mut self) -> Result<Decl, ParseError> {
        self.check_depth()?;
        match self.peek() {
            T::Keyword(K::Var) => self.var_section(),
            T::Keyword(K::Const) => self.const_section(),
            _ => self.routine().map(Decl::Routine),
        }
    }

    /// `var a, b : value; s : array[1..5] of string; …`
    fn var_section(&mut self) -> Result<Decl, ParseError> {
        self.advance();
        let mut vars = Vec::new();
        while matches!(self.peek(), T::Identifier(_)) {
            let location = self.location();
            let names = self.name_list()?;
            self.expect(S::Colon)?;
            let ty = self.type_ref()?;
            vars.push(VarDecl {
                names,
                ty,
                location,
            });
            if !self.eat(S::Semicolon) {
                break;
            }
        }
        Ok(Decl::Var(vars))
    }

    /// `const five = 5; name = 'x'; …`
    fn const_section(&mut self) -> Result<Decl, ParseError> {
        self.advance();
        let mut consts = Vec::new();
        while matches!(self.peek(), T::Identifier(_)) {
            let location = self.location();
            let name = self.identifier()?;
            self.expect(S::Equal)?;
            let value = self.expression()?;
            consts.push(ConstDecl {
                name,
                value,
                location,
            });
            if !self.eat(S::Semicolon) {
                break;
            }
        }
        Ok(Decl::Const(consts))
    }

    fn name_list(&mut self) -> Result<Vec<String>, ParseError> {
        let mut names = vec![self.identifier()?];
        while self.eat(S::Comma) {
            names.push(self.identifier()?);
        }
        Ok(names)
    }

    fn type_ref(&mut self) -> Result<TypeRef, ParseError> {
        if !self.eat_keyword(K::Array) {
            return self.identifier().map(TypeRef::Named);
        }
        self.expect(S::LeftBracket)?;
        let low = self.expression()?;
        self.expect(S::Range)?;
        let high = self.expression()?;
        self.expect(S::RightBracket)?;
        self.expect_keyword(K::Of)?;
        Ok(TypeRef::Array {
            low,
            high,
            element: self.identifier()?,
        })
    }

    /// `procedure name(params); decls begin … end;` or the same with `function … : type`.
    fn routine(&mut self) -> Result<Routine, ParseError> {
        let location = self.location();
        let kind = if self.eat_keyword(K::Function) {
            RoutineKind::Function
        } else {
            self.expect_keyword(K::Procedure)?;
            RoutineKind::Procedure
        };
        let name = self.identifier()?;
        let mut params = Vec::new();
        if self.eat(S::LeftParen) && !self.eat(S::RightParen) {
            loop {
                let by_ref = self.eat_keyword(K::Var);
                let names = self.name_list()?;
                self.expect(S::Colon)?;
                params.push(Param {
                    by_ref,
                    names,
                    ty: self.identifier()?,
                });
                if !self.eat(S::Semicolon) {
                    break;
                }
            }
            self.expect(S::RightParen)?;
        }
        let result = if kind == RoutineKind::Function && self.eat(S::Colon) {
            Some(self.identifier()?)
        } else {
            None
        };
        self.expect(S::Semicolon)?;
        let mut decls = Vec::new();
        while matches!(
            self.peek(),
            T::Keyword(K::Var | K::Const | K::Procedure | K::Function)
        ) {
            decls.push(self.declaration()?);
        }
        self.expect_keyword(K::Begin)?;
        let body = self.statement_list(K::End)?;
        self.expect_keyword(K::End)?;
        self.eat(S::Semicolon);
        Ok(Routine {
            kind,
            name,
            params,
            result,
            decls,
            body,
            location,
        })
    }
}
