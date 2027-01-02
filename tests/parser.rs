//! Parser behaviour. Expected trees are written as S-expressions (see src/sexpr.rs).
//! Sources: PIRCH's PIL reference and published scripts.

use pil::{parse, sexpr};

/// Parses `source` and renders the whole program.
fn p(source: &str) -> String {
    sexpr::program(&parse(source).unwrap_or_else(|e| panic!("parse failed: {e}\n{source}")))
}

/// Parses `x := <expr>;` and renders just the expression.
fn e(expr: &str) -> String {
    let prog = parse(&format!("x := {expr};")).unwrap_or_else(|err| panic!("parse failed: {err}"));
    let rendered = sexpr::stmt(&prog.body[0]);
    rendered
        .strip_prefix("(:= x ")
        .and_then(|r| r.strip_suffix(')'))
        .unwrap()
        .to_string()
}

fn err(source: &str) -> String {
    parse(source).expect_err("should fail").to_string()
}

// ---- Expressions ---------------------------------------------------------------------------

#[test]
fn literals_and_parameters() {
    assert_eq!(e("5"), "5");
    assert_eq!(e("'hi'"), "\"hi\"");
    assert_eq!(e(r"\3"), r"\3");
    assert_eq!(e("$1"), "$1");
    assert_eq!(e("*2"), "*2");
    assert_eq!(e("$me"), "$me");
}

#[test]
fn multiplication_binds_tighter_than_addition() {
    assert_eq!(e("2 + 3 * 4"), "(+ 2 (* 3 4))");
    assert_eq!(e("4 * (3 + 2)"), "(* 4 (+ 3 2))");
}

#[test]
fn operators_are_left_associative() {
    assert_eq!(e("10 - 3 - 2"), "(- (- 10 3) 2)");
    assert_eq!(e("2 ^ 3 ^ 2"), "(^ (^ 2 3) 2)");
}

#[test]
fn power_binds_tighter_than_multiplication_and_unary_tighter_than_power() {
    assert_eq!(e("2 * 3 ^ 2"), "(* 2 (^ 3 2))");
    assert_eq!(e("-2 ^ 2"), "(^ (neg 2) 2)");
}

#[test]
fn comparisons_bind_tighter_than_and_or() {
    // Reference precedence table: AND/OR/XOR are lowest. Published scripts rely on this
    // 1,022 times, e.g. `if y1=1 and x1=1 then`. (In Pascal this would be a type error.)
    assert_eq!(e("y1 = 1 and x1 = 1"), "(and (= y1 1) (= x1 1))");
    assert_eq!(
        e("a <> 0 or b >= 2 xor c < 3"),
        "(xor (or (<> a 0) (>= b 2)) (< c 3))"
    );
}

#[test]
fn not_applies_to_the_next_operand() {
    assert_eq!(
        e("isop($c, $me) and not isop($c, $nick)"),
        "(and (call isop $c $me) (not (call isop $c $nick)))"
    );
}

#[test]
fn string_concatenation_uses_plus() {
    assert_eq!(e(r"$t + \3 + 'x'"), r#"(+ (+ $t \3) "x")"#);
}

#[test]
fn word_operators() {
    assert_eq!(e("a mod b shl 2"), "(shl (mod a b) 2)");
    assert_eq!(e("a bitand b bitor c"), "(bitor (bitand a b) c)");
    assert_eq!(e("bitnot a"), "(bitnot a)");
}

#[test]
fn calls_elements_and_bare_names() {
    assert_eq!(e("strcopy($s, 1, 3)"), "(call strcopy $s 1 3)");
    assert_eq!(e("unixtime"), "unixtime");
    assert_eq!(e("unixtime()"), "(call unixtime)");
    assert_eq!(e("arr[i + 1]"), "(at arr (+ i 1))");
}

// ---- Statements ----------------------------------------------------------------------------

#[test]
fn assignment_to_variable_and_element() {
    assert_eq!(
        p("a := 1; arr[2] := 'x';"),
        r#"(:= a 1) (:= (at arr 2) "x")"#
    );
}

#[test]
fn procedure_calls_with_and_without_parentheses() {
    assert_eq!(
        p("writeln('hi'); halt; breathe();"),
        r#"(call writeln "hi") (call halt) (call breathe)"#
    );
}

#[test]
fn if_then_else_and_else_if_chains() {
    assert_eq!(
        p("if a <> 0 then writeln('x') else writeln('y');"),
        r#"(if (<> a 0) (call writeln "x") (call writeln "y"))"#
    );
    assert_eq!(
        p("if a = 0 then b := 1 else if a < 10 then b := 2;"),
        "(if (= a 0) (:= b 1) (if (< a 10) (:= b 2)))"
    );
}

#[test]
fn dangling_else_binds_to_the_nearest_if() {
    assert_eq!(
        p("if a then if b then x := 1 else x := 2;"),
        "(if a (if b (:= x 1) (:= x 2)))"
    );
}

#[test]
fn compound_statements() {
    assert_eq!(
        p("if x then begin a := 1; b := 2; end;"),
        "(if x (begin (:= a 1) (:= b 2)))"
    );
    assert_eq!(
        p("if x then begin a := 1; b := 2 end;"),
        "(if x (begin (:= a 1) (:= b 2)))",
        "last ; before end is optional"
    );
}

#[test]
fn loops() {
    assert_eq!(
        p("while a <= 10 do a := a + 1;"),
        "(while (<= a 10) (:= a (+ a 1)))"
    );
    assert_eq!(
        p("for i := 1 to 10 do writeln(i);"),
        "(for i 1 10 (call writeln i))"
    );
    assert_eq!(
        p("repeat a := a + 1; writeln(a); until a > 10;"),
        "(repeat (:= a (+ a 1)) (call writeln a) until (> a 10))"
    );
}

#[test]
fn case_with_multiple_labels_and_else() {
    assert_eq!(
        p("case suit of 0 : s := 'S'; 1, 2 : s := 'H'; else s := '?'; end;"),
        r#"(case suit ((0) (:= s "S")) ((1 2) (:= s "H")) (else (:= s "?")))"#
    );
}

#[test]
fn empty_statements_are_allowed() {
    assert_eq!(p("a := 1;; ;b := 2;"), "(:= a 1) () () (:= b 2)");
}

// ---- Declarations --------------------------------------------------------------------------

#[test]
fn var_sections_with_arrays() {
    assert_eq!(
        p("var n : value; i, j : value; s : array[1..12] of string; begin end"),
        "(var (n : value) (i j : value) (s : (array 1 12 string)))"
    );
}

#[test]
fn const_sections() {
    assert_eq!(
        p("const five = 5; name = 'x'; begin end"),
        r#"(const (five 5) (name "x"))"#
    );
}

#[test]
fn procedures_with_value_and_var_parameters() {
    assert_eq!(
        p(
            "procedure p(var s : string; n, m : value); var t : string; begin s := t; end; begin p($a, 1, 2); end"
        ),
        "(procedure p ((var s : string) (n m : value)) (var (t : string)) (begin (:= s t))) (call p $a 1 2)"
    );
}

#[test]
fn functions_return_by_assigning_their_name() {
    assert_eq!(
        p(
            "function multiply(a, b : value) : value; begin multiply := a * b; end; begin x := multiply(2, 3); end"
        ),
        "(function multiply ((a b : value)) : value (begin (:= multiply (* a b)))) (:= x (call multiply 2 3))"
    );
}

#[test]
fn procedures_without_parameters() {
    assert_eq!(
        p("procedure tick; begin breathe; end; begin tick; end"),
        "(procedure tick () (begin (call breathe))) (call tick)"
    );
}

// ---- Program shapes (all seen in published scripts) -----------------------------------------------

#[test]
fn main_block_may_end_with_dot_semicolon_or_nothing() {
    assert_eq!(p("begin a := 1; end."), "(:= a 1)");
    assert_eq!(p("begin a := 1; end;"), "(:= a 1)");
    assert_eq!(
        p("begin a := 1; End"),
        "(:= a 1)",
        "some scripts end with a bare End"
    );
}

#[test]
fn old_scripts_are_plain_statement_lists() {
    // 0.82-era scripts (112 of the 684 we collected) have no begin…end around the main code.
    assert_eq!(
        p("$t := ''; command('/msg ', $1); "),
        r#"(:= $t "") (call command "/msg " $1)"#
    );
}

#[test]
fn a_stray_end_closes_a_statement_list() {
    // blocks.pil: a begin-less script that still ends with `end`.
    assert_eq!(p("a := 1;\nb := 2;\nend"), "(:= a 1) (:= b 2)");
}

#[test]
fn text_after_the_final_end_is_ignored() {
    // WARCARDS.PIL has plain-text install instructions (with `!!`) after its final `end`.
    assert_eq!(
        p("begin a := 1; end\n\nmake an alias called war8\n\\2 The game war has started!! \\2"),
        "(:= a 1)"
    );
}

#[test]
fn blocks_followed_by_a_semicolon_continue_the_program() {
    assert_eq!(p("begin a := 1; end; b := 2;"), "(begin (:= a 1)) (:= b 2)");
}

// ---- Errors --------------------------------------------------------------------------------

#[test]
fn errors_carry_a_location() {
    assert_eq!(err("a := ;"), "1:6: expected an expression, found ';'");
    assert_eq!(
        err("if a then"),
        "1:10: expected a statement, found end of file"
    );
}

#[test]
fn lex_errors_before_the_end_of_the_program_are_reported() {
    assert_eq!(err("a := 1 ? 2;"), "1:8: unexpected character '?'");
}

// ---- Optional semicolons (130+ published scripts rely on this) --------------------------------

#[test]
fn semicolons_between_statements_are_optional() {
    // scream.pil: `msglen := strlen($msg)` then `for …` on the next line.
    assert_eq!(
        p("msglen := strlen($msg)\nfor i := 1 to 3 do x := i;"),
        "(:= msglen (call strlen $msg)) (for i 1 3 (:= x i))"
    );
    // VERTCB.PIL: `if b = 5 then bcolor := 13` then `if b = 6 …`.
    assert_eq!(
        p("if x then begin if b = 5 then c := 13\n if b = 6 then c := 15; end;"),
        "(if x (begin (if (= b 5) (:= c 13)) (if (= b 6) (:= c 15))))"
    );
}

#[test]
fn a_top_level_block_followed_by_more_statements_continues() {
    // SENDER.PIL: a top-level `begin … end` with no `;`, then more code.
    assert_eq!(p("begin a := 1 end\nb := 2;"), "(begin (:= a 1)) (:= b 2)");
}

#[test]
fn trailing_text_that_happens_to_parse_for_a_while_is_still_ignored() {
    // The words parse as calls (`make`, `an`, …) until `\2 …` breaks; everything after the
    // final `end` is dropped, not half-kept.
    assert_eq!(
        p("begin a := 1; end\nmake an alias\n\\2 The game!! \\2"),
        "(:= a 1)"
    );
}

// ---- Older dialects and tolerated sloppiness -----------------------------------------------

#[test]
fn empty_arguments_are_kept_as_omitted() {
    // showme.pil: `command('/display > ',$wn,' ',\17,,$msg)`; mp3p.pil ends with `,)`.
    assert_eq!(e(r"command('a',,$m)"), r#"(call command "a" _ $m)"#);
    assert_eq!(e("command('a', $m,)"), r#"(call command "a" $m _)"#);
    assert_eq!(e("command(,'a')"), r#"(call command _ "a")"#);
}

#[test]
fn words_that_became_keywords_later_still_work_as_variables() {
    // floodprot.pil (0.92 era): `repeat := strtoint($repeat);`. `repeat` became a keyword in
    // the 1.0 beta, so older scripts used it as a name.
    assert_eq!(
        p("repeat := strtoint($repeat);"),
        "(:= repeat (call strtoint $repeat))"
    );
    assert_eq!(
        p("case := 1; x := case + 1;"),
        "(:= case 1) (:= x (+ case 1))"
    );
    assert_eq!(
        p("repeat x := x + 1; until x > 3;"),
        "(repeat (:= x (+ x 1)) until (> x 3))",
        "still a loop where it starts one"
    );
}

#[test]
fn a_semicolon_before_else_is_tolerated() {
    // nick.pil: `… halt;` then `else if …`. Pascal rejects this; accepting it only adds.
    assert_eq!(
        p("if a then halt;\n\nelse if b then x := 1;"),
        "(if a (call halt) (if b (:= x 1)))"
    );
}

#[test]
fn a_trailing_comma_in_case_labels_is_tolerated() {
    // strlib.pil: `'F', 'f', : chr:='ƒ';`
    assert_eq!(
        p("case c of 'F', 'f', : x := 1; end;"),
        r#"(case c (("F" "f") (:= x 1)))"#
    );
}

// ---- Code nested too deeply ------------------------------------------------------------------

#[test]
fn code_nested_without_end_is_an_error() {
    // A stack as small as a host's may be (a debug build needs more for the same code).
    let size = if cfg!(debug_assertions) { 2048 } else { 512 };
    std::thread::Builder::new()
        .stack_size(size * 1024)
        .spawn(|| {
            let n = 20_000;
            for source in [
                format!("x := {}1{};", "(".repeat(n), ")".repeat(n)),
                format!("x := {}1;", "not ".repeat(n)),
                format!("x := 1{};", " + 1".repeat(n)),
                format!("x := {}1{};", "strtoint(".repeat(n), ")".repeat(n)),
                format!("{} end", "begin ".repeat(n)),
                "if x = 1 then y := 2 else ".repeat(n),
                "procedure p; ".repeat(n),
            ] {
                let e = pil::parse(&source).expect_err("nested too deeply").message;
                assert!(
                    e == "nested too deeply" || e == "more than 1000 operators in one expression",
                    "{e}"
                );
            }
            let long = format!("x := 1{};", " + 1".repeat(500));
            assert!(pil::parse(&long).is_ok());
        })
        .unwrap()
        .join()
        .unwrap();
}
