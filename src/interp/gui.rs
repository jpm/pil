//! GUI built-ins: thin adapters from PIL calls to the pure model in `crate::gui`.
//! Each one updates the host's model and forwards the resulting changes to `Host::render`.

use super::{Exec, Machine};
use crate::ast::Expr;
use crate::files;
use crate::gui::{Brush, Change, Kind, Pen, Rect, rgb};
use crate::token::Location;
use crate::value::Value;

fn num(n: i32) -> Value {
    Value::Number(n)
}

impl<'a> Machine<'a> {
    /// Sends changes to the front end; returns `result` for convenience.
    fn show(&mut self, result: Value, changes: Vec<Change>) -> Value {
        if !changes.is_empty() {
            self.host.render(changes);
        }
        result
    }

    /// PIRCH98 shows new windows at once unless the script sets `AutoShowWindows := false`
    /// (as Tip-A-Cow does). Pil.hlp's "initially invisible" predates that: PIRCH32's own
    /// uwho.pil and 119 of the 188 published scripts with windows never make them visible.
    fn auto_show(&self) -> bool {
        self.state.get("autoshowwindows").is_none_or(Value::is_true)
    }

    pub(super) fn call_gui(
        &mut self,
        name: &str,
        args: &[Expr],
        at: Location,
    ) -> Option<Exec<Value>> {
        let n = |a: &[Value], i: usize| a[i].to_number();
        Some(match name {
            "createwindow" => self.args(args, 5, at).map(|a| {
                let rect = Rect {
                    left: n(&a, 1),
                    top: n(&a, 2),
                    width: n(&a, 3),
                    height: n(&a, 4),
                };
                let show = self.auto_show();
                let (id, changes) = self.host.gui().create_window(&a[0].to_text(), rect, show);
                self.show(num(id), changes)
            }),
            "creategadget" => self.args(args, 6, at).map(|a| {
                let rect = Rect {
                    left: n(&a, 2),
                    top: n(&a, 3),
                    width: n(&a, 4),
                    height: n(&a, 5),
                };
                let (id, changes) = self.host.gui().create_gadget(n(&a, 0), n(&a, 1), rect);
                self.show(num(id), changes)
            }),
            "destroywindow" => self.args(args, 1, at).map(|a| {
                let changes = self.host.gui().destroy(n(&a, 0));
                self.show(num(0), changes)
            }),
            "getwindowtext" => self
                .args(args, 1, at)
                .map(|a| Value::Text(self.host.gui().text(n(&a, 0)))),
            "setwindowtext" => self.args(args, 2, at).map(|a| {
                let changes = self.host.gui().set_text(n(&a, 0), &a[1].to_text());
                self.show(num(0), changes)
            }),
            "getwindowattr" => self
                .args(args, 2, at)
                .map(|a| num(self.host.gui().attr(n(&a, 0), n(&a, 1)))),
            "setwindowattr" => self.args(args, 3, at).map(|a| {
                let changes = self.host.gui().set_attr(n(&a, 0), n(&a, 1), n(&a, 2));
                self.show(num(0), changes)
            }),
            "setevent" => self.args(args, 3, at).map(|a| {
                self.host
                    .gui()
                    .set_event(n(&a, 0), n(&a, 1), &a[2].to_text());
                self.host.event_set(n(&a, 0), n(&a, 1));
                num(0)
            }),
            // PIRCH98, undocumented: the native handle. Ours is the id itself.
            "getwindowhandle" => self.args(args, 1, at).map(|a| a[0].clone()),
            // ---- Lists ----
            "listappend" => self.args(args, 2, at).map(|a| {
                let (index, changes) = self.host.gui().list_append(n(&a, 0), &a[1].to_text());
                self.show(num(index), changes)
            }),
            "listinsert" => self.args(args, 3, at).map(|a| {
                let (ok, changes) =
                    self.host
                        .gui()
                        .list_insert(n(&a, 0), n(&a, 1), &a[2].to_text());
                self.show(Value::from_bool(ok), changes)
            }),
            "listdelete" => self.args(args, 2, at).map(|a| {
                let (ok, changes) = self.host.gui().list_delete(n(&a, 0), n(&a, 1));
                self.show(Value::from_bool(ok), changes)
            }),
            "listclear" => self.args(args, 1, at).map(|a| {
                let changes = self.host.gui().list_clear(n(&a, 0));
                self.show(num(0), changes)
            }),
            "listcount" => self
                .args(args, 1, at)
                .map(|a| num(self.host.gui().list_count(n(&a, 0)))),
            "listget" => self
                .args(args, 2, at)
                .map(|a| Value::Text(self.host.gui().list_get(n(&a, 0), n(&a, 1)))),
            "listsearch" => self
                .args(args, 2, at)
                .map(|a| num(self.host.gui().list_search(n(&a, 0), &a[1].to_text()))),
            "listselection" => self
                .args(args, 1, at)
                .map(|a| num(self.host.gui().list_selection(n(&a, 0)))),
            "listsetselection" => self.args(args, 2, at).map(|a| {
                let changes = self.host.gui().list_set_selection(n(&a, 0), n(&a, 1));
                self.show(num(0), changes)
            }),
            // ---- Files into and out of gadgets ----
            "loadfromfile" => self.args(args, 2, at).map(|a| {
                let (id, path) = (n(&a, 0), a[1].to_text());
                let kind = self.host.gui().get(id).map(|w| w.kind);
                let (ok, changes) = match kind {
                    Some(Kind::Image) => self.host.gui().load_image(id, &path),
                    Some(_) => match self.host.read_file(&path) {
                        Some(bytes) => self.host.gui().set_items(id, files::lines(&bytes)),
                        None => (false, Vec::new()),
                    },
                    None => (false, Vec::new()),
                };
                self.show(Value::from_bool(ok), changes)
            }),
            "savetofile" => self.args(args, 2, at).map(|a| {
                let (id, path) = (n(&a, 0), a[1].to_text());
                let lines = self
                    .host
                    .gui()
                    .get(id)
                    .filter(|w| w.kind != Kind::Image)
                    .map(|w| w.items.clone());
                Value::from_bool(
                    lines.is_some_and(|l| self.host.write_file(&path, &files::to_bytes(&l))),
                )
            }),
            // ---- Drawing on images ----
            "rgb" => self
                .args(args, 3, at)
                .map(|a| num(rgb(n(&a, 0), n(&a, 1), n(&a, 2)))),
            "setpen" => self.args(args, 4, at).map(|a| {
                self.host.gui().set_pen(
                    n(&a, 0),
                    Pen {
                        style: n(&a, 1),
                        color: n(&a, 2),
                        mode: n(&a, 3),
                    },
                );
                num(0)
            }),
            "setbrush" => self.args(args, 3, at).map(|a| {
                self.host.gui().set_brush(
                    n(&a, 0),
                    Brush {
                        style: n(&a, 1),
                        color: n(&a, 2),
                    },
                );
                num(0)
            }),
            "moveto" => self.args(args, 3, at).map(|a| {
                self.host.gui().move_to(n(&a, 0), (n(&a, 1), n(&a, 2)));
                num(0)
            }),
            "lineto" => self.args(args, 3, at).map(|a| {
                let changes = self.host.gui().line_to(n(&a, 0), (n(&a, 1), n(&a, 2)));
                self.show(num(0), changes)
            }),
            "line" => self.args(args, 5, at).map(|a| {
                let changes =
                    self.host
                        .gui()
                        .line(n(&a, 0), (n(&a, 1), n(&a, 2)), (n(&a, 3), n(&a, 4)));
                self.show(num(0), changes)
            }),
            "rectangle" => self.args(args, 5, at).map(|a| {
                let changes =
                    self.host
                        .gui()
                        .rectangle(n(&a, 0), (n(&a, 1), n(&a, 2)), (n(&a, 3), n(&a, 4)));
                self.show(num(0), changes)
            }),
            "textout" => self.args(args, 5, at).map(|a| {
                let changes = self.host.gui().text_out(
                    n(&a, 0),
                    (n(&a, 1), n(&a, 2)),
                    n(&a, 3),
                    &a[4].to_text(),
                );
                self.show(num(0), changes)
            }),
            "navigateweb" => self.args(args, 2, at).map(|a| {
                let changes = self.host.gui().navigate(n(&a, 0), &a[1].to_text());
                self.show(num(0), changes)
            }),
            _ => return None,
        })
    }
}
