//! The debugger (PIRCH 0.92's): breakpoints, Trace Into, Step Over, Stop, watches.

use pil::debug::{DebugCommand::*, DebugSetup, DebugValue, DebugVar, format_watch};
use pil::host::testing::FakeHost;
use pil::interp::{Limits, Outcome, ScriptState, run};
use pil::parse;
use pil::value::Value;

const SCRIPT: &str = "procedure greet(n : value);
begin
  writeln('hi ', n);
  writeln('bye ', n);
end;
begin
  count := 1;
  greet(count);
  count := 2; $done := 'yes';
  writeln('end');
end;";

/// Runs SCRIPT stopping as `setup` says and answering pauses with `answers`; returns the
/// lines it stopped at, the output and the outcome.
fn debug(
    setup: DebugSetup,
    answers: &[pil::debug::DebugCommand],
) -> (Vec<u32>, Vec<String>, Outcome, FakeHost) {
    let mut host = FakeHost::new();
    host.debug = Some(setup);
    host.debug_answers = answers.iter().copied().collect();
    let program = parse(SCRIPT).unwrap();
    let outcome = run(
        &program,
        &mut ScriptState::default(),
        "",
        &mut host,
        Limits::default(),
    )
    .unwrap();
    let lines = host.pauses.iter().map(|p| p.location.line).collect();
    (lines, host.output.clone(), outcome, host)
}

fn at(lines: &[u32]) -> DebugSetup {
    DebugSetup {
        breakpoints: lines.iter().copied().collect(),
        stop_at_start: false,
    }
}

fn start() -> DebugSetup {
    DebugSetup {
        breakpoints: Default::default(),
        stop_at_start: true,
    }
}

#[test]
fn without_debugging_nothing_stops() {
    let mut host = FakeHost::new();
    run(
        &parse(SCRIPT).unwrap(),
        &mut ScriptState::default(),
        "",
        &mut host,
        Limits::default(),
    )
    .unwrap();
    assert!(host.pauses.is_empty());
}

#[test]
fn breakpoints_stop_before_their_line_and_continue_runs_on() {
    let (lines, output, outcome, _) = debug(at(&[4, 10]), &[]);
    assert_eq!(lines, [4, 10]);
    assert_eq!(output, ["hi 1", "bye 1", "end"]);
    assert_eq!(outcome, Outcome::Completed);
}

#[test]
fn trace_into_follows_calls_and_step_over_runs_them_through() {
    let (into, ..) = debug(start(), &[TraceInto; 10]);
    assert_eq!(into, [7, 8, 3, 4, 9, 10], "into greet's lines");
    let (over, ..) = debug(start(), &[StepOver; 10]);
    assert_eq!(over, [7, 8, 9, 10], "greet runs through");
    // Step Over inside the procedure stops at its next line, then back in the caller.
    let (mixed, ..) = debug(
        start(),
        &[StepOver, TraceInto, StepOver, StepOver, StepOver],
    );
    assert_eq!(mixed, [7, 8, 3, 4, 9, 10]);
}

#[test]
fn a_breakpoint_inside_a_call_stops_even_when_stepping_over() {
    let (lines, ..) = debug(
        DebugSetup {
            breakpoints: [4].into(),
            stop_at_start: true,
        },
        &[StepOver, StepOver, StepOver],
    );
    assert_eq!(lines, [7, 8, 4, 9]);
}

#[test]
fn a_line_with_two_statements_stops_once() {
    let (lines, ..) = debug(start(), &[StepOver; 10]);
    assert_eq!(lines.iter().filter(|&&l| l == 9).count(), 1);
}

#[test]
fn stop_ends_the_script_like_halt() {
    let (lines, output, outcome, _) = debug(at(&[4]), &[Stop]);
    assert_eq!(lines, [4]);
    assert_eq!(output, ["hi 1"]);
    assert_eq!(outcome, Outcome::Halted);
}

#[test]
fn a_pause_shows_the_calls_and_variables() {
    let (_, _, _, host) = debug(at(&[3, 10]), &[]);
    let inside = &host.pauses[0];
    assert_eq!(
        (inside.depth, inside.calls.clone()),
        (1, vec!["greet".to_string()])
    );
    assert_eq!(
        inside.vars[0],
        DebugVar {
            name: "n".into(),
            value: DebugValue::Scalar(Value::Number(1)),
            local: true
        }
    );
    assert!(inside.vars.iter().any(|v| v.name == "count" && !v.local));
    let main = &host.pauses[1];
    assert_eq!(main.depth, 0);
    assert!(main.calls.is_empty());
    assert_eq!(format_watch("$done", &main.vars), "'yes'");
    assert_eq!(format_watch("count", &main.vars), "2");
}

#[test]
fn watches_format_like_pirch() {
    let vars = vec![
        DebugVar {
            name: "i".into(),
            value: DebugValue::Scalar(Value::Number(255)),
            local: false,
        },
        DebugVar {
            name: "$s".into(),
            value: DebugValue::Scalar(Value::Text("hi".into())),
            local: false,
        },
        DebugVar {
            name: "a".into(),
            value: DebugValue::Array {
                low: 1,
                items: vec![Value::Number(5), Value::Number(6)],
            },
            local: false,
        },
    ];
    assert_eq!(format_watch("i", &vars), "255");
    assert_eq!(format_watch("I,h4", &vars), "$00FF");
    assert_eq!(format_watch("i,h", &vars), "$FF");
    assert_eq!(format_watch("$S", &vars), "'hi'");
    assert_eq!(format_watch("a[2]", &vars), "6");
    assert_eq!(format_watch("a[9]", &vars), "index out of range");
    assert_eq!(format_watch("a", &vars), "[1..2] (5, 6)");
    assert_eq!(format_watch("nope", &vars), "not defined");
}

/// A host whose first pause adds a breakpoint (as the Scripts window does while paused).
struct AddsBreakpoint(FakeHost, bool);

impl pil::Host for AddsBreakpoint {
    fn command(&mut self, line: &str) {
        self.0.command(line)
    }
    fn writeln(&mut self, text: &str) {
        self.0.writeln(text)
    }
    fn global(&mut self, name: &str) -> Option<Value> {
        self.0.global(name)
    }
    fn random(&mut self, range: i32) -> i32 {
        self.0.random(range)
    }
    fn unix_time(&mut self) -> i64 {
        self.0.unix_time()
    }
    fn gui(&mut self) -> &mut pil::gui::Gui {
        self.0.gui()
    }
    fn debug_setup(&mut self) -> Option<DebugSetup> {
        Some(at(&[7]))
    }
    fn debug_pause(&mut self, pause: &pil::debug::Pause) -> pil::debug::DebugReply {
        self.0.pauses.push(pause.clone());
        let first = !self.1;
        self.1 = true;
        pil::debug::DebugReply {
            command: Continue,
            breakpoints: first.then(|| [7, 10].into()),
        }
    }
}

#[test]
fn breakpoints_added_while_paused_stop_the_same_run() {
    let mut host = AddsBreakpoint(FakeHost::new(), false);
    run(
        &parse(SCRIPT).unwrap(),
        &mut ScriptState::default(),
        "",
        &mut host,
        Limits::default(),
    )
    .unwrap();
    let lines: Vec<u32> = host.0.pauses.iter().map(|p| p.location.line).collect();
    assert_eq!(lines, [7, 10]);
}
