//! Expression evaluation and call dispatch.

use super::{Exec, Machine, error};
use crate::ast::{Expr, ExprKind};
use crate::ops::{self, OpError};
use crate::token::Location;
use crate::value::{Value, literal_number};

/// Bytes a string may grow to by joining: a script doubling one in a loop would otherwise take
/// all memory.
const MAX_TEXT: usize = 64 * 1024 * 1024;

impl<'a> Machine<'a> {
    pub(crate) fn eval(&mut self, expr: &Expr) -> Exec<Value> {
        let at = expr.location;
        self.check_depth(at)?;
        match &expr.kind {
            ExprKind::Number(n) => Ok(Value::Number(literal_number(*n))),
            ExprKind::Str(s) => Ok(Value::Text(s.clone())),
            ExprKind::CharCode(c) => {
                // (As `char` has it: codes are Windows-1252, and wrap at 256.)
                Ok(Value::Text(crate::decode_windows_1252(&[*c as u8])))
            }
            ExprKind::ParamWord(n) => Ok(Value::Text(self.param_word(*n))),
            ExprKind::ParamRest(n) => Ok(Value::Text(self.param_rest(*n))),
            ExprKind::Omitted => Ok(Value::Text(String::new())),
            ExprKind::Name(name) => self.eval_name(name, at),
            ExprKind::Element(name, index) => {
                let i = self.eval(index)?.to_number();
                self.read_element(name, i, at)
            }
            ExprKind::Call(name, args) => self.call(name, args, at),
            ExprKind::Unary(op, x) => Ok(ops::unary(*op, &self.eval(x)?)),
            // PIRCH98 short-circuits `and`/`or`, giving 0 or 1.
            ExprKind::Binary(crate::ast::BinaryOp::And, a, b) => {
                let result = self.eval(a)?.is_true() && self.eval(b)?.is_true();
                Ok(Value::from_bool(result))
            }
            ExprKind::Binary(crate::ast::BinaryOp::Or, a, b) => {
                let result = self.eval(a)?.is_true() || self.eval(b)?.is_true();
                Ok(Value::from_bool(result))
            }
            ExprKind::Binary(op, a, b) => {
                let (a, b) = (self.eval(a)?, self.eval(b)?);
                if let (Value::Text(a), Value::Text(b)) = (&a, &b)
                    && a.len() + b.len() > MAX_TEXT
                {
                    return error(at, "string too long");
                }
                ops::binary(*op, &a, &b).or_else(|e| match e {
                    OpError::DivisionByZero => error(at, "division by zero"),
                })
            }
        }
    }

    /// A bare name: `true`/`false`, a host global (`$me`, /DEFINE variables), a local, a function called
    /// without parentheses, or a script variable.
    fn eval_name(&mut self, name: &str, at: Location) -> Exec<Value> {
        let key = name.to_ascii_lowercase();
        // Built-in constants since 0.90 (token tables); no script assigns to them.
        match key.as_str() {
            "true" => return Ok(Value::Number(1)),
            "false" => return Ok(Value::Number(0)),
            _ => {}
        }
        if key.starts_with('$') {
            if let Some(v) = self.host.global(&key) {
                return Ok(v);
            }
        } else if !self
            .frames
            .last()
            .is_some_and(|f| f.vars.contains_key(&key))
            && (self.routines.contains_key(&key) || Self::is_builtin_function(&key))
        {
            return self.call(name, &[], at);
        }
        self.read_var(name, at)
    }

    /// Calls a user routine or a built-in.
    pub(crate) fn call(&mut self, name: &str, args: &[Expr], at: Location) -> Exec<Value> {
        let key = name.to_ascii_lowercase();
        if let Some(routine) = self.routines.get(&key).copied() {
            return self.call_routine(routine, args, at);
        }
        match self.call_builtin(&key, args, at) {
            Some(result) => result,
            None => error(at, format!("unknown procedure '{name}'")),
        }
    }
}
