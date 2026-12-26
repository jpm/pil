//! Splits PIL source text into tokens.
//!
//! Rules follow PIRCH's own PIL reference ("PIL Language Definition"): `{ … }` comments,
//! `'…'` strings, `$name` string variables, case-insensitive keywords. Script parameters `$1`…
//! and `*1`… come from the /RUNSCRIPT docs. Behaviour the reference doesn't mention but real
//! scripts rely on is noted where it's handled. Where this lexer is more
//! lenient than PIRCH98's own, such as `''` as an escaped quote, which PIRCH lacks, no published
//! script we know of depends on it either way.

use crate::token::{Keyword, Location, Symbol, Token, TokenKind};
use std::fmt;

/// An error found while splitting PIL source into tokens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LexError {
    pub message: String,
    pub location: Location,
}

impl fmt::Display for LexError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.location, self.message)
    }
}

impl std::error::Error for LexError {}

/// Tokenizes `source`. A pure function: the same source always gives the same tokens.
/// The last token is always `EndOfFile`.
pub fn tokenize(source: &str) -> Result<Vec<Token>, LexError> {
    match tokenize_prefix(source) {
        (tokens, None) => Ok(tokens),
        (_, Some(error)) => Err(error),
    }
}

/// Tokenizes as far as possible. Returns the tokens before the first error (always ending in
/// `EndOfFile`, placed at the error) and the error, if any. The parser uses this because PIRCH
/// stops reading at a program's final `end`, so text after it may be anything.
pub fn tokenize_prefix(source: &str) -> (Vec<Token>, Option<LexError>) {
    // Ctrl-Z (0x1A) is the DOS end-of-file marker; old editors left it on saved files.
    let text: Vec<char> = source.chars().take_while(|&c| c != '\u{1A}').collect();
    Scanner {
        chars: &text,
        index: 0,
        line: 1,
        column: 1,
        tokens: Vec::new(),
    }
    .run()
}

/// Scanning state, local to a single `tokenize` call and never shared.
struct Scanner<'a> {
    chars: &'a [char],
    index: usize,
    line: u32,
    column: u32,
    tokens: Vec<Token>,
}

impl Scanner<'_> {
    fn run(mut self) -> (Vec<Token>, Option<LexError>) {
        let error = self.scan().err();
        let end = error
            .as_ref()
            .map_or_else(|| self.location(), |e| e.location);
        self.tokens.push(Token {
            kind: TokenKind::EndOfFile,
            location: end,
        });
        (self.tokens, error)
    }

    fn scan(&mut self) -> Result<(), LexError> {
        loop {
            self.skip_trivia()?;
            let Some(c) = self.peek(0) else { break };
            let start = self.location();
            let kind = if c == '\'' {
                TokenKind::Str(self.read_string(start)?)
            } else if c.is_ascii_digit() {
                TokenKind::Number(self.read_number())
            } else if c == '$' {
                // `$` names may contain digits and further `$`s (`$2ipaddr`, `$$ipto`,
                // `$spc$fixed`, all in published scripts). `$` + digits alone is a parameter.
                let word = self.read_dollar_word();
                match word[1..].parse::<u32>() {
                    Ok(n) if word[1..].bytes().all(|b| b.is_ascii_digit()) => {
                        TokenKind::ParamWord(n)
                    }
                    _ => TokenKind::Identifier(word),
                }
            } else if is_identifier_start(c) {
                let word = self.read_word();
                Keyword::from_word(&word).map_or(TokenKind::Identifier(word), TokenKind::Keyword)
            } else if c == '\\' && self.peek(1).is_some_and(|d| d.is_ascii_digit()) {
                self.advance();
                TokenKind::CharCode(self.read_number() as u32)
            } else if c == '*'
                && self.peek(1).is_some_and(|d| d.is_ascii_digit())
                && !self.previous_is_operand()
            {
                self.advance();
                TokenKind::ParamRest(self.read_number() as u32)
            } else if c == '%' {
                // PIRCH32 0.82+ lexes `%` to `mod`'s token.
                self.advance();
                TokenKind::Keyword(Keyword::Mod)
            } else if let Some(s) = self.read_symbol() {
                TokenKind::Symbol(s)
            } else {
                return Err(LexError {
                    message: format!("unexpected character '{c}'"),
                    location: start,
                });
            };
            self.tokens.push(Token {
                kind,
                location: start,
            });
        }
        Ok(())
    }

    fn peek(&self, offset: usize) -> Option<char> {
        self.chars.get(self.index + offset).copied()
    }

    fn location(&self) -> Location {
        Location::new(self.line, self.column)
    }

    /// Moves past one character. `\r\n` counts as a single line break, like a lone `\n` or `\r`.
    fn advance(&mut self) {
        let c = self.chars[self.index];
        self.index += 1;
        if c == '\n' || (c == '\r' && self.peek(0) != Some('\n')) {
            self.line += 1;
            self.column = 1;
        } else if c != '\r' {
            self.column += 1;
        }
    }

    /// Whether the last token ends an operand, so a following `*` means multiplication.
    fn previous_is_operand(&self) -> bool {
        matches!(
            self.tokens.last().map(|t| &t.kind),
            Some(
                TokenKind::Identifier(_)
                    | TokenKind::Number(_)
                    | TokenKind::Str(_)
                    | TokenKind::ParamWord(_)
                    | TokenKind::ParamRest(_)
                    | TokenKind::CharCode(_)
                    | TokenKind::Symbol(Symbol::RightParen | Symbol::RightBracket)
            )
        )
    }

    fn skip_trivia(&mut self) -> Result<(), LexError> {
        while let Some(c) = self.peek(0) {
            if c.is_whitespace() {
                self.advance();
            } else if c == '{' {
                // To `}` or, as in PIRCH98, the end of the script: no error either way.
                while self.peek(0).is_some_and(|d| d != '}') {
                    self.advance();
                }
                if self.peek(0).is_some() {
                    self.advance();
                }
            } else {
                break;
            }
        }
        Ok(())
    }

    /// Reads `'…'`. `''` is an escaped quote. Line breaks are allowed inside strings: real
    /// scripts rely on it, e.g. `$ret := '<newline>';` to build a newline.
    fn read_string(&mut self, start: Location) -> Result<String, LexError> {
        self.advance(); // opening quote
        let mut value = String::new();
        while let Some(c) = self.peek(0) {
            self.advance();
            if c == '\'' {
                if self.peek(0) == Some('\'') {
                    self.advance();
                    value.push('\'');
                } else {
                    return Ok(value);
                }
            } else {
                value.push(c);
            }
        }
        Err(LexError {
            message: "unterminated string".into(),
            location: start,
        })
    }

    fn read_number(&mut self) -> i64 {
        let mut n: i64 = 0;
        while let Some(d) = self.peek(0).and_then(|c| c.to_digit(10)) {
            n = n.saturating_mul(10).saturating_add(d as i64);
            self.advance();
        }
        n
    }

    fn read_word(&mut self) -> String {
        let mut word = String::new();
        while let Some(c) = self.peek(0).filter(|&c| is_identifier_part(c)) {
            word.push(c);
            self.advance();
        }
        word
    }

    /// Reads `$` followed by identifier characters, digits and `$`s (all part of the name, as
    /// in PIRCH98's identifier set).
    fn read_dollar_word(&mut self) -> String {
        self.read_word()
    }

    fn read_symbol(&mut self) -> Option<Symbol> {
        let c = self.peek(0)?;
        if let Some(s) = self.peek(1).and_then(|n| Symbol::two_char(c, n)) {
            self.advance();
            self.advance();
            return Some(s);
        }
        let s = Symbol::one_char(c)?;
        self.advance();
        Some(s)
    }
}

fn is_identifier_start(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_'
}

/// PIRCH98's identifier characters after the first: letters, digits, `_` and `$`.
fn is_identifier_part(c: char) -> bool {
    is_identifier_start(c) || c.is_ascii_digit() || c == '$'
}
