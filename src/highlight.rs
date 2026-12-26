//! Syntax colouring for the Scripts window. Scans like the lexer (`{ … }` comments, `'…'`
//! strings with `''`, `$names`, `$1`/`*1` parameters, `\N` character codes, numbers,
//! keywords) but never fails, so a half-typed script still colours. Positions are UTF-16
//! offsets, as AppKit's text system counts.

use crate::token::Keyword;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Style {
    Comment,
    Str,
    Number,
    Keyword,
    /// A built-in procedure or function (`writeln`, `strpos`, `createwindow`, …).
    Builtin,
    /// A `$name` string variable or PIRCH global.
    Variable,
    /// `$1`…, `*1`…: script parameters.
    Param,
    /// `\N` outside a string.
    CharCode,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    /// UTF-16 offset and length.
    pub start: usize,
    pub len: usize,
    pub style: Style,
}

/// Every built-in procedure and function name (lowercase), as the interpreter implements them.
pub const BUILTINS: &[&str] = &[
    "addressmask",
    "breathe",
    "char",
    "command",
    "creategadget",
    "createwindow",
    "ddepoke",
    "dderequest",
    "destroywindow",
    "fileexists",
    "filequery",
    "fileread",
    "filesize",
    "filewrite",
    "getwindowattr",
    "getwindowhandle",
    "getwindowtext",
    "halt",
    "hasvoice",
    "iniread",
    "iniwrite",
    "inputquery",
    "inttostr",
    "iptolongip",
    "isop",
    "line",
    "lineto",
    "listappend",
    "listclear",
    "listcount",
    "listdelete",
    "listget",
    "listinsert",
    "listsearch",
    "listselection",
    "listsetselection",
    "loadfromfile",
    "longiptoip",
    "messagebox",
    "moveto",
    "navigateweb",
    "nickcount",
    "nicklist",
    "ord",
    "random",
    "rectangle",
    "rgb",
    "savetofile",
    "setbrush",
    "setevent",
    "setpen",
    "setwindowattr",
    "setwindowtext",
    "snickcount",
    "snicklist",
    "strcopy",
    "strdel",
    "strins",
    "strlen",
    "strlower",
    "strmatch",
    "strpos",
    "strtoint",
    "strtoken",
    "strtounixtime",
    "strupper",
    "textout",
    "unixtime",
    "unixtimetostr",
    "userlevel",
    "whereis",
    "writeln",
];

/// The coloured spans of `source`, in order, not overlapping. Plain text has no span.
pub fn highlight(source: &str) -> Vec<Span> {
    let chars: Vec<char> = source.chars().collect();
    // UTF-16 offset of each char index (and one past the end).
    let mut at = Vec::with_capacity(chars.len() + 1);
    let mut n = 0;
    for c in &chars {
        at.push(n);
        n += c.len_utf16();
    }
    at.push(n);
    let mut spans = Vec::new();
    let mut push = |from: usize, to: usize, style: Style| {
        if to > from {
            spans.push(Span {
                start: at[from],
                len: at[to] - at[from],
                style,
            });
        }
    };
    // PIRCH98's identifier characters: `$` may appear anywhere in a name.
    let word = |c: char| c.is_alphanumeric() || c == '_' || c == '$';
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let start = i;
        if c == '{' {
            i += 1;
            while i < chars.len() && chars[i] != '}' {
                i += 1;
            }
            i = (i + 1).min(chars.len());
            push(start, i, Style::Comment);
        } else if c == '\'' {
            i += 1;
            loop {
                match chars.get(i) {
                    None => break,
                    Some('\'') if chars.get(i + 1) == Some(&'\'') => i += 2,
                    Some('\'') => {
                        i += 1;
                        break;
                    }
                    Some(_) => i += 1,
                }
            }
            push(start, i, Style::Str);
        } else if c == '$' || (c == '*' && chars.get(i + 1).is_some_and(char::is_ascii_digit)) {
            i += 1;
            let digits = chars.get(i).is_some_and(char::is_ascii_digit);
            while i < chars.len() && (word(chars[i]) || chars[i] == '$') {
                i += 1;
            }
            let all_digits = chars[start + 1..i].iter().all(char::is_ascii_digit);
            push(
                start,
                i,
                if digits && all_digits || c == '*' {
                    Style::Param
                } else {
                    Style::Variable
                },
            );
        } else if c == '\\' && chars.get(i + 1).is_some_and(char::is_ascii_digit) {
            i += 1;
            while i < chars.len() && chars[i].is_ascii_digit() {
                i += 1;
            }
            push(start, i, Style::CharCode);
        } else if c.is_ascii_digit() {
            while i < chars.len() && chars[i].is_ascii_alphanumeric() {
                i += 1;
            }
            push(start, i, Style::Number);
        } else if word(c) {
            while i < chars.len() && word(chars[i]) {
                i += 1;
            }
            let name: String = chars[start..i]
                .iter()
                .collect::<String>()
                .to_ascii_lowercase();
            if Keyword::from_word(&name).is_some() {
                push(start, i, Style::Keyword);
            } else if BUILTINS.contains(&name.as_str()) {
                push(start, i, Style::Builtin);
            }
        } else {
            i += 1;
        }
    }
    spans
}

/// A procedure or function in a script, for the Scripts window's outline.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutlineItem {
    pub name: String,
    pub is_function: bool,
    /// 1-based.
    pub line: u32,
}

/// The script's procedures and functions in source order: from the parser when the script
/// compiles, else from lines starting with `procedure` or `function` (so it works mid-edit).
pub fn outline(source: &str) -> Vec<OutlineItem> {
    if let Ok(program) = crate::parse(source) {
        return program
            .decls
            .iter()
            .filter_map(|d| match d {
                crate::ast::Decl::Routine(r) => Some(OutlineItem {
                    name: r.name.clone(),
                    is_function: r.kind == crate::ast::RoutineKind::Function,
                    line: r.location.line,
                }),
                _ => None,
            })
            .collect();
    }
    source
        .lines()
        .enumerate()
        .filter_map(|(i, line)| {
            let t = line.trim_start();
            let lower = t.to_ascii_lowercase();
            let (is_function, rest) = if lower.starts_with("procedure ") {
                (false, &t[10..])
            } else if lower.starts_with("function ") {
                (true, &t[9..])
            } else {
                return None;
            };
            let name: String = rest
                .trim_start()
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            (!name.is_empty()).then(|| OutlineItem {
                name,
                is_function,
                line: u32::try_from(i + 1).unwrap_or(u32::MAX),
            })
        })
        .collect()
}

/// The line where the main block's statements start: from the parser, else the last line
/// that is an unindented `begin` (1 if none).
pub fn main_block_line(source: &str) -> u32 {
    if let Some(first) = crate::parse(source)
        .ok()
        .and_then(|p| p.body.first().map(|s| s.location.line))
    {
        return first;
    }
    source
        .lines()
        .enumerate()
        .filter(|(_, l)| l.to_ascii_lowercase().starts_with("begin"))
        .map(|(i, _)| u32::try_from(i + 1).unwrap_or(1))
        .last()
        .unwrap_or(1)
}
