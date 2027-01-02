//! Statement execution, declarations and user routine calls.

use super::{Exec, Flow, Frame, Machine, Place, Ty, Var, error};
use crate::ast::{Decl, Expr, ExprKind, Routine, RoutineKind, Stmt, StmtKind, Target, TypeRef};
use crate::token::Location;
use crate::value::Value;

/// Items an array may have, far more than real scripts use.
const MAX_ITEMS: i64 = 1_000_000;

impl<'a> Machine<'a> {
    pub(super) fn run_program(&mut self) -> Exec<()> {
        self.start_debugging();
        let program = self.program;
        for decl in &program.decls {
            if let Decl::Routine(r) = decl {
                self.routines.insert(r.name.to_ascii_lowercase(), r);
            }
        }
        for decl in &program.decls {
            self.declare(decl, false)?;
        }
        self.exec_all(&program.body)
    }

    /// Declares variables and constants, either script-wide (kept between runs: existing
    /// variables keep their values) or in the current routine frame.
    fn declare(&mut self, decl: &Decl, local: bool) -> Exec<()> {
        match decl {
            Decl::Routine(_) => Ok(()),
            Decl::Const(consts) => {
                for c in consts {
                    let value = self.eval(&c.value)?;
                    let ty = Ty::of_name(&c.name);
                    self.insert_var(
                        &c.name,
                        Var::Scalar {
                            ty,
                            value: ty.coerce(value),
                        },
                        local,
                        true,
                    );
                }
                Ok(())
            }
            Decl::Var(vars) => {
                for v in vars {
                    for name in &v.names {
                        let var = match &v.ty {
                            TypeRef::Named(t) => {
                                let ty = Ty::of_declared(t, name);
                                Var::Scalar {
                                    ty,
                                    value: ty.default_value(),
                                }
                            }
                            TypeRef::Array { low, high, element } => {
                                let (lo, hi) =
                                    (self.eval(low)?.to_number(), self.eval(high)?.to_number());
                                if hi < lo {
                                    return error(
                                        v.location,
                                        format!("array '{name}' has bounds {lo}..{hi}"),
                                    );
                                }
                                let size = i64::from(hi) - i64::from(lo) + 1;
                                if size > MAX_ITEMS {
                                    return error(
                                        v.location,
                                        format!("array '{name}' is too large ({size} items)"),
                                    );
                                }
                                let ty = Ty::of_declared(element, name);
                                Var::Array {
                                    ty,
                                    low: lo,
                                    items: vec![ty.default_value(); size as usize],
                                }
                            }
                        };
                        self.insert_var(name, var, local, false);
                    }
                }
                Ok(())
            }
        }
    }

    fn insert_var(&mut self, name: &str, var: Var, local: bool, replace: bool) {
        let key = name.to_ascii_lowercase();
        if local {
            self.frames
                .last_mut()
                .expect("a frame")
                .vars
                .insert(key, var);
        } else if replace || !self.state.globals.contains_key(&key) {
            self.state.globals.insert(key, var);
        }
    }

    pub(super) fn exec_all(&mut self, stmts: &[Stmt]) -> Exec<()> {
        stmts.iter().try_for_each(|s| self.exec(s))
    }

    fn exec(&mut self, stmt: &Stmt) -> Exec<()> {
        let at = stmt.location;
        self.check_depth(at)?;
        self.step(at)?;
        match &stmt.kind {
            StmtKind::Empty => Ok(()),
            StmtKind::Block(body) => self.exec_all(body),
            StmtKind::Assign { target, value } => {
                let v = self.eval(value)?;
                match target {
                    Target::Variable(name) => self.write_var(name, v, at),
                    Target::Element(name, index) => {
                        let i = self.eval(index)?.to_number();
                        self.write_element(name, i, v, at)
                    }
                }
            }
            StmtKind::Call { name, args } => self.call(name, args, at).map(|_| ()),
            StmtKind::If {
                condition,
                then_branch,
                else_branch,
            } => {
                if self.eval(condition)?.is_true() {
                    self.exec(then_branch)
                } else if let Some(e) = else_branch {
                    self.exec(e)
                } else {
                    Ok(())
                }
            }
            StmtKind::While { condition, body } => {
                while self.eval(condition)?.is_true() {
                    self.exec(body)?;
                    self.step(at)?;
                }
                Ok(())
            }
            StmtKind::For {
                variable,
                from,
                to,
                body,
            } => {
                let (start, end) = (self.eval(from)?.to_number(), self.eval(to)?.to_number());
                for i in start..=end {
                    self.write_var(variable, Value::Number(i), at)?;
                    self.exec(body)?;
                    self.step(at)?;
                }
                Ok(())
            }
            StmtKind::Repeat { body, until } => loop {
                self.exec_all(body)?;
                self.step(at)?;
                if self.eval(until)?.is_true() {
                    return Ok(());
                }
            },
            StmtKind::Case {
                subject,
                arms,
                otherwise,
            } => {
                let v = self.eval(subject)?;
                for arm in arms {
                    for label in &arm.labels {
                        let l = self.eval(label)?;
                        if crate::ops::binary(crate::ast::BinaryOp::Equal, &v, &l)
                            .map(|r| r.is_true())
                            .unwrap_or(false)
                        {
                            return self.exec(&arm.body);
                        }
                    }
                }
                otherwise.as_ref().map_or(Ok(()), |o| self.exec(o))
            }
        }
    }

    /// Calls a user routine. Returns the function result (or 0 for procedures).
    pub(super) fn call_routine(
        &mut self,
        routine: &Routine,
        args: &[Expr],
        at: Location,
    ) -> Exec<Value> {
        let names: Vec<(&str, bool, &str)> = routine
            .params
            .iter()
            .flat_map(|p| {
                p.names
                    .iter()
                    .map(move |n| (n.as_str(), p.by_ref, p.ty.as_str()))
            })
            .collect();
        if names.len() != args.len() {
            return error(
                at,
                format!(
                    "'{}' expects {} arguments, got {}",
                    routine.name,
                    names.len(),
                    args.len()
                ),
            );
        }
        // Evaluate arguments in the caller's frame; remember where `var` arguments came from.
        let mut frame = Frame::default();
        let mut write_backs = Vec::new();
        for ((name, by_ref, ty), arg) in names.iter().zip(args) {
            let value = self.eval(arg)?;
            if *by_ref {
                write_backs.push((name.to_ascii_lowercase(), self.place_of(arg)?));
            }
            let ty = Ty::of_declared(ty, name);
            frame.vars.insert(
                name.to_ascii_lowercase(),
                Var::Scalar {
                    ty,
                    value: ty.coerce(value),
                },
            );
        }
        let result_key = routine.name.to_ascii_lowercase();
        if routine.kind == RoutineKind::Function {
            let ty = Ty::of_declared(routine.result.as_deref().unwrap_or(""), &routine.name);
            frame.vars.insert(
                result_key.clone(),
                Var::Scalar {
                    ty,
                    value: ty.default_value(),
                },
            );
        }
        self.frames.push(frame);
        self.calls.push(routine.name.clone());
        let outcome = routine
            .decls
            .iter()
            .try_for_each(|d| self.declare(d, true))
            .and_then(|_| self.exec_all(&routine.body));
        let frame = self.frames.pop().expect("the frame we pushed");
        self.calls.pop();
        outcome?;
        for (key, place) in write_backs {
            if let Some(Var::Scalar { value, .. }) = frame.vars.get(&key) {
                self.write_place(&place, value.clone(), at)?;
            }
        }
        Ok(match frame.vars.get(&result_key) {
            Some(Var::Scalar { value, .. }) if routine.kind == RoutineKind::Function => {
                value.clone()
            }
            _ => Value::Number(0),
        })
    }

    /// The variable or element an argument names, for `var` parameters.
    pub(super) fn place_of(&mut self, arg: &Expr) -> Exec<Place> {
        match &arg.kind {
            ExprKind::Name(n) => Ok(Place::Variable(n.clone())),
            ExprKind::Element(n, i) => Ok(Place::Element(n.clone(), self.eval(i)?.to_number())),
            _ => error(arg.location, "a var parameter needs a variable"),
        }
    }
}

impl From<super::RuntimeError> for Flow {
    fn from(e: super::RuntimeError) -> Self {
        Flow::Error(e)
    }
}
