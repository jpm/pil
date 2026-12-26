//! PIL runtime values and the conversions between them. All pure functions.
//!
//! The reference defines two types: strings, and numbers "stored as a 32 bit signed integer
//! with a value range of -2147483648..2147483647". Booleans are numbers: 0 false, 1 true.
//!
//! ASSUMPTIONS (not confirmable without running PIRCH; revisit if scripts disagree):
//! - Arithmetic wraps on 32-bit overflow, like Delphi integers with overflow checks off.
//! - `strtoint` of a non-numeric string gives 0 (the reference only says the string "must
//!   contain only the characters '0'..'9'"). Leading/trailing spaces and a sign are accepted.
//! - Where a script mixes types (e.g. assigns a string-returning `iniread` to a numeric
//!   variable, as some scripts do), the value is converted with `to_number`/`to_text`.

use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    Number(i32),
    Text(String),
}

impl Value {
    pub const TRUE: Value = Value::Number(1);
    pub const FALSE: Value = Value::Number(0);

    pub fn from_bool(b: bool) -> Self {
        if b { Self::TRUE } else { Self::FALSE }
    }

    /// The value as a number (strings via `string_to_number`).
    pub fn to_number(&self) -> i32 {
        match self {
            Self::Number(n) => *n,
            Self::Text(s) => string_to_number(s),
        }
    }

    /// The value as text (numbers in decimal, like `inttostr`).
    pub fn to_text(&self) -> String {
        match self {
            Self::Number(n) => n.to_string(),
            Self::Text(s) => s.clone(),
        }
    }

    /// Truthiness for conditions: non-zero numbers. A string counts by its numeric value.
    pub fn is_true(&self) -> bool {
        self.to_number() != 0
    }
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_text())
    }
}

/// `strtoint`: optional surrounding spaces and sign, then decimal digits; anything else gives 0.
/// Values outside the 32-bit range wrap.
pub fn string_to_number(s: &str) -> i32 {
    let t = s.trim();
    let (negative, digits) = match t.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, t.strip_prefix('+').unwrap_or(t)),
    };
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return 0;
    }
    let n = digits
        .bytes()
        .fold(0i64, |acc, b| (acc * 10 + (b - b'0') as i64) % (1i64 << 32));
    let n = n as u32 as i32;
    if negative { n.wrapping_neg() } else { n }
}

/// `strtoint`: Delphi's StrToInt, which PIL calls and turns any error into 0
/// (as PIRCH98 does). Its Val skips leading spaces only, takes one `-`/`+` or a `$` hex prefix
/// (up to 8 hex digits, not after a sign), and rejects anything after the number, an empty
/// number, and decimal values outside the 32-bit range.
pub fn delphi_str_to_int(s: &str) -> i32 {
    let t = s.trim_start_matches(' ');
    if let Some(hex) = t.strip_prefix('$') {
        let ok = !hex.is_empty() && hex.len() <= 8 && hex.bytes().all(|b| b.is_ascii_hexdigit());
        return if ok {
            u32::from_str_radix(hex, 16).map_or(0, |n| n as i32)
        } else {
            0
        };
    }
    let (negative, digits) = match t.as_bytes().first() {
        Some(b'-') => (true, &t[1..]),
        Some(b'+') => (false, &t[1..]),
        _ => (false, t),
    };
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return 0;
    }
    match digits.parse::<i64>() {
        Ok(n) if negative && n <= 1 << 31 => (-n) as i32,
        Ok(n) if !negative && n < 1 << 31 => n as i32,
        _ => 0,
    }
}

/// A literal from source (parsed as i64) as a PIL number, wrapping to 32 bits.
pub fn literal_number(n: i64) -> i32 {
    n as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn number_and_text_conversions() {
        assert_eq!(Value::Number(42).to_text(), "42");
        assert_eq!(Value::Number(-7).to_text(), "-7");
        assert_eq!(Value::Text("42".into()).to_number(), 42);
    }

    #[test]
    fn strtoint_accepts_spaces_and_sign_and_rejects_the_rest() {
        assert_eq!(string_to_number(" 12 "), 12);
        assert_eq!(string_to_number("-5"), -5);
        assert_eq!(string_to_number("+5"), 5);
        assert_eq!(string_to_number("12abc"), 0);
        assert_eq!(string_to_number(""), 0);
        assert_eq!(string_to_number("-"), 0);
    }

    #[test]
    fn numbers_wrap_at_32_bits() {
        assert_eq!(string_to_number("2147483648"), i32::MIN);
        assert_eq!(literal_number(4294967297), 1);
    }

    #[test]
    fn booleans_are_zero_and_one() {
        assert_eq!(Value::from_bool(true), Value::Number(1));
        assert_eq!(Value::from_bool(false), Value::Number(0));
        assert!(Value::Number(5).is_true());
        assert!(!Value::Text("".into()).is_true());
    }
}
