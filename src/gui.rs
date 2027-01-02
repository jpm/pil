//! The PIL GUI as a pure, Rust-owned widget model.
//!
//! Every built-in (createwindow, setwindowtext, listappend, …) is a deterministic state
//! transition that returns the `Change`s a native front end must render. The front end reports
//! user input back (`user_text`, `user_checked`, `user_selected`) and asks `handler` which
//! command a click or close runs. The model is the source of truth, so `getwindowtext` never
//! has to ask the UI thread.
//!
//! ASSUMPTIONS: ids are handed out from 1 upward; unknown ids are ignored (reads give '' / 0);
//! list indexes are 1-based everywhere, including `listappend`'s result.

use std::collections::BTreeMap;

pub type Id = i32;

/// Gadget types (reference: CreateGadget). 18 is the undocumented web browser used with
/// `navigateweb`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Window,
    Label,
    Edit,
    Memo,
    Button,
    CheckBox,
    Radio,
    ListBox,
    Combo,
    Group,
    Panel,
    Card,
    Grid,
    TextScroller,
    Image,
    Browser,
    Unknown(i32),
}

impl Kind {
    pub fn from_number(n: i32) -> Kind {
        use Kind::*;
        match n {
            1 => Label,
            2 => Edit,
            3 => Memo,
            4 => Button,
            5 => CheckBox,
            6 => Radio,
            7 => ListBox,
            8 => Combo,
            9 => Group,
            10 => Panel,
            11 => Card,
            12 => Grid,
            13 => TextScroller,
            14 => Image,
            18 => Browser,
            n => Unknown(n),
        }
    }

    fn has_items(self) -> bool {
        matches!(
            self,
            Kind::ListBox | Kind::Combo | Kind::TextScroller | Kind::Memo
        )
    }
}

/// Attribute numbers (reference: SetWindowAttr).
pub mod attr {
    pub const COLOR: i32 = 1;
    pub const TEXT_COLOR: i32 = 2;
    pub const ALIGN: i32 = 3;
    pub const ALIGNMENT: i32 = 4;
    pub const BORDER: i32 = 5;
    pub const ENABLED: i32 = 6;
    pub const VISIBLE: i32 = 7;
    pub const CHECKED: i32 = 8;
    pub const DEFAULT_BUTTON: i32 = 9;
    pub const CANCEL_BUTTON: i32 = 10;
    pub const WIN_STYLE: i32 = 11;
    pub const WIN_BORDER: i32 = 12;
}

/// Delphi system colours (clBtnFace, clWindow, clWindowText), as Delphi stores them.
pub const CL_BTN_FACE: i32 = 0x8000_000Fu32 as i32;
pub const CL_WINDOW: i32 = 0x8000_0005u32 as i32;
pub const CL_WINDOW_TEXT: i32 = 0x8000_0008u32 as i32;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Pen {
    pub style: i32,
    pub color: i32,
    pub mode: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Brush {
    pub style: i32,
    pub color: i32,
}

/// A drawing operation on an image gadget.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Draw {
    Line {
        from: (i32, i32),
        to: (i32, i32),
        pen: Pen,
    },
    Rectangle {
        from: (i32, i32),
        to: (i32, i32),
        pen: Pen,
        brush: Brush,
    },
    Text {
        at: (i32, i32),
        align: i32,
        text: String,
    },
}

/// What the front end must do to mirror the model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    Created {
        id: Id,
        parent: Option<Id>,
        kind: Kind,
        rect: Rect,
        text: String,
    },
    Destroyed {
        id: Id,
    },
    Text {
        id: Id,
        text: String,
    },
    Attr {
        id: Id,
        attr: i32,
        value: i32,
    },
    Items {
        id: Id,
        items: Vec<String>,
    },
    Selection {
        id: Id,
        index: i32,
    },
    Draw {
        id: Id,
        op: Draw,
    },
    LoadImage {
        id: Id,
        path: String,
    },
    Navigate {
        id: Id,
        url: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Widget {
    pub kind: Kind,
    pub parent: Option<Id>,
    pub rect: Rect,
    pub text: String,
    pub attrs: BTreeMap<i32, i32>,
    pub items: Vec<String>,
    /// 1-based selected item, 0 for none.
    pub selection: i32,
    /// Event number to the command line it runs.
    pub events: BTreeMap<i32, String>,
    pub pen: Pen,
    pub brush: Brush,
    pub pen_pos: (i32, i32),
}

impl Widget {
    fn new(kind: Kind, parent: Option<Id>, rect: Rect, text: &str, visible: bool) -> Self {
        let color = match kind {
            Kind::Edit | Kind::Memo | Kind::ListBox | Kind::Combo | Kind::TextScroller => CL_WINDOW,
            _ => CL_BTN_FACE,
        };
        let attrs = BTreeMap::from([
            (attr::COLOR, color),
            (attr::TEXT_COLOR, CL_WINDOW_TEXT),
            (attr::ENABLED, 1),
            (attr::VISIBLE, i32::from(visible)),
        ]);
        Widget {
            kind,
            parent,
            rect,
            text: text.to_string(),
            attrs,
            items: Vec::new(),
            selection: 0,
            events: BTreeMap::new(),
            pen: Pen {
                mode: 4,
                ..Pen::default()
            },
            brush: Brush {
                color: 0xFF_FFFF,
                ..Brush::default()
            },
            pen_pos: (0, 0),
        }
    }
}

/// All PIL windows and gadgets of a session (shared by every script).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Gui {
    widgets: BTreeMap<Id, Widget>,
    last_id: Id,
}

impl Gui {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get(&self, id: Id) -> Option<&Widget> {
        self.widgets.get(&id)
    }

    fn add(&mut self, widget: Widget) -> (Id, Vec<Change>) {
        self.last_id += 1;
        let id = self.last_id;
        let change = Change::Created {
            id,
            parent: widget.parent,
            kind: widget.kind,
            rect: widget.rect,
            text: widget.text.clone(),
        };
        self.widgets.insert(id, widget);
        (id, vec![change])
    }

    /// `createwindow(caption, left, top, width, height)`: hidden unless `show` (AutoShowWindows).
    pub fn create_window(&mut self, caption: &str, rect: Rect, show: bool) -> (Id, Vec<Change>) {
        let mut w = Widget::new(Kind::Window, None, rect, caption, show);
        w.attrs.insert(attr::WIN_STYLE, 0);
        w.attrs.insert(attr::WIN_BORDER, 4);
        let (id, mut changes) = self.add(w);
        if show {
            changes.push(Change::Attr {
                id,
                attr: attr::VISIBLE,
                value: 1,
            });
        }
        (id, changes)
    }

    /// `creategadget(parent, type, left, top, width, height)`; 0 if the parent doesn't exist.
    pub fn create_gadget(&mut self, parent: Id, kind: i32, rect: Rect) -> (Id, Vec<Change>) {
        if !self.widgets.contains_key(&parent) {
            return (0, Vec::new());
        }
        self.add(Widget::new(
            Kind::from_number(kind),
            Some(parent),
            rect,
            "",
            true,
        ))
    }

    /// `destroywindow(id)`: removes the widget and everything inside it.
    pub fn destroy(&mut self, id: Id) -> Vec<Change> {
        let children: Vec<Id> = self
            .widgets
            .iter()
            .filter(|(_, w)| w.parent == Some(id))
            .map(|(&c, _)| c)
            .collect();
        let mut changes: Vec<Change> = children.into_iter().flat_map(|c| self.destroy(c)).collect();
        if self.widgets.remove(&id).is_some() {
            changes.push(Change::Destroyed { id });
        }
        changes
    }

    /// `getwindowtext(id)`. A memo's text is its lines joined by CRLF.
    pub fn text(&self, id: Id) -> String {
        match self.get(id) {
            Some(w) if w.kind == Kind::Memo => w.items.join("\r\n"),
            Some(w) => w.text.clone(),
            None => String::new(),
        }
    }

    /// `setwindowtext(id, text)`.
    pub fn set_text(&mut self, id: Id, text: &str) -> Vec<Change> {
        let Some(w) = self.widgets.get_mut(&id) else {
            return Vec::new();
        };
        if w.kind == Kind::Memo {
            w.items = text.lines().map(str::to_string).collect();
        }
        w.text = text.to_string();
        vec![Change::Text {
            id,
            text: text.to_string(),
        }]
    }

    /// `getwindowattr(id, attr)`: 0 for attributes never set.
    pub fn attr(&self, id: Id, attr: i32) -> i32 {
        self.get(id)
            .and_then(|w| w.attrs.get(&attr).copied())
            .unwrap_or(0)
    }

    /// `setwindowattr(id, attr, value)`. Checking a radio button unchecks its siblings.
    pub fn set_attr(&mut self, id: Id, attr: i32, value: i32) -> Vec<Change> {
        let Some(w) = self.widgets.get_mut(&id) else {
            return Vec::new();
        };
        w.attrs.insert(attr, value);
        let (kind, parent) = (w.kind, w.parent);
        let mut changes = vec![Change::Attr { id, attr, value }];
        if kind == Kind::Radio && attr == attr::CHECKED && value != 0 {
            for (&other, sibling) in self.widgets.iter_mut() {
                if other != id
                    && sibling.kind == Kind::Radio
                    && sibling.parent == parent
                    && sibling.attrs.get(&attr::CHECKED) == Some(&1)
                {
                    sibling.attrs.insert(attr::CHECKED, 0);
                    changes.push(Change::Attr {
                        id: other,
                        attr: attr::CHECKED,
                        value: 0,
                    });
                }
            }
        }
        changes
    }

    /// `setevent(id, event, command)`.
    pub fn set_event(&mut self, id: Id, event: i32, command: &str) {
        if let Some(w) = self.widgets.get_mut(&id) {
            w.events.insert(event, command.to_string());
        }
    }

    /// The command to run for `event` on `id` (1 = click for buttons, close for windows).
    pub fn handler(&self, id: Id, event: i32) -> Option<String> {
        self.get(id)?.events.get(&event).cloned()
    }
}

/// Lists (list boxes, combos, text scrollers; memos hold their lines as items).
impl Gui {
    fn list_mut(&mut self, id: Id) -> Option<&mut Widget> {
        self.widgets.get_mut(&id).filter(|w| w.kind.has_items())
    }

    fn items_changed(&self, id: Id) -> Vec<Change> {
        self.get(id)
            .map(|w| {
                vec![Change::Items {
                    id,
                    items: w.items.clone(),
                }]
            })
            .unwrap_or_default()
    }

    /// `listappend`: the new item's index, or 0.
    pub fn list_append(&mut self, id: Id, item: &str) -> (i32, Vec<Change>) {
        let Some(w) = self.list_mut(id) else {
            return (0, Vec::new());
        };
        w.items.push(item.to_string());
        (w.items.len() as i32, self.items_changed(id))
    }

    /// `listinsert`: 1 on success. Index `count + 1` appends.
    pub fn list_insert(&mut self, id: Id, index: i32, item: &str) -> (bool, Vec<Change>) {
        let Some(w) = self.list_mut(id) else {
            return (false, Vec::new());
        };
        if index < 1 || index as usize > w.items.len() + 1 {
            return (false, Vec::new());
        }
        w.items.insert(index as usize - 1, item.to_string());
        if w.selection >= index {
            w.selection += 1;
        }
        (true, self.items_changed(id))
    }

    /// `listdelete`: 1 on success. A deleted selection is cleared; a later one moves up.
    pub fn list_delete(&mut self, id: Id, index: i32) -> (bool, Vec<Change>) {
        let Some(w) = self.list_mut(id) else {
            return (false, Vec::new());
        };
        if index < 1 || index as usize > w.items.len() {
            return (false, Vec::new());
        }
        w.items.remove(index as usize - 1);
        w.selection = match w.selection {
            s if s == index => 0,
            s if s > index => s - 1,
            s => s,
        };
        (true, self.items_changed(id))
    }

    pub fn list_clear(&mut self, id: Id) -> Vec<Change> {
        let Some(w) = self.list_mut(id) else {
            return Vec::new();
        };
        w.items.clear();
        w.selection = 0;
        self.items_changed(id)
    }

    pub fn list_count(&self, id: Id) -> i32 {
        self.get(id).map_or(0, |w| w.items.len() as i32)
    }

    /// `listget`: '' for a bad index.
    pub fn list_get(&self, id: Id, index: i32) -> String {
        let item = self
            .get(id)
            .and_then(|w| w.items.get(usize::try_from(index).ok()?.checked_sub(1)?));
        item.cloned().unwrap_or_default()
    }

    /// `listsearch`: index of the first item equal ignoring case (Delphi TStrings.IndexOf), or 0.
    pub fn list_search(&self, id: Id, item: &str) -> i32 {
        let found = self
            .get(id)
            .and_then(|w| w.items.iter().position(|i| i.eq_ignore_ascii_case(item)));
        found.map_or(0, |p| p as i32 + 1)
    }

    pub fn list_selection(&self, id: Id) -> i32 {
        self.get(id).map_or(0, |w| w.selection)
    }

    /// `listsetselection(id, index)`: out-of-range clears the selection.
    pub fn list_set_selection(&mut self, id: Id, index: i32) -> Vec<Change> {
        let Some(w) = self.list_mut(id) else {
            return Vec::new();
        };
        w.selection = if index >= 1 && index as usize <= w.items.len() {
            index
        } else {
            0
        };
        vec![Change::Selection {
            id,
            index: w.selection,
        }]
    }

    /// `loadfromfile` for lists and memos: replaces the items with `lines`.
    pub fn set_items(&mut self, id: Id, lines: Vec<String>) -> (bool, Vec<Change>) {
        let Some(w) = self.list_mut(id) else {
            return (false, Vec::new());
        };
        w.items = lines;
        w.selection = 0;
        (true, self.items_changed(id))
    }
}

/// Reports from the front end about what the user did. They change the model only, so
/// they return no changes.
impl Gui {
    /// The user typed into an edit, memo or combo.
    pub fn user_text(&mut self, id: Id, text: &str) {
        if let Some(w) = self.widgets.get_mut(&id) {
            if w.kind == Kind::Memo {
                w.items = text.lines().map(str::to_string).collect();
            }
            w.text = text.to_string();
        }
    }

    /// The user toggled a check box or picked a radio button.
    pub fn user_checked(&mut self, id: Id, checked: bool) {
        let _ = self.set_attr(id, attr::CHECKED, i32::from(checked));
    }

    /// The user highlighted a list item (0 for none).
    pub fn user_selected(&mut self, id: Id, index: i32) {
        let _ = self.list_set_selection(id, index);
    }
}

/// Drawing on image gadgets (type 14).
impl Gui {
    fn image_mut(&mut self, id: Id) -> Option<&mut Widget> {
        self.widgets.get_mut(&id).filter(|w| w.kind == Kind::Image)
    }

    fn draw(&mut self, id: Id, f: impl FnOnce(&mut Widget) -> Draw) -> Vec<Change> {
        self.image_mut(id)
            .map(|w| vec![Change::Draw { id, op: f(w) }])
            .unwrap_or_default()
    }

    pub fn set_pen(&mut self, id: Id, pen: Pen) {
        if let Some(w) = self.image_mut(id) {
            w.pen = pen;
        }
    }

    pub fn set_brush(&mut self, id: Id, brush: Brush) {
        if let Some(w) = self.image_mut(id) {
            w.brush = brush;
        }
    }

    pub fn move_to(&mut self, id: Id, at: (i32, i32)) {
        if let Some(w) = self.image_mut(id) {
            w.pen_pos = at;
        }
    }

    pub fn line_to(&mut self, id: Id, to: (i32, i32)) -> Vec<Change> {
        self.draw(id, |w| {
            let from = std::mem::replace(&mut w.pen_pos, to);
            Draw::Line {
                from,
                to,
                pen: w.pen,
            }
        })
    }

    /// `line(image, x1, y1, x2, y2)`: leaves the pen at the end point (Windows LineTo).
    pub fn line(&mut self, id: Id, from: (i32, i32), to: (i32, i32)) -> Vec<Change> {
        self.draw(id, |w| {
            w.pen_pos = to;
            Draw::Line {
                from,
                to,
                pen: w.pen,
            }
        })
    }

    pub fn rectangle(&mut self, id: Id, from: (i32, i32), to: (i32, i32)) -> Vec<Change> {
        self.draw(id, |w| Draw::Rectangle {
            from,
            to,
            pen: w.pen,
            brush: w.brush,
        })
    }

    pub fn text_out(&mut self, id: Id, at: (i32, i32), align: i32, text: &str) -> Vec<Change> {
        self.draw(id, |_| Draw::Text {
            at,
            align,
            text: text.to_string(),
        })
    }

    /// `loadfromfile` on an image: the front end loads the picture.
    pub fn load_image(&mut self, id: Id, path: &str) -> (bool, Vec<Change>) {
        match self.image_mut(id) {
            Some(_) => (
                true,
                vec![Change::LoadImage {
                    id,
                    path: path.to_string(),
                }],
            ),
            None => (false, Vec::new()),
        }
    }

    /// `navigateweb(browser, url)`.
    pub fn navigate(&mut self, id: Id, url: &str) -> Vec<Change> {
        match self.get(id) {
            Some(w) if w.kind == Kind::Browser => vec![Change::Navigate {
                id,
                url: url.to_string(),
            }],
            _ => Vec::new(),
        }
    }
}

/// `rgb(r, g, b)`: a Windows COLORREF (red in the low byte).
pub fn rgb(r: i32, g: i32, b: i32) -> i32 {
    (r & 255) | (g & 255) << 8 | (b & 255) << 16
}
