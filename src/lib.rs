//! PIL (PIRCH Interpreted Language) engine: lexer, parser and interpreter.
//!
//! Portable and UI-free. The public API is pure functions over immutable values; side effects
//! (IRC, GUI, files, the clock) go through [`Host`], which each app implements.
//!
//! ```
//! use pil::host::testing::FakeHost;
//! use pil::interp::{Limits, ScriptState, run};
//!
//! let program = pil::parse("begin writeln('Hello, ', $1); end")?;
//! let mut host = FakeHost::new();
//! run(&program, &mut ScriptState::default(), "joe", &mut host, Limits::default())?;
//! assert_eq!(host.output, ["Hello, joe"]);
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

pub mod ast;
pub mod datetime;
pub mod debug;
pub mod encoding;
pub mod files;
pub mod gui;
pub mod highlight;
pub mod host;
pub mod include;
pub mod ini;
pub mod interp;
pub mod lexer;
pub mod ops;
pub mod parser;
pub mod sexpr;
mod stack;
pub mod stdlib;
pub mod token;
pub mod value;

pub use encoding::{decode_text, decode_windows_1252};
pub use host::Host;
pub use include::expand_includes;
pub use lexer::{LexError, tokenize, tokenize_prefix};
pub use parser::{ParseError, parse};
pub use token::{Keyword, Location, Symbol, Token, TokenKind};
pub use value::Value;
