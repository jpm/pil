//! The pure GUI model (reference: CreateWindow … TextOut).

use pil::gui::{Brush, Change, Draw, Gui, Kind, Pen, Rect, attr, rgb};

fn rect(left: i32, top: i32, width: i32, height: i32) -> Rect {
    Rect {
        left,
        top,
        width,
        height,
    }
}

fn window_with(kind: i32) -> (Gui, i32, i32) {
    let mut gui = Gui::new();
    let (win, _) = gui.create_window("Test", rect(10, 20, 300, 200), false);
    let (g, _) = gui.create_gadget(win, kind, rect(0, 0, 50, 20));
    (gui, win, g)
}

#[test]
fn windows_start_hidden_and_gadgets_visible() {
    let mut gui = Gui::new();
    let (win, changes) = gui.create_window("Hello", rect(1, 2, 3, 4), false);
    assert_eq!(win, 1);
    assert_eq!(
        changes,
        [Change::Created {
            id: 1,
            parent: None,
            kind: Kind::Window,
            rect: rect(1, 2, 3, 4),
            text: "Hello".into()
        }]
    );
    assert_eq!(gui.attr(win, attr::VISIBLE), 0);
    let (button, _) = gui.create_gadget(win, 4, rect(0, 0, 10, 10));
    assert_eq!((button, gui.get(button).unwrap().kind), (2, Kind::Button));
    assert_eq!(gui.attr(button, attr::VISIBLE), 1);
    assert_eq!(gui.attr(button, attr::ENABLED), 1);
    assert_eq!(gui.create_window("Auto", rect(0, 0, 1, 1), true).0, 3);
    assert_eq!(gui.attr(3, attr::VISIBLE), 1);
}

#[test]
fn gadgets_need_an_existing_parent() {
    let mut gui = Gui::new();
    assert_eq!(gui.create_gadget(99, 4, rect(0, 0, 1, 1)), (0, vec![]));
}

#[test]
fn destroying_a_window_destroys_its_gadgets() {
    let (mut gui, win, panel) = window_with(10);
    let (inner, _) = gui.create_gadget(panel, 4, rect(0, 0, 1, 1));
    assert_eq!(
        gui.destroy(win),
        [
            Change::Destroyed { id: inner },
            Change::Destroyed { id: panel },
            Change::Destroyed { id: win }
        ]
    );
    assert_eq!(gui.get(panel), None);
    assert_eq!(gui.text(inner), "");
}

#[test]
fn text_and_attributes() {
    let (mut gui, _, edit) = window_with(2);
    assert_eq!(
        gui.set_text(edit, "hi"),
        [Change::Text {
            id: edit,
            text: "hi".into()
        }]
    );
    assert_eq!(gui.text(edit), "hi");
    gui.user_text(edit, "typed");
    assert_eq!(gui.text(edit), "typed");
    assert_eq!(
        gui.set_attr(edit, attr::COLOR, rgb(255, 0, 0)),
        [Change::Attr {
            id: edit,
            attr: 1,
            value: 255
        }]
    );
    assert_eq!(gui.attr(edit, attr::COLOR), 255);
    assert_eq!(gui.attr(edit, attr::CHECKED), 0);
    assert_eq!(gui.set_text(999, "x"), []);
}

#[test]
fn checking_a_radio_button_unchecks_its_siblings() {
    let (mut gui, win, a) = window_with(6);
    let (b, _) = gui.create_gadget(win, 6, rect(0, 0, 1, 1));
    gui.set_attr(a, attr::CHECKED, 1);
    let changes = gui.set_attr(b, attr::CHECKED, 1);
    assert_eq!(
        changes[1],
        Change::Attr {
            id: a,
            attr: attr::CHECKED,
            value: 0
        }
    );
    assert_eq!((gui.attr(a, 8), gui.attr(b, 8)), (0, 1));
    gui.user_checked(a, true);
    assert_eq!((gui.attr(a, 8), gui.attr(b, 8)), (1, 0));
}

#[test]
fn memo_text_is_its_lines() {
    let (mut gui, _, memo) = window_with(3);
    gui.set_text(memo, "one\r\ntwo");
    assert_eq!(gui.list_count(memo), 2);
    gui.list_append(memo, "three");
    assert_eq!(gui.text(memo), "one\r\ntwo\r\nthree");
}

#[test]
fn list_operations_are_one_based() {
    let (mut gui, _, list) = window_with(7);
    assert_eq!(gui.list_append(list, "a").0, 1);
    assert_eq!(gui.list_append(list, "c").0, 2);
    assert!(gui.list_insert(list, 2, "b").0);
    assert!(!gui.list_insert(list, 9, "x").0);
    assert_eq!(
        (
            gui.list_count(list),
            gui.list_get(list, 2),
            gui.list_get(list, 0),
            gui.list_get(list, 4)
        ),
        (3, "b".into(), "".into(), "".into())
    );
    assert_eq!(
        (gui.list_search(list, "C"), gui.list_search(list, "zz")),
        (3, 0)
    );
    gui.user_selected(list, 3);
    assert!(gui.list_delete(list, 1).0);
    assert_eq!(gui.list_selection(list), 2);
    assert!(!gui.list_delete(list, 5).0);
    assert_eq!(
        gui.list_clear(list),
        [Change::Items {
            id: list,
            items: vec![]
        }]
    );
    assert_eq!(gui.list_selection(list), 0);
}

#[test]
fn inserting_before_the_chosen_item_keeps_it_chosen() {
    let (mut gui, _, list) = window_with(7);
    gui.list_append(list, "a");
    gui.list_append(list, "b");
    gui.user_selected(list, 1);
    gui.list_insert(list, 2, "after");
    assert_eq!(gui.get(list).unwrap().selection, 1);
    gui.list_insert(list, 1, "before");
    assert_eq!(gui.get(list).unwrap().selection, 2);
}

#[test]
fn lists_ignore_non_list_gadgets() {
    let (mut gui, _, button) = window_with(4);
    assert_eq!(gui.list_append(button, "x"), (0, vec![]));
}

#[test]
fn drawing_uses_the_current_pen_and_brush() {
    let (mut gui, _, image) = window_with(14);
    let pen = Pen {
        style: 0,
        color: rgb(0, 0, 255),
        mode: 4,
    };
    gui.set_pen(image, pen);
    gui.set_brush(image, Brush { style: 1, color: 0 });
    gui.move_to(image, (1, 2));
    assert_eq!(
        gui.line_to(image, (3, 4)),
        [Change::Draw {
            id: image,
            op: Draw::Line {
                from: (1, 2),
                to: (3, 4),
                pen
            }
        }]
    );
    assert_eq!(
        gui.line_to(image, (5, 6))[0],
        Change::Draw {
            id: image,
            op: Draw::Line {
                from: (3, 4),
                to: (5, 6),
                pen
            }
        }
    );
    assert_eq!(
        gui.rectangle(image, (0, 0), (9, 9)),
        [Change::Draw {
            id: image,
            op: Draw::Rectangle {
                from: (0, 0),
                to: (9, 9),
                pen,
                brush: Brush { style: 1, color: 0 }
            }
        }]
    );
    assert_eq!(gui.text_out(image, (1, 1), 0, "hi").len(), 1);
}

#[test]
fn rgb_is_a_colorref() {
    assert_eq!(rgb(255, 0, 0), 255);
    assert_eq!(rgb(0, 0, 255), 16_711_680);
    assert_eq!(rgb(255, 255, 255), 16_777_215);
}

#[test]
fn event_handlers_are_commands() {
    let (mut gui, win, button) = window_with(4);
    gui.set_event(button, 1, "/runscript [x] clicked");
    gui.set_event(win, 1, "/runscript [x] closed");
    assert_eq!(
        gui.handler(button, 1).as_deref(),
        Some("/runscript [x] clicked")
    );
    assert_eq!(
        gui.handler(win, 1).as_deref(),
        Some("/runscript [x] closed")
    );
    assert_eq!(gui.handler(button, 2), None);
}

#[test]
fn browsers_navigate() {
    let (mut gui, _, browser) = window_with(18);
    assert_eq!(
        gui.navigate(browser, "http://x"),
        [Change::Navigate {
            id: browser,
            url: "http://x".into()
        }]
    );
}
