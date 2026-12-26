//! Tokens produced by the lexer.

use std::fmt;

/// A position in PIL source text (1-based line and column, counted in characters).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Location {
    pub line: u32,
    pub column: u32,
}

impl Location {
    pub const fn new(line: u32, column: u32) -> Self {
        Self { line, column }
    }
}

impl fmt::Display for Location {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.line, self.column)
    }
}

/// PIL reserved words. PIL is case-insensitive, like Pascal.
///
/// The reference lists BEGIN END FOR TO WHILE DO IF THEN ELSE VAR; the grammar sections add
/// REPEAT UNTIL CASE OF ARRAY PROCEDURE FUNCTION and the word operators. CONST arrived in
/// PIRCH98.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Keyword {
    Begin,
    End,
    For,
    To,
    While,
    Do,
    If,
    Then,
    Else,
    Var,
    Repeat,
    Until,
    Case,
    Of,
    Array,
    Procedure,
    Function,
    Const,
    And,
    Or,
    Not,
    Xor,
    Mod,
    Shl,
    Shr,
    BitAnd,
    BitOr,
    BitXor,
    BitNot,
}

impl Keyword {
    /// Looks a word up case-insensitively.
    pub fn from_word(word: &str) -> Option<Self> {
        use Keyword::*;
        Some(match word.to_ascii_lowercase().as_str() {
            "begin" => Begin,
            "end" => End,
            "for" => For,
            "to" => To,
            "while" => While,
            "do" => Do,
            "if" => If,
            "then" => Then,
            "else" => Else,
            "var" => Var,
            "repeat" => Repeat,
            "until" => Until,
            "case" => Case,
            "of" => Of,
            "array" => Array,
            "procedure" => Procedure,
            "function" => Function,
            "const" => Const,
            "and" => And,
            "or" => Or,
            "not" => Not,
            "xor" => Xor,
            "mod" => Mod,
            "shl" => Shl,
            "shr" => Shr,
            "bitand" => BitAnd,
            "bitor" => BitOr,
            "bitxor" => BitXor,
            "bitnot" => BitNot,
            _ => return None,
        })
    }
}

/// Punctuation and symbolic operators.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Symbol {
    Assign,       // :=
    NotEqual,     // <>
    LessEqual,    // <=
    GreaterEqual, // >=
    Range,        // ..
    Plus,
    Minus,
    Star,
    Slash,
    Caret,
    Equal,
    Less,
    Greater,
    LeftParen,
    RightParen,
    LeftBracket,
    RightBracket,
    Comma,
    Semicolon,
    Colon,
    Dot,
}

impl Symbol {
    /// The symbol as written in source.
    pub fn text(self) -> &'static str {
        match self {
            Self::Assign => ":=",
            Self::NotEqual => "<>",
            Self::LessEqual => "<=",
            Self::GreaterEqual => ">=",
            Self::Range => "..",
            Self::Plus => "+",
            Self::Minus => "-",
            Self::Star => "*",
            Self::Slash => "/",
            Self::Caret => "^",
            Self::Equal => "=",
            Self::Less => "<",
            Self::Greater => ">",
            Self::LeftParen => "(",
            Self::RightParen => ")",
            Self::LeftBracket => "[",
            Self::RightBracket => "]",
            Self::Comma => ",",
            Self::Semicolon => ";",
            Self::Colon => ":",
            Self::Dot => ".",
        }
    }

    pub fn two_char(a: char, b: char) -> Option<Self> {
        Some(match (a, b) {
            (':', '=') => Self::Assign,
            ('<', '>') => Self::NotEqual,
            ('<', '=') => Self::LessEqual,
            ('>', '=') => Self::GreaterEqual,
            ('.', '.') => Self::Range,
            _ => return None,
        })
    }

    pub fn one_char(c: char) -> Option<Self> {
        Some(match c {
            '+' => Self::Plus,
            '-' => Self::Minus,
            '*' => Self::Star,
            '/' => Self::Slash,
            '^' => Self::Caret,
            '=' => Self::Equal,
            '<' => Self::Less,
            '>' => Self::Greater,
            '(' => Self::LeftParen,
            ')' => Self::RightParen,
            '[' => Self::LeftBracket,
            ']' => Self::RightBracket,
            ',' => Self::Comma,
            ';' => Self::Semicolon,
            ':' => Self::Colon,
            '.' => Self::Dot,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokenKind {
    /// A variable or routine name. String variables keep their leading `$` (e.g. `$s`).
    Identifier(String),
    Keyword(Keyword),
    Number(i64),
    Str(String),
    /// `$1`…`$nn`: a single space-delimited script parameter.
    ParamWord(u32),
    /// `*1`…`*nn`: the parameters from position n to the end.
    ParamRest(u32),
    /// `\N` written outside a string: the one-character string with code N (e.g. `\3` mIRC
    /// color, `\2` bold). Very common in real scripts, absent from the reference.
    CharCode(u32),
    Symbol(Symbol),
    EndOfFile,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    pub location: Location,
}

impl fmt::Display for TokenKind {
    /// How a token is described in error messages.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Identifier(n) => write!(f, "'{n}'"),
            Self::Keyword(k) => write!(f, "'{}'", format!("{k:?}").to_ascii_lowercase()),
            Self::Number(n) => write!(f, "'{n}'"),
            Self::Str(_) => write!(f, "a string"),
            Self::ParamWord(n) => write!(f, "'${n}'"),
            Self::ParamRest(n) => write!(f, "'*{n}'"),
            Self::CharCode(n) => write!(f, "'\\{n}'"),
            Self::Symbol(s) => write!(f, "'{}'", s.text()),
            Self::EndOfFile => write!(f, "end of file"),
        }
    }
}
