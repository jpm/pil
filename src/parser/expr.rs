//! Expression parsing, by precedence level (highest first, per the reference's table):
//! unary (`-` `+` `not` `bitnot`) > `^` > `*` `/` `mod` `shl` `shr` `bitand` >
//! `+` `-` `bitor` `bitxor` > comparisons > `and` `or` `xor`.
//! All binary operators are left-associative ("PIL interprets all expressions left to right").
//! Placing the bit operators with `*` and `+` follows Pascal; the reference doesn't rank them.

use super::{ParseError, Parser};
use crate::ast::{BinaryOp, Expr, ExprKind, UnaryOp};
use crate::token::{Keyword as K, Symbol as S, TokenKind as T};

/// More operators than any real expression has.
const MAX_OPERATORS: usize = 1000;

impl Parser {
    pub(super) fn expression(&mut self) -> Result<Expr, ParseError> {
        if self.expressions == 0 {
            self.operators = 0;
        }
        self.expressions += 1;
        let result = self.binary(0);
        self.expressions -= 1;
        result
    }

    /// Operands joined by operators of `lowest` precedence or higher.
    fn binary(&mut self, lowest: usize) -> Result<Expr, ParseError> {
        self.check_depth()?;
        let mut left = self.unary()?;
        while let Some((level, op)) = binary_op(self.peek()).filter(|(level, _)| *level >= lowest) {
            // Each operator makes the tree one level deeper, without nesting here.
            self.operators += 1;
            if self.operators > MAX_OPERATORS {
                return Err(ParseError {
                    message: format!("more than {MAX_OPERATORS} operators in one expression"),
                    location: self.location(),
                });
            }
            let location = left.location;
            self.advance();
            let right = self.binary(level + 1)?;
            left = Expr {
                kind: ExprKind::Binary(op, Box::new(left), Box::new(right)),
                location,
            };
        }
        Ok(left)
    }

    fn unary(&mut self) -> Result<Expr, ParseError> {
        self.check_depth()?;
        let location = self.location();
        let op = match self.peek() {
            T::Symbol(S::Minus) => UnaryOp::Negate,
            T::Symbol(S::Plus) => UnaryOp::Plus,
            T::Keyword(K::Not) => UnaryOp::Not,
            T::Keyword(K::BitNot) => UnaryOp::BitNot,
            _ => return self.primary(),
        };
        self.advance();
        let operand = self.unary()?;
        Ok(Expr {
            kind: ExprKind::Unary(op, Box::new(operand)),
            location,
        })
    }

    fn primary(&mut self) -> Result<Expr, ParseError> {
        let location = self.location();
        let kind = match self.peek().clone() {
            T::Number(n) => {
                self.advance();
                ExprKind::Number(n)
            }
            T::Str(s) => {
                self.advance();
                ExprKind::Str(s)
            }
            T::CharCode(c) => {
                self.advance();
                ExprKind::CharCode(c)
            }
            T::ParamWord(n) => {
                self.advance();
                ExprKind::ParamWord(n)
            }
            T::ParamRest(n) => {
                self.advance();
                ExprKind::ParamRest(n)
            }
            T::Keyword(k) if is_late_keyword(k) => {
                // A word that only became a keyword in a later PIRCH: in operand position it
                // can only be an old script's variable.
                self.advance();
                ExprKind::Name(format!("{k:?}").to_ascii_lowercase())
            }
            T::Identifier(name) => {
                self.advance();
                if self.eat(S::LeftParen) {
                    ExprKind::Call(name, self.arguments()?)
                } else if self.eat(S::LeftBracket) {
                    let index = self.expression()?;
                    self.expect(S::RightBracket)?;
                    ExprKind::Element(name, Box::new(index))
                } else {
                    ExprKind::Name(name)
                }
            }
            T::Symbol(S::LeftParen) => {
                self.advance();
                let inner = self.expression()?;
                self.expect(S::RightParen)?;
                return Ok(inner);
            }
            _ => return Err(self.unexpected("an expression")),
        };
        Ok(Expr { kind, location })
    }

    /// Arguments after an opening `(`, through the closing `)`. `f()` has none. An empty slot
    /// (`f(a,,b)`, `f(a,)`, `f(,a)`) becomes `Omitted`, as PIRCH accepted these.
    pub(super) fn arguments(&mut self) -> Result<Vec<Expr>, ParseError> {
        let mut args = Vec::new();
        if self.eat(S::RightParen) {
            return Ok(args);
        }
        loop {
            let location = self.location();
            if self.at_symbol(S::Comma) || self.at_symbol(S::RightParen) {
                args.push(Expr {
                    kind: ExprKind::Omitted,
                    location,
                });
            } else {
                args.push(self.expression()?);
            }
            if !self.eat(S::Comma) {
                break;
            }
        }
        self.expect(S::RightParen)?;
        Ok(args)
    }
}

/// Keywords added after the 0.92 dialect (in the 1.0 beta and PIRCH98). Older scripts may use them as variable names.
pub(super) fn is_late_keyword(k: K) -> bool {
    matches!(
        k,
        K::Repeat | K::Until | K::Case | K::Of | K::Var | K::Array | K::Function | K::Const
    )
}

type Level = fn(&T) -> Option<BinaryOp>;

/// The binary operator `t` is, if any, with its precedence level (0 is the lowest).
fn binary_op(t: &T) -> Option<(usize, BinaryOp)> {
    LEVELS
        .iter()
        .enumerate()
        .find_map(|(level, op)| op(t).map(|op| (level, op)))
}

/// Binary precedence levels, lowest first.
const LEVELS: [Level; 5] = [
    |t| match t {
        T::Keyword(K::And) => Some(BinaryOp::And),
        T::Keyword(K::Or) => Some(BinaryOp::Or),
        T::Keyword(K::Xor) => Some(BinaryOp::Xor),
        _ => None,
    },
    |t| match t {
        T::Symbol(S::Equal) => Some(BinaryOp::Equal),
        T::Symbol(S::NotEqual) => Some(BinaryOp::NotEqual),
        T::Symbol(S::Less) => Some(BinaryOp::Less),
        T::Symbol(S::LessEqual) => Some(BinaryOp::LessEqual),
        T::Symbol(S::Greater) => Some(BinaryOp::Greater),
        T::Symbol(S::GreaterEqual) => Some(BinaryOp::GreaterEqual),
        _ => None,
    },
    |t| match t {
        T::Symbol(S::Plus) => Some(BinaryOp::Add),
        T::Symbol(S::Minus) => Some(BinaryOp::Subtract),
        T::Keyword(K::BitOr) => Some(BinaryOp::BitOr),
        T::Keyword(K::BitXor) => Some(BinaryOp::BitXor),
        _ => None,
    },
    |t| match t {
        T::Symbol(S::Star) => Some(BinaryOp::Multiply),
        T::Symbol(S::Slash) => Some(BinaryOp::Divide),
        T::Keyword(K::Mod) => Some(BinaryOp::Mod),
        T::Keyword(K::Shl) => Some(BinaryOp::Shl),
        T::Keyword(K::Shr) => Some(BinaryOp::Shr),
        T::Keyword(K::BitAnd) => Some(BinaryOp::BitAnd),
        _ => None,
    },
    |t| match t {
        T::Symbol(S::Caret) => Some(BinaryOp::Power),
        _ => None,
    },
];
