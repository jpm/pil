//! `{$I [NAME]}` / `{$INCLUDE [NAME]}`: PIRCH98's include directive. PIRCH98 splices the
//! named alias's text into the source right after the directive's `}` and lexes on
//! from there; a missing module is "Include module not found".

use pil::host::testing::FakeHost;
use pil::interp::{Limits, ScriptState, run};
use pil::{expand_includes, parse};

fn lib(name: &str) -> Option<String> {
    match name.to_ascii_lowercase().as_str() {
        "[functs]" => Some("function Add(x,y:value): value;\r\n begin\r\n Add := x + y;\r\n end;\r\n\r\nbegin\r\n end".into()),
        "[a]" => Some("{$i [b]} x := 1;".into()),
        "[b]" => Some("y := 2;".into()),
        "[loop]" => Some("{$i [loop]}".into()),
        _ => None,
    }
}

fn expand(src: &str) -> Result<String, String> {
    expand_includes(src, &lib).map_err(|e| e.to_string())
}

#[test]
fn inserts_the_module_right_after_the_directive() {
    assert_eq!(
        expand("{$i [b]} z := 3;").unwrap(),
        "{$i [b]}y := 2; z := 3;"
    );
}

#[test]
fn both_spellings_and_any_case_work() {
    assert_eq!(expand("{$INCLUDE [B]}").unwrap(), "{$INCLUDE [B]}y := 2;");
    assert_eq!(expand("{$I   [b]  }").unwrap(), "{$I   [b]  }y := 2;");
}

#[test]
fn includes_inside_included_text_are_expanded() {
    assert_eq!(
        expand("{$i [a]}").unwrap(),
        "{$i [a]}{$i [b]}y := 2; x := 1;"
    );
}

#[test]
fn a_missing_module_is_reported_at_the_directive() {
    assert_eq!(
        expand("x := 1;\r\n  {$i [nope]}").unwrap_err(),
        "2:3: Include module not found: [nope]"
    );
}

#[test]
fn an_include_loop_is_an_error_not_a_hang() {
    assert!(expand("{$i [loop]}").unwrap_err().contains("Include"));
}

#[test]
fn other_comments_and_strings_are_left_alone() {
    // PIRCH32-era commented-out code stays a comment.
    let src = "{$flood := 1} $s := '{$i [b]}'; { $i [b] }";
    assert_eq!(expand(src).unwrap(), src);
}

#[test]
fn the_pirch_tips_page_example_prints_eleven() {
    // pirch.simplenet.com/pirch/tips.htm: [caller] uses Add from [functs].
    let caller = "{$i [functs]}\r\n begin\r\n test := Add(5,6);\r\n writeln(test);\r\n end";
    let program = parse(&expand(caller).unwrap()).expect("parses");
    let mut host = FakeHost::default();
    run(
        &program,
        &mut ScriptState::default(),
        "",
        &mut host,
        Limits::default(),
    )
    .unwrap();
    assert_eq!(host.output, ["11"]);
}
