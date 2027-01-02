//! Statement parsing (reference sections "Simple Expressions & Statements", "Repetitive
//! Statements" and "Conditional Statements").

use super::{ParseError, Parser};
use crate::ast::{CaseArm, Stmt, StmtKind, Target};
use crate::token::{Keyword as K, Symbol as S, TokenKind as T};

impl Parser {
    pub(super) fn statement(&mut self) -> Result<Stmt, ParseError> {
        self.check_depth()?;
        let location = self.location();
        // `repeat := …`: a later keyword used as an old script's variable (see is_late_keyword).
        if let T::Keyword(k) = *self.peek()
            && super::expr::is_late_keyword(k)
            && self.peek_at(1) == &T::Symbol(S::Assign)
        {
            self.advance();
            self.advance();
            let target = Target::Variable(format!("{k:?}").to_ascii_lowercase());
            return Ok(Stmt {
                kind: StmtKind::Assign {
                    target,
                    value: self.expression()?,
                },
                location,
            });
        }
        let kind = match self.peek().clone() {
            // Empty statement: `;;`, a `;` before `end`, an empty `then` branch, …
            T::Symbol(S::Semicolon) | T::Keyword(K::End | K::Until | K::Else) => StmtKind::Empty,
            T::Keyword(K::Begin) => {
                self.advance();
                let body = self.statement_list(K::End)?;
                self.expect_keyword(K::End)?;
                StmtKind::Block(body)
            }
            T::Keyword(K::If) => {
                self.advance();
                let condition = self.expression()?;
                self.expect_keyword(K::Then)?;
                let then_branch = Box::new(self.statement()?);
                // Tolerate a `;` before `else` (nick.pil), which Pascal would reject.
                if self.at_symbol(S::Semicolon) && self.peek_at(1) == &T::Keyword(K::Else) {
                    self.advance();
                }
                // `else` binds to the nearest `if` (the dangling-else rule).
                let else_branch = if self.eat_keyword(K::Else) {
                    Some(Box::new(self.statement()?))
                } else {
                    None
                };
                StmtKind::If {
                    condition,
                    then_branch,
                    else_branch,
                }
            }
            T::Keyword(K::While) => {
                self.advance();
                let condition = self.expression()?;
                self.expect_keyword(K::Do)?;
                StmtKind::While {
                    condition,
                    body: Box::new(self.statement()?),
                }
            }
            T::Keyword(K::For) => {
                self.advance();
                let variable = self.identifier()?;
                self.expect(S::Assign)?;
                let from = self.expression()?;
                self.expect_keyword(K::To)?;
                let to = self.expression()?;
                self.expect_keyword(K::Do)?;
                StmtKind::For {
                    variable,
                    from,
                    to,
                    body: Box::new(self.statement()?),
                }
            }
            T::Keyword(K::Repeat) => {
                self.advance();
                let body = self.statement_list(K::Until)?;
                self.expect_keyword(K::Until)?;
                StmtKind::Repeat {
                    body,
                    until: self.expression()?,
                }
            }
            T::Keyword(K::Case) => self.case_statement()?,
            T::Identifier(name) => {
                self.advance();
                if self.eat(S::LeftBracket) {
                    let index = self.expression()?;
                    self.expect(S::RightBracket)?;
                    self.expect(S::Assign)?;
                    StmtKind::Assign {
                        target: Target::Element(name, index),
                        value: self.expression()?,
                    }
                } else if self.eat(S::Assign) {
                    StmtKind::Assign {
                        target: Target::Variable(name),
                        value: self.expression()?,
                    }
                } else if self.eat(S::LeftParen) {
                    StmtKind::Call {
                        name,
                        args: self.arguments()?,
                    }
                } else {
                    StmtKind::Call {
                        name,
                        args: Vec::new(),
                    }
                }
            }
            _ => return Err(self.unexpected("a statement")),
        };
        Ok(Stmt { kind, location })
    }

    /// Statements up to (not including) the `terminator` keyword. `;` separates them, but is
    /// optional: PIRCH starts a new statement wherever the previous one can't continue.
    pub(super) fn statement_list(&mut self, terminator: K) -> Result<Vec<Stmt>, ParseError> {
        let mut body = Vec::new();
        while !self.at_keyword(terminator) && *self.peek() != T::EndOfFile {
            body.push(self.statement()?);
            if !self.eat(S::Semicolon) && !self.at_statement_start() {
                break;
            }
        }
        Ok(body)
    }

    /// Whether the next token can only begin a new statement.
    pub(super) fn at_statement_start(&self) -> bool {
        matches!(
            self.peek(),
            T::Identifier(_)
                | T::Keyword(K::Begin | K::If | K::While | K::For | K::Repeat | K::Case)
        )
    }

    /// `case e of 1, 2 : stmt; 3 : stmt; else stmt; end`
    fn case_statement(&mut self) -> Result<StmtKind, ParseError> {
        self.advance();
        let subject = self.expression()?;
        self.expect_keyword(K::Of)?;
        let mut arms = Vec::new();
        let mut otherwise = None;
        while !self.at_keyword(K::End) && *self.peek() != T::EndOfFile {
            if self.eat_keyword(K::Else) {
                let location = self.location();
                let body = self.statement_list(K::End)?;
                otherwise = Some(Box::new(match body.len() {
                    1 => body.into_iter().next().unwrap(),
                    _ => Stmt {
                        kind: StmtKind::Block(body),
                        location,
                    },
                }));
                break;
            }
            let mut labels = vec![self.expression()?];
            // A trailing comma before `:` is tolerated (strlib.pil).
            while self.eat(S::Comma) && !self.at_symbol(S::Colon) {
                labels.push(self.expression()?);
            }
            self.expect(S::Colon)?;
            arms.push(CaseArm {
                labels,
                body: self.statement()?,
            });
            if !self.eat(S::Semicolon) {
                break;
            }
        }
        self.expect_keyword(K::End)?;
        Ok(StmtKind::Case {
            subject,
            arms,
            otherwise,
        })
    }
}
