//! Interpreter behaviour, run against a recording fake host.
//! Sources: PIRCH's PIL reference and published scripts.

use pil::host::testing::FakeHost;
use pil::interp::{Limits, Outcome, ScriptState, run};
use pil::parse;

/// Runs `source` with `params` on a fresh state; returns what writeln printed.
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

fn out1(source: &str) -> String {
    out(source, "").join("\n")
}

fn err(source: &str) -> String {
    let program = parse(source).expect("parses");
    run(
        &program,
        &mut ScriptState::default(),
        "",
        &mut FakeHost::new(),
        Limits { max_steps: 10_000 },
    )
    .expect_err("should fail")
    .to_string()
}

// ---- Variables and expressions -------------------------------------------------------------

#[test]
fn writeln_joins_its_arguments() {
    assert_eq!(
        out1("x := 76; writeln(x, ' times ', 4, ' is ', x * 4);"),
        "76 times 4 is 304"
    );
}

#[test]
fn dollar_variables_are_strings_and_others_numbers() {
    // Reference: "$workstr is explicitly typed as string, numvar … numeric".
    assert_eq!(
        out1("$s := 5 * 20; n := '42'; writeln($s + '!', ' ', n + 1);"),
        "100! 43"
    );
}

#[test]
fn unassigned_variables_start_empty() {
    assert_eq!(out1("writeln('[', $s, '][', n, ']');"), "[][0]");
}

#[test]
fn names_are_case_insensitive() {
    assert_eq!(
        out1("Counter := 1; COUNTER := counter + 1; writeln(counter);"),
        "2"
    );
}

#[test]
fn char_codes_and_concatenation() {
    assert_eq!(out1(r"writeln(\2 + 'bold' + \2);"), "\u{2}bold\u{2}");
}

// ---- Script parameters ---------------------------------------------------------------------

#[test]
fn dollar_n_and_star_n_parameters() {
    // Reference: `/runscript [myscript] My name is Bob` gives $1 = My, *2 = "name is Bob".
    assert_eq!(
        out(
            "writeln($1, '|', $2, '|', *2, '|', *1, '|', $9, '|');",
            "My name is Bob"
        ),
        ["My|name|name is Bob|My name is Bob||"]
    );
}

// ---- Control flow --------------------------------------------------------------------------

#[test]
fn if_while_for_repeat() {
    assert_eq!(
        out1("if 1 < 2 then writeln('yes') else writeln('no');"),
        "yes"
    );
    assert_eq!(out1("a := 0; while a < 3 do a := a + 1; writeln(a);"), "3");
    assert_eq!(
        out1("$s := ''; for i := 1 to 5 do $s := $s + inttostr(i); writeln($s);"),
        "12345"
    );
    assert_eq!(
        out1("for i := 5 to 1 do writeln('never'); writeln('done');"),
        "done"
    );
    assert_eq!(
        out1("a := 0; repeat a := a + 1; until a > 10; writeln(a);"),
        "11"
    );
}

#[test]
fn case_statement() {
    let src = "case suit of 0 : $s := 'Spades'; 1, 2 : $s := 'Red'; else $s := 'Invalid'; end; writeln($s);";
    assert_eq!(out(&format!("suit := $1; {src}"), "0"), ["Spades"]);
    assert_eq!(out(&format!("suit := $1; {src}"), "2"), ["Red"]);
    assert_eq!(out(&format!("suit := $1; {src}"), "7"), ["Invalid"]);
}

#[test]
fn halt_stops_the_script() {
    let mut host = FakeHost::new();
    let program = parse("writeln('a'); halt; writeln('b');").unwrap();
    let outcome = run(
        &program,
        &mut ScriptState::default(),
        "",
        &mut host,
        Limits::default(),
    )
    .unwrap();
    assert_eq!(outcome, Outcome::Halted);
    assert_eq!(host.output, ["a"]);
}

// ---- Procedures, functions, arrays ---------------------------------------------------------

#[test]
fn var_and_value_parameters() {
    // The reference's VarProc/ValueProc example.
    let src = "procedure VarProc(var s : string); begin s := 'changed'; end;
               procedure ValueProc(s : string); begin s := 'local only'; end;
               var data : string;
               begin data := 'testing'; VarProc(data); writeln(data);
                     data := 'testing'; ValueProc(data); writeln(data); end";
    assert_eq!(out(src, ""), ["changed", "testing"]);
}

#[test]
fn functions_return_by_assigning_their_name() {
    assert_eq!(
        out1(
            "function multiply(a, b : value) : value; begin multiply := a * b; end; begin writeln(multiply(76, 4)); end"
        ),
        "304"
    );
}

#[test]
fn recursion() {
    assert_eq!(
        out1(
            "function fact(n : value) : value; begin if n <= 1 then fact := 1 else fact := n * fact(n - 1); end; begin writeln(fact(5)); end"
        ),
        "120"
    );
}

#[test]
fn locals_shadow_and_globals_are_visible() {
    let src = "var g : value; procedure p; var g : value; begin g := 2; end; procedure q; begin g := 3; end;
               begin g := 1; p; writeln(g); q; writeln(g); end";
    assert_eq!(out(src, ""), ["1", "3"]);
}

#[test]
fn arrays_with_custom_bounds() {
    assert_eq!(
        out1(
            "var a : array[500..502] of string; begin a[501] := 'x'; writeln('[', a[500], a[501], ']'); end"
        ),
        "[x]"
    );
}

#[test]
fn array_index_out_of_range_is_an_error() {
    assert_eq!(
        err("var a : array[1..3] of value; begin a[4] := 1; end"),
        "1:37: range check error: index 4 outside 1..3"
    );
}

// ---- Host interaction ----------------------------------------------------------------------

#[test]
fn command_joins_arguments_and_skips_omitted_ones() {
    let mut host = FakeHost::new().with_global("$me", "joe");
    let program = parse(r"command('/msg ', $1, ' hi from ', $me,, '!');").unwrap();
    run(
        &program,
        &mut ScriptState::default(),
        "#pil",
        &mut host,
        Limits::default(),
    )
    .unwrap();
    assert_eq!(host.commands, ["/msg #pil hi from joe!"]);
}

#[test]
fn unknown_globals_read_as_empty_strings() {
    assert_eq!(out1("writeln('[', $nosuchglobal, ']');"), "[]");
}

#[test]
fn breathe_is_passed_to_the_host() {
    let mut host = FakeHost::new();
    run(
        &parse("breathe; breathe;").unwrap(),
        &mut ScriptState::default(),
        "",
        &mut host,
        Limits::default(),
    )
    .unwrap();
    assert_eq!(host.breaths, 2);
}

// ---- Cached state (reference: "Cached scripts") --------------------------------------------

#[test]
fn variables_keep_their_values_between_runs() {
    // "script variables can/will retain their values even after a script has terminated".
    let program = parse("count := count + 1; writeln(count);").unwrap();
    let mut state = ScriptState::default();
    let mut host = FakeHost::new();
    for _ in 0..3 {
        run(&program, &mut state, "", &mut host, Limits::default()).unwrap();
    }
    assert_eq!(host.output, ["1", "2", "3"]);
}

// ---- Errors --------------------------------------------------------------------------------

#[test]
fn runtime_errors_carry_a_location() {
    assert_eq!(err("a := 1;\nb := a / 0;"), "2:6: division by zero");
    assert_eq!(err("nosuchproc(1);"), "1:1: unknown procedure 'nosuchproc'");
}

#[test]
fn runaway_loops_hit_the_step_limit() {
    assert_eq!(
        err("while 1 do a := a + 1;"),
        "1:1: script stopped after 10000 steps"
    );
}

// ---- String built-ins (reference examples) -------------------------------------------------

#[test]
fn string_builtins_from_the_reference_examples() {
    assert_eq!(
        out1("$msg := 'this is a test'; $newmsg := strcopy($msg,1,4); writeln($newmsg);"),
        "this"
    );
    assert_eq!(
        out1("$msg := 'this is a test'; strdel($msg,1,4); writeln($msg);"),
        " is a test"
    );
    assert_eq!(
        out1("$msg := 'this is a test'; strins('new ',$msg,11); writeln($msg);"),
        "this is a new test"
    );
    assert_eq!(
        out1("$msg := 'this is a test'; len := strlen($msg); writeln(len);"),
        "14"
    );
    assert_eq!(
        out1("$msg := 'This is a test'; writeln(strpos('is',$msg));"),
        "3"
    );
    assert_eq!(
        out1(
            "if strmatch('*is*','This is a test') then writeln('it matches') else writeln('no match');"
        ),
        "it matches"
    );
    assert_eq!(
        out1("$msg := 'This is a test'; $newmsg := strtoken($msg); writeln($newmsg,' : ',$msg);"),
        "This : is a test"
    );
    assert_eq!(
        out1("writeln(strupper('This'), strlower('This'));"),
        "THISthis"
    );
    assert_eq!(
        out1("$chan := char(35)+'pirch'; writeln($chan, ord('#'));"),
        "#pirch35"
    );
}

#[test]
fn strtoken_loops_over_words() {
    assert_eq!(
        out(
            "$s := *1; while $s <> '' do writeln(strtoken($s));",
            "a b c"
        ),
        ["a", "b", "c"]
    );
}

#[test]
fn var_builtins_write_back_to_array_elements() {
    assert_eq!(
        out1(
            "var a : array[1..2] of string; begin a[2] := 'x y'; $w := strtoken(a[2]); writeln($w, '|', a[2]); end"
        ),
        "x|y"
    );
}

#[test]
fn var_builtins_need_a_variable() {
    assert_eq!(
        err("strdel('abc', 1, 1);"),
        "1:8: a var parameter needs a variable"
    );
}

#[test]
fn network_helpers() {
    assert_eq!(
        out1("writeln(addressmask('Billy!BillG@ppp01.microsoft.com', 2));"),
        "*!BillG@*.microsoft.com"
    );
    assert_eq!(
        out1("$l := iptolongip('206.9.80.39'); writeln($l, ' ', longiptoip($l));"),
        "3456716839 206.9.80.39"
    );
}

#[test]
fn dates_use_the_host_clock_and_offset() {
    let program = parse("writeln(unixtimetostr('yyyy/mm/dd hh:nn', unixtime)); writeln(strtounixtime('01/01/2000 12:00 AM'));").unwrap();
    let mut host = FakeHost {
        time: 889_279_509,
        utc_offset: -5 * 3600,
        ..FakeHost::new()
    };
    run(
        &program,
        &mut ScriptState::default(),
        "",
        &mut host,
        Limits::default(),
    )
    .unwrap();
    assert_eq!(host.output, ["1998/03/07 09:05", "946702800"]);
}

#[test]
fn unreadable_dates_are_zero() {
    assert_eq!(out1("writeln(strtounixtime('soon'));"), "0");
}

// ---- Channel queries -----------------------------------------------------------------------

fn channel_out(source: &str) -> Vec<String> {
    use pil::host::Member;
    let mut host = FakeHost::new().with_channel(
        "#pil",
        vec![
            Member {
                op: true,
                ..Member::new("Billy")
            },
            Member {
                voice: true,
                selected: true,
                ..Member::new("joe")
            },
            Member {
                selected: true,
                ..Member::new("ann")
            },
        ],
    );
    host.user_levels
        .insert("billg!x@y #pil".into(), "friend".into());
    run(
        &parse(source).unwrap(),
        &mut ScriptState::default(),
        "",
        &mut host,
        Limits::default(),
    )
    .unwrap();
    host.output
}

#[test]
fn op_and_voice_flags() {
    assert_eq!(
        channel_out(
            "writeln(isop('#PIL','billy'), isop('#pil','joe'), hasvoice('#pil','joe'), isop('#x','billy'));"
        ),
        ["1010"]
    );
}

#[test]
fn names_lists_and_selected_names() {
    let src = "for i := 0 to nickcount('#pil') + 1 do writeln(i, '=', nicklist('#pil', i)); writeln(snickcount('#pil'), snicklist('#pil', 2));";
    assert_eq!(
        channel_out(src),
        ["0=", "1=Billy", "2=joe", "3=ann", "4=", "2ann"]
    );
}

#[test]
fn user_levels_come_from_the_host() {
    assert_eq!(
        channel_out("writeln(userlevel('billg!x@y', '#pil'), '|', userlevel('a!b@c', '#pil'));"),
        ["friend|"]
    );
}

// ---- Files, INI, dialogs -------------------------------------------------------------------

fn run_with(source: &str, mut host: FakeHost) -> FakeHost {
    run(
        &parse(source).unwrap(),
        &mut ScriptState::default(),
        "",
        &mut host,
        Limits::default(),
    )
    .unwrap();
    host
}

fn file_text(host: &FakeHost, path: &str) -> String {
    String::from_utf8(host.files[&path.to_ascii_lowercase()].clone()).unwrap()
}

#[test]
fn file_exists_and_size() {
    let host = run_with(
        r"writeln(fileexists('c:\a.txt'), fileexists('c:\b.txt'), ' ', filesize('C:\A.TXT'), ' ', filesize('c:\b.txt'));",
        FakeHost::new().with_file(r"c:\a.txt", "hello\r\n"),
    );
    assert_eq!(host.output, ["10 7 -1"]);
}

#[test]
fn fileread_reads_numbered_and_random_lines() {
    let mut host = FakeHost::new().with_file(r"c:\q.txt", "one\r\ntwo\r\nthree\r\n");
    host.random_values.push_back(2);
    let host = run_with(
        r"$s := 'keep'; ok := fileread('c:\q.txt', 2, $s); writeln(ok, $s);
          ok := fileread('c:\q.txt', 9, $s); writeln(ok, $s);
          ok := fileread('c:\q.txt', 0, $s); writeln(ok, $s);
          ok := fileread('c:\none.txt', 1, $s); writeln(ok, $s);",
        host,
    );
    assert_eq!(host.output, ["1two", "0two", "1three", "0three"]);
}

#[test]
fn filewrite_appends_inserts_and_replaces() {
    let host = run_with(
        r"filewrite('c:\log.txt', 0, 'b'); filewrite('c:\log.txt', 1, 'a'); filewrite('c:\log.txt', -2, 'B');
          writeln(filewrite('c:\log.txt', -5, 'x'));",
        FakeHost::new(),
    );
    assert_eq!(file_text(&host, r"c:\log.txt"), "a\r\nB\r\n");
    assert_eq!(host.output, ["0"]);
}

#[test]
fn ini_round_trip_and_windows_directory() {
    let host = run_with(
        r"iniwrite('c:\pirch\my.ini', 'seen', 'joe', '12345'); writeln(iniread('c:\pirch\my.ini', 'SEEN', 'Joe', 'none'));
          writeln(iniread('c:\pirch\my.ini', 'seen', 'ann', 'none'));
          iniwrite('bare.ini', 's', 'k', 'v');",
        FakeHost::new(),
    );
    assert_eq!(host.output, ["12345", "none"]);
    assert_eq!(
        file_text(&host, r"c:\pirch\my.ini"),
        "[seen]\r\njoe=12345\r\n"
    );
    assert_eq!(file_text(&host, r"C:\WINDOWS\bare.ini"), "[s]\r\nk=v\r\n");
}

#[test]
fn whereis_searches_below_the_root() {
    let host = run_with(
        r"writeln(whereis('pirch32.exe', 'c:\'), '|', whereis('nope.exe', 'c:\'));",
        FakeHost::new().with_file(r"c:\progs\pirch\pirch32.exe", ""),
    );
    assert_eq!(host.output, [r"c:\progs\pirch\pirch32.exe|"]);
}

#[test]
fn dialogs_block_and_return_answers() {
    let mut host = FakeHost::new();
    host.buttons.push_back(7);
    host.answers.extend([
        Some("typed".to_string()),
        None,
        Some(r"c:\x.wav".to_string()),
    ]);
    let host = run_with(
        r"writeln(messagebox('Cap', 'Sure?', 4));
          $in := 'initial'; writeln(inputquery('Cap', 'Name:', $in), $in);
          writeln(inputquery('Cap', 'Again:', $in), $in);
          $f := ''; writeln(filequery('Open', 'c:\', 'Waves|*.wav', $f), $f);",
        host,
    );
    assert_eq!(host.output, ["7", "1typed", "0typed", r"1c:\x.wav"]);
    assert_eq!(host.dialogs[1], "inputquery|Cap|Name:|initial");
}

#[test]
fn dde_goes_to_the_host() {
    let host = run_with(
        "ddepoke('Netscape', 'WWW_OpenURL', 'http://x', ''); writeln(dderequest('a', 'b', 'c'), '.');",
        FakeHost::new(),
    );
    assert_eq!(
        host.dialogs,
        ["ddepoke|Netscape|WWW_OpenURL|http://x|", "dderequest|a|b|c"]
    );
    assert_eq!(host.output, ["."]);
}

// ---- GUI (the model lives in the host and persists across runs) ----------------------------

#[test]
fn a_dialog_built_across_runs_with_event_handlers() {
    let program = parse(
        "if $1 = 'start' then begin
           win := createwindow('Your nick', 100, 100, 200, 80);
           edit := creategadget(win, 2, 20, 20, 150, 20);
           ok := creategadget(win, 4, 70, 45, 50, 20);
           setwindowtext(ok, 'OK');
           setevent(ok, 1, '/runscript [nick] ok');
           setwindowattr(win, 7, 1);
         end;
         if $1 = 'ok' then begin
           command('/nick ', getwindowtext(edit));
           destroywindow(win);
         end;",
    )
    .unwrap();
    let mut state = ScriptState::default();
    let mut host = FakeHost::new();
    run(&program, &mut state, "start", &mut host, Limits::default()).unwrap();
    let (win, ok) = (
        state.get("win").unwrap().to_number(),
        state.get("ok").unwrap().to_number(),
    );
    assert_eq!(host.gui.attr(win, 7), 1);
    assert_eq!(host.gui.text(ok), "OK");
    assert_eq!(host.events_set, [(ok, 1)]);
    // The user types a nick and clicks OK; the app runs the button's handler.
    host.gui
        .user_text(state.get("edit").unwrap().to_number(), "newnick");
    assert_eq!(
        host.gui.handler(ok, 1).as_deref(),
        Some("/runscript [nick] ok")
    );
    run(&program, &mut state, "ok", &mut host, Limits::default()).unwrap();
    assert_eq!(host.commands, ["/nick newnick"]);
    assert!(host.gui.get(win).is_none());
    assert!(matches!(
        host.rendered.last(),
        Some(pil::gui::Change::Destroyed { .. })
    ));
}

#[test]
fn auto_show_windows() {
    let src = "a := createwindow('a', 0, 0, 1, 1); AutoShowWindows := false; b := createwindow('b', 0, 0, 1, 1); \
               AutoShowWindows := true; c := createwindow('c', 0, 0, 1, 1); writeln(getwindowattr(a, 7), getwindowattr(b, 7), getwindowattr(c, 7));";
    assert_eq!(
        run_with(src, FakeHost::new()).output,
        ["101"],
        "shown by default, as PIRCH98 did"
    );
}

#[test]
fn lists_and_files_through_gadgets() {
    let host = run_with(
        r"w := createwindow('x', 0, 0, 1, 1); l := creategadget(w, 7, 0, 0, 1, 1);
          writeln(loadfromfile(l, 'c:\in.txt'), listcount(l), listget(l, 2), listsearch(l, 'B'));
          listappend(l, 'c'); listsetselection(l, 3); writeln(listget(l, listselection(l)));
          writeln(savetofile(l, 'c:\out.txt'), loadfromfile(l, 'c:\missing.txt'));",
        FakeHost::new().with_file(r"c:\in.txt", "a\r\nb\r\n"),
    );
    assert_eq!(host.output, ["12b2", "c", "10"]);
    assert_eq!(file_text(&host, r"c:\out.txt"), "a\r\nb\r\nc\r\n");
}

#[test]
fn drawing_reaches_the_renderer() {
    let host = run_with(
        "w := createwindow('x', 0, 0, 1, 1); img := creategadget(w, 14, 0, 0, 99, 99);
         setpen(img, 0, rgb(255, 0, 0), 4); moveto(img, 1, 1); lineto(img, 5, 5); textout(img, 2, 2, 0, 'hi');",
        FakeHost::new(),
    );
    let draws = host
        .rendered
        .iter()
        .filter(|c| matches!(c, pil::gui::Change::Draw { .. }))
        .count();
    assert_eq!(draws, 2);
}

#[test]
fn true_and_false_are_constants() {
    assert_eq!(
        out1("writeln(true, false, TRUE); if true then writeln('y');"),
        "101\ny"
    );
}

#[test]
fn percent_is_the_remainder_like_mod() {
    // awaywin.pil line 194, as published.
    assert_eq!(
        out1("atime := 7385; minutes := (atime%3600)/60; writeln(minutes);"),
        "3"
    );
    assert_eq!(out1("writeln(17 % 5, ' ', 17 mod 5);"), "2 2");
}

/// PIRCH98 short-circuits `and` and `or`: the right side isn't
/// evaluated when the left side decides the result. Scripts guard divisions and calls this way.
#[test]
fn and_or_short_circuit_like_pirch() {
    assert_eq!(
        out1("b := 0; if (b <> 0) and (10 / b > 1) then writeln('no') else writeln('safe');"),
        "safe"
    );
    assert_eq!(
        out1("b := 0; if (b = 0) or (10 / b > 1) then writeln('safe');"),
        "safe"
    );
    assert_eq!(
        out1(
            "function Noisy: value; begin writeln('called'); Noisy := 1; end; x := 0 and Noisy; y := 1 or Noisy; writeln(x, y);"
        ),
        "01"
    );
    assert_eq!(out1("writeln(2 and 3, 0 or 5, 1 and 0);"), "110");
}

/// `strtoint` is Delphi's StrToInt, and any
/// error gives 0: leading spaces only, one sign, `$` hex, no trailing text, 32-bit range.
#[test]
fn strtoint_follows_delphi_val() {
    let cases = [
        ("' 42'", "42"),
        ("'42 '", "0"),
        ("'-5'", "-5"),
        ("'+7'", "7"),
        ("'$ff'", "255"),
        ("'$FFFFFFFF'", "-1"),
        ("'2147483647'", "2147483647"),
        ("'2147483648'", "0"),
        ("'-2147483648'", "-2147483648"),
        ("''", "0"),
        ("'abc'", "0"),
        ("'-$5'", "0"),
        ("'$'", "0"),
        ("\\9+'5'", "0"),
    ];
    for (arg, want) in cases {
        assert_eq!(
            out1(&format!("writeln(strtoint({arg}));")),
            want,
            "strtoint({arg})"
        );
    }
}

// ---- Scripts that would use up the stack or memory -----------------------------------------

/// Runs on a stack as small as a host's may be (a debug build needs more for the same code).
fn on_a_small_stack(test: fn()) {
    let size = if cfg!(debug_assertions) { 2048 } else { 512 };
    std::thread::Builder::new()
        .stack_size(size * 1024)
        .spawn(test)
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn endless_recursion_is_an_error() {
    on_a_small_stack(|| {
        let e = err("procedure p; begin p; end; begin p; end.");
        assert!(e.contains("does 'p' call itself without end?"), "{e}");
        let e = err(
            "function f(n : value) : value; begin f := 1 + f(n + 1); end; begin x := f(1); end.",
        );
        assert!(e.contains("nested too deeply"), "{e}");
    });
}

#[test]
fn recursion_as_deep_as_scripts_use_works() {
    on_a_small_stack(|| {
        assert_eq!(
            out1(
                "function sum(n : value) : value; begin if n > 0 then sum := n + sum(n - 1); end;
                 begin writeln(sum(50)); end."
            ),
            "1275"
        );
    });
}

#[test]
fn a_script_runs_normally_after_one_that_nested_too_deeply() {
    on_a_small_stack(|| {
        err("procedure p; begin p; end; begin p; end.");
        assert_eq!(out1("writeln((1 + 2) * 3);"), "9");
    });
}

#[test]
fn an_enormous_array_is_an_error() {
    let e = err("var a : array[0..2000000000] of value; begin a[1] := 1; end.");
    assert!(e.contains("array 'a' is too large"), "{e}");
    let e = err("var a : array[-2000000000..2000000000] of value; begin a[1] := 1; end.");
    assert!(e.contains("array 'a' is too large"), "{e}");
}

#[test]
fn a_string_doubled_without_end_is_an_error() {
    let e = err("$s := 'abcdefgh'; while true do $s := $s + $s;");
    assert!(e.contains("string too long"), "{e}");
}

// ---- Clock changes ---------------------------------------------------------------------------

#[test]
fn strtounixtime_uses_the_offset_of_the_date_given() {
    // New York, 2026-03-08 07:00 UTC: from UTC-5 to UTC-4.
    let change = 1_772_953_200;
    let mut host = FakeHost::new();
    host.utc_offset = -5 * 3600;
    host.clock_change = Some((change, -4 * 3600));
    let source = "writeln(strtounixtime('01/15/2026 12:00'));
                  writeln(strtounixtime('07/15/2026 12:00'));
                  writeln(strtounixtime('03/08/2026 01:59'));
                  writeln(strtounixtime('03/08/2026 03:00'));
                  writeln(unixtimetostr('mm/dd/yyyy hh:nn', strtounixtime('07/15/2026 12:00')));";
    run(
        &parse(source).unwrap(),
        &mut ScriptState::default(),
        "",
        &mut host,
        Limits::default(),
    )
    .unwrap();
    assert_eq!(
        host.output,
        [
            "1768496400",
            "1784131200",
            &(change - 60).to_string(),
            &change.to_string(),
            "07/15/2026 12:00"
        ]
    );
}

#[test]
fn character_codes_are_windows_1252_as_char_has_them() {
    assert_eq!(out1("writeln(\\150, ord(\\150), \\65, \\321);"), "–150AA");
    assert_eq!(out1("if \\150 = char(150) then writeln('same');"), "same");
}
