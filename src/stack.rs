//! Keeps deeply nested scripts from overflowing the thread's stack, which would end the whole
//! program: the parser and the interpreter both recurse, and a script may nest without end (a
//! procedure that calls itself).
//!
//! What's counted is stack actually used, not calls, since a level takes much more in a debug
//! build. Scripts started from a script (`/runscript` from `command`) share the outermost one's
//! allowance.

use std::cell::Cell;

/// Stack a parse or run may use, in bytes. The smallest stack a host is likely to have is
/// 512 KB (a macOS dispatch queue's); this leaves room in it for the host's own calls.
/// Debug builds take several times the stack for each level, so they get more, and need a
/// thread with more: 2 MB, as Rust gives by default.
const ALLOWANCE: usize = if cfg!(debug_assertions) { 1200 } else { 320 } * 1024;

thread_local! {
    /// Where in the stack the outermost parse or run on this thread started.
    static START: Cell<Option<usize>> = const { Cell::new(None) };
}

/// Marks where the outermost parse or run started, until dropped.
pub(crate) struct Mark {
    outermost: bool,
}

impl Mark {
    pub(crate) fn here() -> Self {
        let outermost = START.get().is_none();
        if outermost {
            START.set(Some(position()));
        }
        Self { outermost }
    }
}

impl Drop for Mark {
    fn drop(&mut self) {
        if self.outermost {
            START.set(None);
        }
    }
}

/// Whether the allowance is used up.
pub(crate) fn exhausted() -> bool {
    START
        .get()
        .is_some_and(|start| start.abs_diff(position()) > ALLOWANCE)
}

/// About where the stack is now: the address of a local variable.
#[inline(never)]
fn position() -> usize {
    let local = 0u8;
    std::hint::black_box(&raw const local) as usize
}
