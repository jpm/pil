//! PIRCH98's include directive, `{$I [NAME]}` or `{$INCLUDE [NAME]}`.
//!
//! PIRCH98 handles it while lexing: when a comment's first character is `$`, the word
//! after it names a directive; for `$I`/`$INCLUDE` the next word names an alias, whose text is
//! spliced into the source right after the comment's `}`. Lexing then continues
//! into the spliced text, so includes may nest. A missing alias is "Include module not found".
//! Other `{$…}` comments stay comments here: PIRCH32-era scripts rely on that, although PIRCH98
//! rejected them.
//!
//! Splicing happens before parsing, on text, as in PIRCH, so line numbers in later errors count
//! the spliced lines, as PIRCH's did.

use crate::parser::ParseError;
use crate::token::Location;

/// More nesting than any real script needs; PIRCH itself had no guard and would loop.
const MAX_INCLUDES: usize = 64;

/// Expands every include directive in `source`, looking module names (e.g. `[math]`) up with
/// `module`. Pure: the same source and lookup always give the same result.
pub fn expand_includes(
    source: &str,
    module: &dyn Fn(&str) -> Option<String>,
) -> Result<String, ParseError> {
    let mut text: Vec<char> = source.chars().collect();
    let mut i = 0;
    let mut spliced = 0;
    while i < text.len() {
        match text[i] {
            '\'' => {
                // A string runs to the next quote (PIRCH has no '' escape).
                i = find(&text, i + 1, '\'').map_or(text.len(), |q| q + 1);
            }
            '{' => {
                let close = find(&text, i + 1, '}');
                let body: String = text[i + 1..close.unwrap_or(text.len())].iter().collect();
                let after = close.map_or(text.len(), |c| c + 1);
                if let Some(name) = include_name(&body) {
                    let location = location_of(&text, i);
                    let Some(module_text) = module(&name) else {
                        return Err(ParseError {
                            message: format!("Include module not found: {name}"),
                            location,
                        });
                    };
                    spliced += 1;
                    if spliced > MAX_INCLUDES {
                        return Err(ParseError {
                            message: format!(
                                "Include nests too deeply (is {name} including itself?)"
                            ),
                            location,
                        });
                    }
                    text.splice(after..after, module_text.chars());
                }
                i = after;
            }
            _ => i += 1,
        }
    }
    Ok(text.into_iter().collect())
}

/// The module named by an include directive's comment body (`$I [math]` → `[math]`).
fn include_name(body: &str) -> Option<String> {
    let mut words = body.split([' ', '\0']).filter(|w| !w.is_empty());
    let directive = words.next()?;
    if !body.starts_with('$')
        || !matches!(directive.to_ascii_uppercase().as_str(), "$I" | "$INCLUDE")
    {
        return None;
    }
    words.next().map(str::to_string)
}

fn find(text: &[char], from: usize, c: char) -> Option<usize> {
    text[from.min(text.len())..]
        .iter()
        .position(|&d| d == c)
        .map(|p| p + from)
}

/// 1-based line and column of `index`, counting `\r\n`, `\n` or a lone `\r` as one break.
fn location_of(text: &[char], index: usize) -> Location {
    let (mut line, mut column) = (1, 1);
    let mut k = 0;
    while k < index {
        match text[k] {
            '\r' if text.get(k + 1) == Some(&'\n') => {
                k += 1;
                line += 1;
                column = 1;
            }
            '\r' | '\n' => {
                line += 1;
                column = 1;
            }
            _ => column += 1,
        }
        k += 1;
    }
    Location::new(line, column)
}
