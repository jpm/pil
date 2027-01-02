//! The PIL interpreter: walks the syntax tree against an explicit `ScriptState` and a `Host`.
//!
//! Deterministic for a given host. Pausing operations (`breathe`, `messagebox`, …) are
//! synchronous host calls; the app runs scripts off its UI thread.
//!
//! Semantics from the reference ("PIL Language Definition", "Procedures and Functions"):
//! - `$name` variables are strings, other names numbers, unless declared in a `var` section.
//! - Unknown names are declared on first use; values start as '' or 0.
//! - "Cached scripts": a script's variables keep their values between runs (`ScriptState`).
//! - `$` names are looked up as host globals (`$me`, /DEFINE variables) before script variables.
//!
//! ASSUMPTIONS: `var` parameters are copy-in/copy-out (differs from aliasing only when the
//! same variable is passed twice); variables first used inside a routine are script-wide.

mod builtins;
mod eval;
mod exec;
mod gui;

use crate::ast::{Program, Routine};
use crate::host::Host;
use crate::token::Location;
use crate::value::Value;
use std::collections::HashMap;
use std::fmt;

/// A script's variables, kept between runs like PIRCH's cached variable space.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct ScriptState {
    globals: HashMap<String, Var>,
}

impl ScriptState {
    /// A global's current value, for inspection (name is case-insensitive).
    pub fn get(&self, name: &str) -> Option<&Value> {
        match self.globals.get(&name.to_ascii_lowercase())? {
            Var::Scalar { value, .. } => Some(value),
            Var::Array { .. } => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Statements (and loop iterations) allowed per run before the script is stopped.
    pub max_steps: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_steps: 50_000_000,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Completed,
    Halted,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeError {
    pub message: String,
    pub location: Location,
}

impl fmt::Display for RuntimeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.location, self.message)
    }
}

impl std::error::Error for RuntimeError {}

/// Runs `program` once with the /RUNSCRIPT parameter string `params`.
pub fn run(
    program: &Program,
    state: &mut ScriptState,
    params: &str,
    host: &mut dyn Host,
    limits: Limits,
) -> Result<Outcome, RuntimeError> {
    let _mark = crate::stack::Mark::here();
    let mut machine = Machine::new(program, state, params, host, limits);
    match machine.run_program() {
        Ok(()) => Ok(Outcome::Completed),
        Err(Flow::Halt) => Ok(Outcome::Halted),
        Err(Flow::Error(e)) => Err(e),
    }
}

/// Why execution stopped early.
pub(crate) enum Flow {
    Halt,
    Error(RuntimeError),
}

pub(crate) type Exec<T> = Result<T, Flow>;

pub(crate) fn error<T>(location: Location, message: impl Into<String>) -> Exec<T> {
    Err(Flow::Error(RuntimeError {
        message: message.into(),
        location,
    }))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Ty {
    Number,
    Text,
    Variant,
}

impl Ty {
    /// The type a dynamically declared name gets: `$name` is a string, anything else a number.
    pub(crate) fn of_name(name: &str) -> Self {
        if name.starts_with('$') {
            Ty::Text
        } else {
            Ty::Number
        }
    }

    /// A declared type name. Unknown names fall back to the variable-name rule.
    pub(crate) fn of_declared(type_name: &str, var_name: &str) -> Self {
        match type_name.to_ascii_lowercase().as_str() {
            "string" => Ty::Text,
            "value" | "integer" | "longint" | "boolean" => Ty::Number,
            "variant" => Ty::Variant,
            _ => Ty::of_name(var_name),
        }
    }

    pub(crate) fn default_value(self) -> Value {
        match self {
            Ty::Text => Value::Text(String::new()),
            _ => Value::Number(0),
        }
    }

    pub(crate) fn coerce(self, v: Value) -> Value {
        match self {
            Ty::Number => Value::Number(v.to_number()),
            Ty::Text => Value::Text(v.to_text()),
            Ty::Variant => v,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Var {
    Scalar { ty: Ty, value: Value },
    Array { ty: Ty, low: i32, items: Vec<Value> },
}

/// A routine call's local variables.
#[derive(Default)]
pub(crate) struct Frame {
    vars: HashMap<String, Var>,
}

/// Where a `var` argument came from, so its final value can be written back.
#[derive(Debug, Clone)]
pub(crate) enum Place {
    Variable(String),
    Element(String, i32),
}

pub(crate) struct Machine<'a> {
    program: &'a Program,
    state: &'a mut ScriptState,
    host: &'a mut dyn Host,
    params: Vec<String>,
    routines: HashMap<String, &'a Routine>,
    frames: Vec<Frame>,
    /// The routines being run, outermost first (for the debugger).
    calls: Vec<String>,
    steps: u64,
    limits: Limits,
    debug: Option<Debugging>,
}

/// A run under the debugger: where to stop next.
struct Debugging {
    breakpoints: std::collections::BTreeSet<u32>,
    mode: StepMode,
    /// The line and depth of the last statement, so a line stops once.
    last: Option<(u32, usize)>,
}

#[derive(Clone, Copy)]
enum StepMode {
    Run,
    Into,
    /// Stop at a line at this depth or shallower.
    Over(usize),
}

impl<'a> Machine<'a> {
    fn new(
        program: &'a Program,
        state: &'a mut ScriptState,
        params: &str,
        host: &'a mut dyn Host,
        limits: Limits,
    ) -> Self {
        Self {
            program,
            state,
            host,
            params: params.split_whitespace().map(str::to_string).collect(),
            routines: HashMap::new(),
            frames: Vec::new(),
            calls: Vec::new(),
            steps: 0,
            limits,
            debug: None,
        }
    }

    /// Stops a script whose calls nest deeper than the stack allows.
    pub(crate) fn check_depth(&self, location: Location) -> Exec<()> {
        if crate::stack::exhausted() {
            return error(location, self.too_deep());
        }
        Ok(())
    }

    #[cold]
    fn too_deep(&self) -> String {
        match self.calls.last() {
            Some(name) => {
                format!("calls nested too deeply (does '{name}' call itself without end?)")
            }
            None => "nested too deeply".to_string(),
        }
    }

    /// Counts one step; stops runaway scripts; stops for the debugger.
    pub(crate) fn step(&mut self, location: Location) -> Exec<()> {
        self.steps += 1;
        if self.steps > self.limits.max_steps {
            return error(
                location,
                format!("script stopped after {} steps", self.limits.max_steps),
            );
        }
        if self.debug.is_some() {
            self.debug_step(location)?;
        }
        Ok(())
    }

    /// Asks the host for debugging when a run starts.
    pub(crate) fn start_debugging(&mut self) {
        self.debug = self.host.debug_setup().map(|setup| Debugging {
            breakpoints: setup.breakpoints,
            mode: if setup.stop_at_start {
                StepMode::Into
            } else {
                StepMode::Run
            },
            last: None,
        });
    }

    fn debug_step(&mut self, location: Location) -> Exec<()> {
        let depth = self.frames.len();
        let Some(d) = self.debug.as_mut() else {
            return Ok(());
        };
        let here = (location.line, depth);
        let new_line = d.last != Some(here);
        d.last = Some(here);
        let stop = new_line
            && (d.breakpoints.contains(&location.line)
                || match d.mode {
                    StepMode::Run => false,
                    StepMode::Into => true,
                    StepMode::Over(at) => depth <= at,
                });
        if !stop {
            return Ok(());
        }
        let pause = self.pause_at(location);
        let reply = self.host.debug_pause(&pause);
        let d = self.debug.as_mut().expect("debugging");
        if let Some(lines) = reply.breakpoints {
            d.breakpoints = lines;
        }
        d.mode = match reply.command {
            crate::debug::DebugCommand::Continue => StepMode::Run,
            crate::debug::DebugCommand::TraceInto => StepMode::Into,
            crate::debug::DebugCommand::StepOver => StepMode::Over(depth),
            crate::debug::DebugCommand::Stop => return Err(Flow::Halt),
        };
        Ok(())
    }

    /// What a pause shows: the place, the calls, and every visible variable.
    fn pause_at(&self, location: Location) -> crate::debug::Pause {
        use crate::debug::{DebugValue, DebugVar};
        let view = |vars: &HashMap<String, Var>, local: bool| {
            let mut out: Vec<DebugVar> = vars
                .iter()
                .map(|(name, var)| DebugVar {
                    name: name.clone(),
                    value: match var {
                        Var::Scalar { value, .. } => DebugValue::Scalar(value.clone()),
                        Var::Array { low, items, .. } => DebugValue::Array {
                            low: *low,
                            items: items.clone(),
                        },
                    },
                    local,
                })
                .collect();
            out.sort_by(|a, b| a.name.cmp(&b.name));
            out
        };
        let mut vars = self
            .frames
            .last()
            .map(|f| view(&f.vars, true))
            .unwrap_or_default();
        let globals: Vec<DebugVar> = view(&self.state.globals, false)
            .into_iter()
            .filter(|g| !vars.iter().any(|l| l.name == g.name))
            .collect();
        vars.extend(globals);
        crate::debug::Pause {
            location,
            depth: self.frames.len(),
            calls: self.calls.clone(),
            vars,
        }
    }

    // ---- Variables -------------------------------------------------------------------------

    /// The variable `name` (lowercase) refers to: the current frame's, else the script's.
    fn var_mut(&mut self, key: &str) -> &mut Var {
        if let Some(frame) = self.frames.last_mut()
            && frame.vars.contains_key(key)
        {
            return frame.vars.get_mut(key).unwrap();
        }
        self.state
            .globals
            .entry(key.to_string())
            .or_insert_with(|| {
                let ty = Ty::of_name(key);
                Var::Scalar {
                    ty,
                    value: ty.default_value(),
                }
            })
    }

    pub(crate) fn read_var(&mut self, name: &str, location: Location) -> Exec<Value> {
        match self.var_mut(&name.to_ascii_lowercase()) {
            Var::Scalar { value, .. } => Ok(value.clone()),
            Var::Array { .. } => error(location, format!("array '{name}' used without an index")),
        }
    }

    pub(crate) fn write_var(&mut self, name: &str, value: Value, location: Location) -> Exec<()> {
        match self.var_mut(&name.to_ascii_lowercase()) {
            Var::Scalar { ty, value: slot } => {
                *slot = ty.coerce(value);
                Ok(())
            }
            Var::Array { .. } => error(location, format!("array '{name}' used without an index")),
        }
    }

    fn element_slot(
        &mut self,
        name: &str,
        index: i32,
        location: Location,
    ) -> Exec<(&mut Value, Ty)> {
        let key = name.to_ascii_lowercase();
        let in_frame = self
            .frames
            .last()
            .is_some_and(|f| f.vars.contains_key(&key));
        let var = if in_frame {
            self.frames.last_mut().unwrap().vars.get_mut(&key)
        } else {
            self.state.globals.get_mut(&key)
        };
        match var {
            Some(Var::Array { ty, low, items }) => {
                let high = *low + items.len() as i32 - 1;
                let (ty, low) = (*ty, *low);
                match items
                    .get_mut(index.wrapping_sub(low) as usize)
                    .filter(|_| index >= low)
                {
                    Some(slot) => Ok((slot, ty)),
                    None => error(
                        location,
                        format!("range check error: index {index} outside {low}..{high}"),
                    ),
                }
            }
            _ => error(
                location,
                format!("'{name}' is not an array (arrays must be declared in a var section)"),
            ),
        }
    }

    pub(crate) fn read_element(
        &mut self,
        name: &str,
        index: i32,
        location: Location,
    ) -> Exec<Value> {
        self.element_slot(name, index, location)
            .map(|(v, _)| v.clone())
    }

    pub(crate) fn write_element(
        &mut self,
        name: &str,
        index: i32,
        value: Value,
        location: Location,
    ) -> Exec<()> {
        let (slot, ty) = self.element_slot(name, index, location)?;
        *slot = ty.coerce(value);
        Ok(())
    }

    pub(crate) fn write_place(
        &mut self,
        place: &Place,
        value: Value,
        location: Location,
    ) -> Exec<()> {
        match place {
            Place::Variable(n) => self.write_var(n, value, location),
            Place::Element(n, i) => self.write_element(n, *i, value, location),
        }
    }

    // ---- Parameters ------------------------------------------------------------------------

    /// `$n`: the n-th parameter word ('' if absent).
    pub(crate) fn param_word(&self, n: u32) -> String {
        n.checked_sub(1)
            .and_then(|i| self.params.get(i as usize))
            .cloned()
            .unwrap_or_default()
    }

    /// `*n`: parameter words from n on, joined by spaces.
    pub(crate) fn param_rest(&self, n: u32) -> String {
        self.params
            .iter()
            .skip(n.saturating_sub(1) as usize)
            .cloned()
            .collect::<Vec<_>>()
            .join(" ")
    }
}
