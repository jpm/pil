//! Built-in procedures and functions (reference: "PIL Procedures and Function Reference").
//! Pure ones compute from their arguments; the rest go through the host.

use super::{Exec, Flow, Machine, error};
use crate::ast::{Expr, ExprKind};
use crate::token::Location;
use crate::value::Value;
use crate::{datetime, files, ini, stdlib};

fn text(s: String) -> Value {
    Value::Text(s)
}

impl<'a> Machine<'a> {
    /// Built-ins that return a value and may be called without parentheses (`x := unixtime;`).
    pub(super) fn is_builtin_function(name: &str) -> bool {
        matches!(name, "unixtime")
    }

    // Not inlined: its locals would take stack in every nested call.
    #[inline(never)]
    /// Runs built-in `name` (lowercase). `None` if there is no such built-in.
    pub(super) fn call_builtin(
        &mut self,
        name: &str,
        args: &[Expr],
        at: Location,
    ) -> Option<Exec<Value>> {
        Some(match name {
            "writeln" => self.joined(args).map(|text| {
                self.host.writeln(&text);
                Value::Number(0)
            }),
            "command" => self.joined(args).map(|text| {
                let state = std::mem::take(&mut *self.state);
                *self.state = self.host.command_sharing(&text, state);
                Value::Number(0)
            }),
            "halt" => Err(Flow::Halt),
            "breathe" => {
                self.host.breathe();
                Ok(Value::Number(0))
            }
            "inttostr" => self
                .args(args, 1, at)
                .map(|a| Value::Text(a[0].to_number().to_string())),
            "strtoint" => self
                .args(args, 1, at)
                .map(|a| Value::Number(crate::value::delphi_str_to_int(&a[0].to_text()))),
            "random" => self.args(args, 1, at).map(|a| {
                let range = a[0].to_number();
                Value::Number(if range <= 0 {
                    0
                } else {
                    self.host.random(range)
                })
            }),
            "unixtime" => self
                .args(args, 0, at)
                .map(|_| Value::Number(self.host.unix_time() as i32)),
            // ---- Channel queries (the host gives the names list) ----
            "isop" | "hasvoice" => self.args(args, 2, at).map(|a| {
                let nick = a[1].to_text();
                let found = self
                    .host
                    .channel_members(&a[0].to_text())
                    .into_iter()
                    .find(|m| m.nick.eq_ignore_ascii_case(&nick));
                Value::from_bool(found.is_some_and(|m| if name == "isop" { m.op } else { m.voice }))
            }),
            "nickcount" | "snickcount" => self.args(args, 1, at).map(|a| {
                let members = self.host.channel_members(&a[0].to_text());
                Value::Number(
                    members
                        .iter()
                        .filter(|m| name == "nickcount" || m.selected)
                        .count() as i32,
                )
            }),
            "nicklist" | "snicklist" => self.args(args, 2, at).map(|a| {
                let index = a[1].to_number();
                let members = self.host.channel_members(&a[0].to_text());
                let mut chosen = members
                    .into_iter()
                    .filter(|m| name == "nicklist" || m.selected);
                let nick = if index < 1 {
                    None
                } else {
                    chosen.nth(index as usize - 1)
                };
                text(nick.map(|m| m.nick).unwrap_or_default())
            }),
            "userlevel" => self
                .args(args, 2, at)
                .map(|a| text(self.host.user_level(&a[0].to_text(), &a[1].to_text()))),
            // ---- Dates (pure, see datetime.rs; the host gives the local offset) ----
            "unixtimetostr" => self.args(args, 2, at).map(|a| {
                let t = i64::from(a[1].to_number());
                let offset = self.host.utc_offset(t);
                text(datetime::format(
                    &a[0].to_text(),
                    &datetime::civil(t, offset),
                ))
            }),
            "strtounixtime" => self.args(args, 1, at).map(|a| {
                // The offset at the date given, not today's: summer time may be on in one only.
                Value::Number(datetime::parse(&a[0].to_text(), 0).map_or(0, |local| {
                    let near = local - self.host.utc_offset(local);
                    (local - self.host.utc_offset(near)) as i32
                }))
            }),
            // ---- Strings (pure, see stdlib.rs) ----
            "strcopy" => self.args(args, 3, at).map(|a| {
                text(stdlib::copy(
                    &a[0].to_text(),
                    a[1].to_number(),
                    a[2].to_number(),
                ))
            }),
            "strlen" => self
                .args(args, 1, at)
                .map(|a| Value::Number(a[0].to_text().chars().count() as i32)),
            "strpos" => self
                .args(args, 2, at)
                .map(|a| Value::Number(stdlib::pos(&a[0].to_text(), &a[1].to_text()))),
            "strmatch" => self
                .args(args, 2, at)
                .map(|a| Value::from_bool(stdlib::matches(&a[0].to_text(), &a[1].to_text()))),
            "strupper" => self
                .args(args, 1, at)
                .map(|a| text(stdlib::upper(&a[0].to_text()))),
            "strlower" => self
                .args(args, 1, at)
                .map(|a| text(stdlib::lower(&a[0].to_text()))),
            "char" => self
                .args(args, 1, at)
                .map(|a| text(stdlib::char(a[0].to_number()))),
            "ord" => self
                .args(args, 1, at)
                .map(|a| Value::Number(stdlib::ord(&a[0].to_text()))),
            // ---- Network helpers (pure) ----
            "addressmask" => self
                .args(args, 2, at)
                .map(|a| text(stdlib::address_mask(&a[0].to_text(), a[1].to_number()))),
            "iptolongip" => self
                .args(args, 1, at)
                .map(|a| text(stdlib::ip_to_long(&a[0].to_text()))),
            "longiptoip" => self
                .args(args, 1, at)
                .map(|a| text(stdlib::long_to_ip(&a[0].to_text()))),
            // ---- Strings with a var parameter: compute, then write the new value back ----
            "strdel" => self.with_var(args, 3, 0, at, |_, a| {
                (
                    Value::Number(0),
                    Some(text(stdlib::delete(
                        &a[0].to_text(),
                        a[1].to_number(),
                        a[2].to_number(),
                    ))),
                )
            }),
            "strins" => self.with_var(args, 3, 1, at, |_, a| {
                (
                    Value::Number(0),
                    Some(text(stdlib::insert(
                        &a[0].to_text(),
                        &a[1].to_text(),
                        a[2].to_number(),
                    ))),
                )
            }),
            "strtoken" => self.with_var(args, 1, 0, at, |_, a| {
                let (word, rest) = stdlib::token(&a[0].to_text());
                (text(word), Some(text(rest)))
            }),
            // ---- Files (pure line/INI logic in files.rs and ini.rs; the host reads and writes) ----
            "fileexists" => self
                .args(args, 1, at)
                .map(|a| Value::from_bool(self.host.file_size(&a[0].to_text()).is_some())),
            "filesize" => self.args(args, 1, at).map(|a| {
                Value::Number(
                    self.host
                        .file_size(&a[0].to_text())
                        .map_or(-1, |n| n as i32),
                )
            }),
            "fileread" => self.with_var(args, 3, 2, at, |m, a| {
                let lines = m
                    .host
                    .read_file(&a[0].to_text())
                    .map(|b| files::lines(&b))
                    .unwrap_or_default();
                let line = match a[1].to_number() {
                    0 if !lines.is_empty() => lines
                        .get(m.host.random(lines.len() as i32) as usize)
                        .cloned(),
                    n => files::read_line(&lines, n),
                };
                (Value::from_bool(line.is_some()), line.map(text))
            }),
            "filewrite" => self.args(args, 3, at).map(|a| {
                let path = a[0].to_text();
                let lines = self
                    .host
                    .read_file(&path)
                    .map(|b| files::lines(&b))
                    .unwrap_or_default();
                let written = files::write_line(&lines, a[1].to_number(), &a[2].to_text())
                    .is_some_and(|new| self.host.write_file(&path, &files::to_bytes(&new)));
                Value::from_bool(written)
            }),
            "iniread" => self.args(args, 4, at).map(|a| {
                let path = self.ini_path(&a[0].to_text());
                let lines = self
                    .host
                    .read_file(&path)
                    .map(|b| files::lines(&b))
                    .unwrap_or_default();
                text(
                    ini::read(&lines, &a[1].to_text(), &a[2].to_text())
                        .unwrap_or_else(|| a[3].to_text()),
                )
            }),
            "iniwrite" => self.args(args, 4, at).map(|a| {
                let path = self.ini_path(&a[0].to_text());
                let lines = self
                    .host
                    .read_file(&path)
                    .map(|b| files::lines(&b))
                    .unwrap_or_default();
                let new = ini::write(&lines, &a[1].to_text(), &a[2].to_text(), &a[3].to_text());
                self.host.write_file(&path, &files::to_bytes(&new));
                Value::Number(0)
            }),
            "whereis" => self
                .args(args, 2, at)
                .map(|a| text(self.host.find_file(&a[0].to_text(), &a[1].to_text()))),
            // ---- Modal dialogs and DDE ----
            "messagebox" => self.args(args, 3, at).map(|a| {
                Value::Number(self.host.message_box(
                    &a[0].to_text(),
                    &a[1].to_text(),
                    a[2].to_number(),
                ))
            }),
            "inputquery" => self.with_var(args, 3, 2, at, |m, a| {
                let answer = m
                    .host
                    .input_query(&a[0].to_text(), &a[1].to_text(), &a[2].to_text());
                (Value::from_bool(answer.is_some()), answer.map(text))
            }),
            "filequery" => self.with_var(args, 4, 3, at, |m, a| {
                let answer = m.host.file_query(
                    &a[0].to_text(),
                    &a[1].to_text(),
                    &a[2].to_text(),
                    &a[3].to_text(),
                );
                (Value::from_bool(answer.is_some()), answer.map(text))
            }),
            "ddepoke" => self.args(args, 4, at).map(|a| {
                self.host.dde_poke(
                    &a[0].to_text(),
                    &a[1].to_text(),
                    &a[2].to_text(),
                    &a[3].to_text(),
                );
                Value::Number(0)
            }),
            "dderequest" => self.args(args, 3, at).map(|a| {
                text(
                    self.host
                        .dde_request(&a[0].to_text(), &a[1].to_text(), &a[2].to_text()),
                )
            }),
            _ => return self.call_gui(name, args, at),
        })
    }

    /// Calls a built-in whose argument `var_index` is a `var` parameter. `f` gets the machine and
    /// all argument values and returns (result, new value for the var argument, if it changes).
    fn with_var(
        &mut self,
        args: &[Expr],
        count: usize,
        var_index: usize,
        at: Location,
        f: impl FnOnce(&mut Self, &[Value]) -> (Value, Option<Value>),
    ) -> Exec<Value> {
        let values = self.args(args, count, at)?;
        let place = self.place_of(&args[var_index])?;
        let (result, new_value) = f(self, &values);
        if let Some(v) = new_value {
            self.write_place(&place, v, args[var_index].location)?;
        }
        Ok(result)
    }

    /// INI files given without a path live in the \windows directory.
    fn ini_path(&mut self, name: &str) -> String {
        if name.contains(['\\', '/', ':']) {
            name.to_string()
        } else {
            format!("{}\\{name}", self.host.windows_dir())
        }
    }

    /// Evaluates exactly `count` arguments.
    pub(super) fn args(&mut self, args: &[Expr], count: usize, at: Location) -> Exec<Vec<Value>> {
        if args.len() != count {
            return error(
                at,
                format!("expected {count} argument(s), got {}", args.len()),
            );
        }
        args.iter().map(|a| self.eval(a)).collect()
    }

    /// `writeln`/`command`: the text of every argument joined, skipping omitted ones.
    fn joined(&mut self, args: &[Expr]) -> Exec<String> {
        args.iter()
            .filter(|a| !matches!(a.kind, ExprKind::Omitted))
            .map(|a| self.eval(a).map(|v| v.to_text()))
            .collect()
    }
}
