//! The example programs and claims in PIL tutorials, run as written. Source: Lorimar's
//! PIRCH Magazine tutorial (1999).

use pil::host::testing::FakeHost;
use pil::interp::{Limits, ScriptState, run};
use pil::parse;

fn out(source: &str, params: &str) -> Vec<String> {
    let mut host = FakeHost::new();
    let program = parse(source).expect("parses");
    run(
        &program,
        &mut ScriptState::default(),
        params,
        &mut host,
        Limits::default(),
    )
    .expect("runs");
    host.output
}

#[test]
fn lesson1_writeln() {
    assert_eq!(
        out("begin\n\twriteln('Lesson number one');\nend;", ""),
        ["Lesson number one"]
    );
}

#[test]
fn lesson2_a_string_variable() {
    assert_eq!(
        out(
            "begin\n\t$text:='Lesson number two';\n\twriteln($text);\nend;",
            ""
        ),
        ["Lesson number two"]
    );
}

#[test]
fn lesson3_star1_is_every_parameter() {
    let src = "begin\n\t$parameters:= *1;\n\twriteln($parameters);\nend;";
    assert_eq!(
        out(src, "parameter1 parameter2 parameter3 etc."),
        ["parameter1 parameter2 parameter3 etc."]
    );
}

#[test]
fn lesson4_operators() {
    // "3^3 would be 3 to the 3rd power" (the lesson says 9, a slip: it's 27).
    assert_eq!(
        out("writeln(3^3); writeln(2^10); writeln(8 mod 3);", ""),
        ["27", "1024", "2"]
    );
    // "the boolean value True is the number 1, and the boolean value False is the number 0"
    assert_eq!(
        out(
            "writeln(1 = 1); writeln(1 = 2); writeln(2 <> 3); writeln(3 <= 2);",
            ""
        ),
        ["1", "0", "1", "0"]
    );
    // AND / OR / NOT truth tables, on comparisons (lowest precedence, no brackets needed).
    assert_eq!(
        out(
            "a := 1; b := 2; writeln(a = 1 and b = 2); writeln(a = 1 and b = 3); writeln(a = 0 or b = 2); writeln(a = 0 or b = 3); writeln(not (a = 1));",
            ""
        ),
        ["1", "0", "1", "0", "0"]
    );
    // Precedence: NOT > ^ > * / mod > + - > AND OR.
    assert_eq!(
        out(
            "writeln(2 + 3 * 2 ^ 2); writeln(10 - 7 mod 4); writeln(not 0 + 1);",
            ""
        ),
        ["14", "7", "2"]
    );
    // "It is possible to add two strings together using the + operator."
    assert_eq!(
        out("$text := 'say '; writeln($text + 'hello');", ""),
        ["say hello"]
    );
}

#[test]
fn lesson5_if_then_else() {
    let adult = "age := 21;\nif age >= 18 then\n\twriteln('You are an adult')\nelse\n\twriteln('You are a child');";
    assert_eq!(out(adult, ""), ["You are an adult"]);
    assert_eq!(out(&adult.replace("21", "12"), ""), ["You are a child"]);
    assert_eq!(
        out(
            "age := 18; if age >= 18 then writeln('You are an adult') else writeln('You are a child');",
            ""
        ),
        ["You are an adult"]
    );

    let src = "begin\n\t$parameters:= *1;\n\tif $parameters = '' then\n\t\twriteln('What did you say?')\n\telse\n\tbegin\n\t\twriteln('You said : '+$parameters);\n\t\twriteln('Talk to you soon.');\n\tend;\nend;";
    assert_eq!(
        out(src, "Hello there."),
        ["You said : Hello there.", "Talk to you soon."]
    );
    assert_eq!(out(src, ""), ["What did you say?"]);
}

#[test]
fn types_convert_instead_of_mismatching() {
    // The tutorial (lessons 1-2) and every PIL reference call cross-type assignment a
    // "type mismatch" compile error, but PIRCH98 converted instead: 19 published scripts rely on
    // it, e.g. `count := iniread(...); if count <> 0` and
    // `for i:=2 to $reason`.
    assert_eq!(
        out("count := '3'; if count <> 0 then writeln(count + 1);", ""),
        ["4"]
    );
    assert_eq!(
        out("$reason := '3'; for i := 2 to $reason do writeln(i);", ""),
        ["2", "3"]
    );
    assert_eq!(out("$st := 1; writeln($st + 'x');", ""), ["1x"]);
}
