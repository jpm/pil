//! Operator semantics: pure functions from values to a value.
//!
//! From the reference: `+ - * / ^ mod`, bitwise `shl shr bitand bitor bitxor bitnot`, comparisons
//! giving 0/1, and logical `and or not` with the truth tables in "Boolean (Logical) Expressions".
//! `+` also concatenates strings (409 published scripts).
//!
//! ASSUMPTIONS (revisit if scripts disagree):
//! - `+` concatenates when either side is a string; other arithmetic converts strings to numbers.
//! - `/` is integer division truncating toward zero (numbers are integers only).
//! - `^` with a negative exponent gives 0 (1 for base 1, ±1 for base -1).
//! - `shr` is a logical shift, as in Delphi; shift counts use the low 5 bits.
//! - Comparisons are numeric when both sides are numbers, otherwise a case-sensitive
//!   comparison of the text forms (Delphi's default string comparison).
//! - `and`/`or`/`xor` are logical (operands by truthiness, result 0/1); `bitand` etc. are the
//!   bitwise forms.

use crate::ast::{BinaryOp, UnaryOp};
use crate::value::Value;
use std::cmp::Ordering;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpError {
    DivisionByZero,
}

pub fn unary(op: UnaryOp, v: &Value) -> Value {
    match op {
        UnaryOp::Negate => Value::Number(v.to_number().wrapping_neg()),
        UnaryOp::Plus => Value::Number(v.to_number()),
        UnaryOp::Not => Value::from_bool(!v.is_true()),
        UnaryOp::BitNot => Value::Number(!v.to_number()),
    }
}

pub fn binary(op: BinaryOp, a: &Value, b: &Value) -> Result<Value, OpError> {
    use BinaryOp::*;
    let (x, y) = (a.to_number(), b.to_number());
    Ok(match op {
        Add => match (a, b) {
            (Value::Number(x), Value::Number(y)) => Value::Number(x.wrapping_add(*y)),
            _ => Value::Text(a.to_text() + &b.to_text()),
        },
        Subtract => Value::Number(x.wrapping_sub(y)),
        Multiply => Value::Number(x.wrapping_mul(y)),
        Divide => Value::Number(
            x.checked_div(y)
                .ok_or(OpError::DivisionByZero)
                .or_else(|e| {
                    if y == -1 {
                        Ok(x.wrapping_neg())
                    } else {
                        Err(e)
                    }
                })?,
        ),
        Mod => Value::Number(if y == 0 {
            return Err(OpError::DivisionByZero);
        } else {
            x.wrapping_rem(y)
        }),
        Power => Value::Number(power(x, y)),
        Shl => Value::Number(x.wrapping_shl(y as u32 & 31)),
        Shr => Value::Number(((x as u32) >> (y as u32 & 31)) as i32),
        BitAnd => Value::Number(x & y),
        BitOr => Value::Number(x | y),
        BitXor => Value::Number(x ^ y),
        Equal => Value::from_bool(compare(a, b) == Ordering::Equal),
        NotEqual => Value::from_bool(compare(a, b) != Ordering::Equal),
        Less => Value::from_bool(compare(a, b) == Ordering::Less),
        LessEqual => Value::from_bool(compare(a, b) != Ordering::Greater),
        Greater => Value::from_bool(compare(a, b) == Ordering::Greater),
        GreaterEqual => Value::from_bool(compare(a, b) != Ordering::Less),
        And => Value::from_bool(a.is_true() && b.is_true()),
        Or => Value::from_bool(a.is_true() || b.is_true()),
        Xor => Value::from_bool(a.is_true() != b.is_true()),
    })
}

fn compare(a: &Value, b: &Value) -> Ordering {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => x.cmp(y),
        _ => a.to_text().cmp(&b.to_text()),
    }
}

fn power(base: i32, exp: i32) -> i32 {
    match (base, exp) {
        (_, 0) => 1,
        (1, _) => 1,
        (-1, e) => {
            if e % 2 == 0 {
                1
            } else {
                -1
            }
        }
        (_, e) if e < 0 => 0,
        (b, e) => (0..e).fold(1i32, |acc, _| acc.wrapping_mul(b)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use BinaryOp::*;

    fn n(x: i32) -> Value {
        Value::Number(x)
    }
    fn t(s: &str) -> Value {
        Value::Text(s.into())
    }
    fn bin(op: BinaryOp, a: Value, b: Value) -> Value {
        binary(op, &a, &b).unwrap()
    }

    #[test]
    fn arithmetic() {
        assert_eq!(bin(Add, n(2), n(3)), n(5));
        assert_eq!(bin(Subtract, n(2), n(3)), n(-1));
        assert_eq!(bin(Multiply, n(4), n(5)), n(20));
        assert_eq!(bin(Divide, n(7), n(2)), n(3));
        assert_eq!(bin(Divide, n(-7), n(2)), n(-3));
        assert_eq!(bin(Mod, n(7), n(3)), n(1));
        assert_eq!(bin(Power, n(2), n(10)), n(1024));
        assert_eq!(bin(Power, n(2), n(-1)), n(0));
    }

    #[test]
    fn division_by_zero_is_an_error() {
        assert_eq!(binary(Divide, &n(1), &n(0)), Err(OpError::DivisionByZero));
        assert_eq!(binary(Mod, &n(1), &n(0)), Err(OpError::DivisionByZero));
    }

    #[test]
    fn overflow_wraps() {
        assert_eq!(bin(Add, n(i32::MAX), n(1)), n(i32::MIN));
        assert_eq!(bin(Divide, n(i32::MIN), n(-1)), n(i32::MIN));
    }

    #[test]
    fn plus_concatenates_when_either_side_is_text() {
        assert_eq!(bin(Add, t("a"), t("b")), t("ab"));
        assert_eq!(bin(Add, t("n="), n(5)), t("n=5"));
        assert_eq!(bin(Add, n(5), t("!")), t("5!"));
    }

    #[test]
    fn bitwise() {
        assert_eq!(bin(Shl, n(1), n(4)), n(16));
        assert_eq!(bin(Shr, n(-1), n(28)), n(15));
        assert_eq!(bin(BitAnd, n(12), n(10)), n(8));
        assert_eq!(bin(BitOr, n(12), n(10)), n(14));
        assert_eq!(bin(BitXor, n(12), n(10)), n(6));
        assert_eq!(unary(UnaryOp::BitNot, &n(0)), n(-1));
    }

    #[test]
    fn comparisons_give_zero_or_one() {
        assert_eq!(bin(Less, n(2), n(10)), n(1));
        assert_eq!(bin(Less, t("2"), t("10")), n(0), "strings compare as text");
        assert_eq!(bin(Equal, t("abc"), t("abc")), n(1));
        assert_eq!(bin(Equal, t("abc"), t("ABC")), n(0), "case-sensitive");
        assert_eq!(bin(NotEqual, n(0), n(1)), n(1));
    }

    #[test]
    fn logical_operators_follow_the_reference_truth_tables() {
        for (a, b) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
            assert_eq!(bin(And, n(a), n(b)), n(a & b));
            assert_eq!(bin(Or, n(a), n(b)), n(a | b));
            assert_eq!(bin(Xor, n(a), n(b)), n(a ^ b));
        }
        assert_eq!(bin(And, n(5), n(2)), n(1), "logical, not bitwise");
        assert_eq!(unary(UnaryOp::Not, &n(1)), n(0));
        assert_eq!(unary(UnaryOp::Not, &n(0)), n(1));
    }
}
