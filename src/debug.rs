//! Debugging a running script, as PIRCH 0.92's integrated debugger did:
//! breakpoints, Trace Into, Step Over, Stop, and watches on the
//! script's variables, with `name,h4` showing a number in hex, 4 digits wide.
//!
//! The interpreter asks the host for a `DebugSetup` when a run starts (none: no debugging, no
//! cost) and calls `Host::debug_pause` before a line it should stop at. Pauses happen when the
//! line (or call depth) changes, so a line with several statements stops once.

use std::collections::BTreeSet;

use crate::token::Location;
use crate::value::Value;

/// What the host wants for this run.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DebugSetup {
    /// Lines (1-based) to stop at.
    pub breakpoints: BTreeSet<u32>,
    /// Stop before the first line (Trace Into / Step Over on a script that isn't running).
    pub stop_at_start: bool,
}

/// How to go on from a pause.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DebugCommand {
    /// Run until the next breakpoint.
    Continue,
    /// Stop at the next line, even inside a procedure it calls.
    TraceInto,
    /// Stop at the next line of this procedure (or its caller), running calls through.
    StepOver,
    /// End the script, as `halt` does.
    Stop,
}

/// The answer to a pause: how to go on, and the script's breakpoints if they changed while
/// it was paused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DebugReply {
    pub command: DebugCommand,
    pub breakpoints: Option<BTreeSet<u32>>,
}

impl From<DebugCommand> for DebugReply {
    fn from(command: DebugCommand) -> Self {
        Self {
            command,
            breakpoints: None,
        }
    }
}

/// A variable as a pause shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct DebugVar {
    /// Lowercase, as the interpreter keeps it.
    pub name: String,
    /// A scalar's value; for an array, its elements from `low`.
    pub value: DebugValue,
    /// A local of the procedure or function being run (else a script variable).
    pub local: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum DebugValue {
    Scalar(Value),
    Array { low: i32, items: Vec<Value> },
}

/// Where a script stopped and what its variables hold.
#[derive(Debug, Clone, PartialEq)]
pub struct Pause {
    pub location: Location,
    /// 0 in the main block, 1 inside a procedure it called, and so on.
    pub depth: usize,
    /// The procedures and functions being run, outermost first.
    pub calls: Vec<String>,
    /// Locals first, then script variables, each sorted by name.
    pub vars: Vec<DebugVar>,
}

/// A watch's text for `spec` (`count`, `$nick`, `list[3]`, `i,h4`): its value, or why not.
/// PIRCH's format: `,h` shows a number in hexadecimal, `,hN` at least N digits wide.
pub fn format_watch(spec: &str, vars: &[DebugVar]) -> String {
    let (target, format) = match spec.split_once(',') {
        Some((t, f)) => (t.trim(), Some(f.trim().to_ascii_lowercase())),
        None => (spec.trim(), None),
    };
    let (name, index) = match target.split_once('[') {
        Some((n, rest)) => match rest
            .strip_suffix(']')
            .and_then(|i| i.trim().parse::<i32>().ok())
        {
            Some(i) => (n.trim(), Some(i)),
            None => return "bad index".into(),
        },
        None => (target, None),
    };
    let key = name.to_ascii_lowercase();
    let Some(var) = vars.iter().find(|v| v.name == key) else {
        return "not defined".into();
    };
    let value = match (&var.value, index) {
        (DebugValue::Scalar(v), None) => v.clone(),
        (DebugValue::Array { low, items }, Some(i)) => {
            match usize::try_from(i - low).ok().and_then(|n| items.get(n)) {
                Some(v) => v.clone(),
                None => return "index out of range".into(),
            }
        }
        (DebugValue::Array { low, items }, None) => {
            let shown: Vec<String> = items.iter().take(8).map(show).collect();
            let more = if items.len() > 8 { ", …" } else { "" };
            return format!(
                "[{}..{}] ({}{more})",
                low,
                low + items.len() as i32 - 1,
                shown.join(", ")
            );
        }
        (DebugValue::Scalar(_), Some(_)) => return "not an array".into(),
    };
    match (format.as_deref(), &value) {
        (Some(f), Value::Number(n)) if f.starts_with('h') => {
            let width = f[1..].parse::<usize>().unwrap_or(0);
            format!("${:0width$X}", n, width = width)
        }
        _ => show(&value),
    }
}

/// A value as the watch list shows it: numbers plain, strings quoted.
fn show(v: &Value) -> String {
    match v {
        Value::Number(n) => n.to_string(),
        Value::Text(s) => format!("'{s}'"),
    }
}
