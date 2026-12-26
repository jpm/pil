//! Syntax colouring spans for the Scripts window.

use pil::highlight::{BUILTINS, Span, Style, highlight};

fn styled(source: &str) -> Vec<(String, Style)> {
    let utf16: Vec<u16> = source.encode_utf16().collect();
    highlight(source)
        .into_iter()
        .map(|Span { start, len, style }| {
            (
                String::from_utf16(&utf16[start..start + len]).unwrap(),
                style,
            )
        })
        .collect()
}

#[test]
fn colours_each_kind() {
    let s =
        styled("{ hi } begin $nick := 'it''s' + \\3 + $1 + *2; n := strlen($nick) mod 10; end;");
    assert_eq!(
        s,
        [
            ("{ hi }".into(), Style::Comment),
            ("begin".into(), Style::Keyword),
            ("$nick".into(), Style::Variable),
            ("'it''s'".into(), Style::Str),
            ("\\3".into(), Style::CharCode),
            ("$1".into(), Style::Param),
            ("*2".into(), Style::Param),
            ("strlen".into(), Style::Builtin),
            ("$nick".into(), Style::Variable),
            ("mod".into(), Style::Keyword),
            ("10".into(), Style::Number),
            ("end".into(), Style::Keyword),
        ]
    );
}

#[test]
fn half_typed_scripts_still_colour_and_offsets_are_utf16() {
    assert_eq!(
        styled("writeln('unterminated"),
        [
            ("writeln".into(), Style::Builtin),
            ("'unterminated".into(), Style::Str)
        ]
    );
    assert_eq!(
        styled("{ open comment"),
        [("{ open comment".into(), Style::Comment)]
    );
    // An emoji is two UTF-16 units: the span after it must still line up.
    let s = styled("{😀} halt;");
    assert_eq!(s[0], ("{😀}".to_string(), Style::Comment));
    assert_eq!(s[1].0, "halt");
}

#[test]
fn every_builtin_the_interpreter_knows_is_coloured() {
    let sources = [
        include_str!("../src/interp/builtins.rs"),
        include_str!("../src/interp/gui.rs"),
    ];
    for src in sources {
        for line in src.lines() {
            let t = line.trim_start();
            if !t.starts_with('"') || !t.contains("=>") {
                continue;
            }
            for name in t.split("=>").next().unwrap().split('|') {
                let name = name.trim().trim_matches('"');
                if !name.is_empty()
                    && name
                        .chars()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
                {
                    assert!(
                        BUILTINS.contains(&name),
                        "{name} missing from highlight::BUILTINS"
                    );
                }
            }
        }
    }
}

#[test]
fn the_outline_lists_routines_even_mid_edit() {
    use pil::highlight::{OutlineItem, outline};
    let ok = "procedure a;\nbegin end;\n\nfunction B(x : value) : value;\nbegin B := x; end;\nbegin a; end;";
    assert_eq!(
        outline(ok),
        [
            OutlineItem {
                name: "a".into(),
                is_function: false,
                line: 1
            },
            OutlineItem {
                name: "B".into(),
                is_function: true,
                line: 4
            },
        ]
    );
    let broken = "procedure a;\nbegin x := ; end;\n  Function Later(y : string);";
    assert_eq!(
        outline(broken)
            .iter()
            .map(|o| (o.name.as_str(), o.line))
            .collect::<Vec<_>>(),
        [("a", 1), ("Later", 3)]
    );
}

#[test]
fn the_main_block_is_found_with_or_without_a_parse() {
    use pil::highlight::main_block_line;
    assert_eq!(
        main_block_line("procedure a;\nbegin\n  halt;\nend;\nbegin\n  a;\nend;"),
        6
    );
    assert_eq!(
        main_block_line("procedure a;\nbegin\n  x := ;\nend;\nbegin\n  a;\nend;"),
        5
    );
}
