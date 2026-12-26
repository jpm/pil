//! Lexer behaviour, one rule per test. Sources: PIRCH's PIL reference and published scripts.

use pil::{Keyword as K, Location, Symbol as S, TokenKind as T, tokenize, tokenize_prefix};

/// Token kinds for `source`, without the trailing end-of-file token.
fn kinds(source: &str) -> Vec<T> {
    let tokens = tokenize(source).expect("should lex");
    assert_eq!(tokens.last().map(|t| &t.kind), Some(&T::EndOfFile));
    tokens
        .into_iter()
        .map(|t| t.kind)
        .filter(|k| *k != T::EndOfFile)
        .collect()
}

fn id(s: &str) -> T {
    T::Identifier(s.into())
}
fn kw(k: K) -> T {
    T::Keyword(k)
}
fn sym(s: S) -> T {
    T::Symbol(s)
}
fn st(s: &str) -> T {
    T::Str(s.into())
}

#[test]
fn assignment_and_arithmetic() {
    assert_eq!(
        kinds("numvar := 5 * 20;"),
        [
            id("numvar"),
            sym(S::Assign),
            T::Number(5),
            sym(S::Star),
            T::Number(20),
            sym(S::Semicolon)
        ]
    );
}

#[test]
fn string_variables_keep_their_dollar_prefix() {
    assert_eq!(
        kinds("$s := 'hello world';"),
        [
            id("$s"),
            sym(S::Assign),
            st("hello world"),
            sym(S::Semicolon)
        ]
    );
}

#[test]
fn keywords_are_case_insensitive_identifiers_keep_spelling() {
    assert_eq!(
        kinds("BEGIN Begin begin End"),
        [kw(K::Begin), kw(K::Begin), kw(K::Begin), kw(K::End)]
    );
    assert_eq!(kinds("MyVar"), [id("MyVar")]);
}

#[test]
fn doubled_quote_is_a_literal_quote() {
    assert_eq!(kinds("'it''s'"), [st("it's")]);
    assert_eq!(kinds("''"), [st("")]);
}

#[test]
fn braces_are_comments_except_inside_strings() {
    assert_eq!(
        kinds("a { a comment\n spanning lines } b"),
        [id("a"), id("b")]
    );
    assert_eq!(
        kinds("$s := '{not a comment}';"),
        [
            id("$s"),
            sym(S::Assign),
            st("{not a comment}"),
            sym(S::Semicolon)
        ]
    );
}

#[test]
fn two_character_symbols() {
    assert_eq!(
        kinds("a <> b <= c >= d"),
        [
            id("a"),
            sym(S::NotEqual),
            id("b"),
            sym(S::LessEqual),
            id("c"),
            sym(S::GreaterEqual),
            id("d")
        ]
    );
    assert_eq!(
        kinds("array[1..12] of string"),
        [
            kw(K::Array),
            sym(S::LeftBracket),
            T::Number(1),
            sym(S::Range),
            T::Number(12),
            sym(S::RightBracket),
            kw(K::Of),
            id("string")
        ]
    );
}

/// PIRCH32 0.82 onwards lexes `%` to the same token as `mod`. awaywin.pil, in
/// five published script packs, computes `(atime%3600)/60`.
#[test]
fn percent_is_mod() {
    assert_eq!(kinds("a%3600"), [id("a"), kw(K::Mod), T::Number(3600)]);
    assert_eq!(kinds("a % b"), kinds("a mod b"));
}

#[test]
fn word_operators_are_keywords() {
    assert_eq!(
        kinds("a mod b and not c shl 2 bitand d"),
        [
            id("a"),
            kw(K::Mod),
            id("b"),
            kw(K::And),
            kw(K::Not),
            id("c"),
            kw(K::Shl),
            T::Number(2),
            kw(K::BitAnd),
            id("d")
        ]
    );
}

#[test]
fn dollar_n_is_a_script_parameter() {
    assert_eq!(
        kinds("command('/msg ', $1, ' hi');"),
        [
            id("command"),
            sym(S::LeftParen),
            st("/msg "),
            sym(S::Comma),
            T::ParamWord(1),
            sym(S::Comma),
            st(" hi"),
            sym(S::RightParen),
            sym(S::Semicolon)
        ]
    );
    assert_eq!(kinds("$12"), [T::ParamWord(12)]);
}

#[test]
fn star_n_is_rest_of_parameters_where_an_operand_is_expected() {
    assert_eq!(
        kinds("$s := *2;"),
        [id("$s"), sym(S::Assign), T::ParamRest(2), sym(S::Semicolon)]
    );
    assert_eq!(
        kinds("f(*1)"),
        [
            id("f"),
            sym(S::LeftParen),
            T::ParamRest(1),
            sym(S::RightParen)
        ]
    );
    assert_eq!(kinds("$a + *3"), [id("$a"), sym(S::Plus), T::ParamRest(3)]);
}

#[test]
fn star_after_an_operand_is_multiplication() {
    assert_eq!(kinds("a *2"), [id("a"), sym(S::Star), T::Number(2)]);
    assert_eq!(
        kinds("(a)*2"),
        [
            sym(S::LeftParen),
            id("a"),
            sym(S::RightParen),
            sym(S::Star),
            T::Number(2)
        ]
    );
    assert_eq!(
        kinds("x[1]*3"),
        [
            id("x"),
            sym(S::LeftBracket),
            T::Number(1),
            sym(S::RightBracket),
            sym(S::Star),
            T::Number(3)
        ]
    );
}

#[test]
fn backslash_n_outside_a_string_is_a_char_code() {
    assert_eq!(
        kinds(r"$t := $t+\3+'x';"),
        [
            id("$t"),
            sym(S::Assign),
            id("$t"),
            sym(S::Plus),
            T::CharCode(3),
            sym(S::Plus),
            st("x"),
            sym(S::Semicolon)
        ]
    );
    assert_eq!(
        kinds(r"command('/msg ',\2,die,\2)"),
        [
            id("command"),
            sym(S::LeftParen),
            st("/msg "),
            sym(S::Comma),
            T::CharCode(2),
            sym(S::Comma),
            id("die"),
            sym(S::Comma),
            T::CharCode(2),
            sym(S::RightParen)
        ]
    );
    assert_eq!(
        kinds(r"'a\3b'"),
        [st(r"a\3b")],
        "inside a string a backslash is just a character"
    );
}

#[test]
fn ctrl_z_ends_the_source() {
    assert_eq!(kinds("a;\u{1A}garbage ' {"), [id("a"), sym(S::Semicolon)]);
}

#[test]
fn strings_may_span_lines() {
    assert_eq!(
        kinds("$ret := '\n';"),
        [id("$ret"), sym(S::Assign), st("\n"), sym(S::Semicolon)]
    );
}

#[test]
fn locations_are_one_based_and_crlf_is_one_line_break() {
    let locs: Vec<Location> = tokenize("a\r\n  := 1")
        .unwrap()
        .iter()
        .map(|t| t.location)
        .collect();
    assert_eq!(
        locs,
        [
            Location::new(1, 1),
            Location::new(2, 3),
            Location::new(2, 6),
            Location::new(2, 7)
        ]
    );
}

#[test]
fn an_unterminated_string_is_an_error() {
    assert_eq!(tokenize("'abc").unwrap_err().message, "unterminated string");
}

/// PIRCH98 skips a `{` comment until `}` or the end of the script, with no error.
#[test]
fn an_unterminated_comment_runs_to_the_end() {
    assert_eq!(
        kinds("x := 1; { never closed"),
        [id("x"), sym(S::Assign), T::Number(1), sym(S::Semicolon)]
    );
}

/// PIRCH98's identifier sets: start `$`, A–Z, a–z, `_`; continue with digits too, so `$`
/// may appear anywhere in a name, including at the end.
#[test]
fn dollars_anywhere_in_a_name_belong_to_it() {
    assert_eq!(kinds("a$b := 1"), [id("a$b"), sym(S::Assign), T::Number(1)]);
    assert_eq!(kinds("$a$ := 'x'"), [id("$a$"), sym(S::Assign), st("x")]);
    assert_eq!(kinds("$1"), [T::ParamWord(1)]);
}

#[test]
fn tokenize_prefix_keeps_tokens_before_an_error() {
    let (tokens, error) = tokenize_prefix("end\nmake an alias !!");
    let kinds: Vec<T> = tokens.into_iter().map(|t| t.kind).collect();
    assert_eq!(
        kinds,
        [kw(K::End), id("make"), id("an"), id("alias"), T::EndOfFile]
    );
    assert_eq!(error.unwrap().location, Location::new(2, 15));
}

#[test]
fn dollar_names_may_contain_digits_and_dollars() {
    // From published scripts: mail.pil: `$2ipaddr`; pirchmail.pil: `$$ipto`;
    // shadow.pil: `$spc$fixed`. Only `$` + digits alone is a parameter.
    assert_eq!(
        kinds("$4victims := 'x';"),
        [id("$4victims"), sym(S::Assign), st("x"), sym(S::Semicolon)]
    );
    assert_eq!(
        kinds("$2ipaddr $$ipto $spc$fixed"),
        [id("$2ipaddr"), id("$$ipto"), id("$spc$fixed")]
    );
    assert_eq!(
        kinds("$4+$5"),
        [T::ParamWord(4), sym(S::Plus), T::ParamWord(5)]
    );
}
