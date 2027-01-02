//! The host interface: every effect a PIL script can have on the outside world.
//!
//! The interpreter never touches IRC, files, the clock, randomness or the GUI directly; it asks
//! the host. The app implements this trait; tests use `testing::FakeHost`, which records every
//! effect and returns scripted answers, so the interpreter stays deterministic and testable.
//! Methods beyond the core have defaults so hosts and fakes only implement what they need.

use crate::gui::{Change, Gui};
use crate::value::Value;

/// One nickname in a channel's names list, as the host's nick list shows it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Member {
    pub nick: String,
    pub op: bool,
    pub voice: bool,
    /// Highlighted in the names list (for `snickcount`/`snicklist`).
    pub selected: bool,
}

impl Member {
    pub fn new(nick: &str) -> Self {
        Self {
            nick: nick.to_string(),
            ..Self::default()
        }
    }
}

/// One directory entry, as `dir` lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirEntry {
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
    /// Last modified, in Unix seconds.
    pub modified: i64,
}

pub trait Host {
    /// `command(...)`: run a PIRCH command line (e.g. `/msg #chan hi`).
    fn command(&mut self, line: &str);

    /// `command(...)` from a running script, lending it the script's variables. If the line
    /// runs the same script again, that run must use (and may change) `state`, as PIRCH's
    /// single compiled image did; the caller continues with what is returned.
    fn command_sharing(
        &mut self,
        line: &str,
        state: crate::interp::ScriptState,
    ) -> crate::interp::ScriptState {
        self.command(line);
        state
    }

    /// `writeln(...)`: print text to the active window.
    fn writeln(&mut self, text: &str);

    /// A system global such as `$me`, `$date` or `$audience` (name lowercase, with `$`), or a
    /// user global made with /DEFINE. `None` if the host doesn't know it.
    fn global(&mut self, name: &str) -> Option<Value>;

    /// `breathe`: let the app process pending events (PIRCH: Application.ProcessMessages).
    fn breathe(&mut self) {}

    /// Debugging for the run that is starting: `None` (the default) runs without stopping.
    fn debug_setup(&mut self) -> Option<crate::debug::DebugSetup> {
        None
    }

    /// The script stopped at a breakpoint or step: show `pause` and say how to go on. Like
    /// `breathe`, the app keeps handling events while it waits.
    fn debug_pause(&mut self, _pause: &crate::debug::Pause) -> crate::debug::DebugReply {
        crate::debug::DebugCommand::Continue.into()
    }

    /// `random(range)`: a number in 0..range-1.
    fn random(&mut self, range: i32) -> i32;

    /// `unixtime`: seconds since 1970-01-01 UTC.
    fn unix_time(&mut self) -> i64;

    /// Seconds to add to UTC for local time at `unix` (for `unixtimetostr`/`strtounixtime`).
    fn utc_offset(&mut self, _unix: i64) -> i64 {
        0
    }

    /// The names list of `channel` in display order (empty if not on that channel).
    fn channel_members(&mut self, _channel: &str) -> Vec<Member> {
        Vec::new()
    }

    /// `userlevel(address, channel)`: the events user level matching `nick!ident@host`.
    fn user_level(&mut self, _address: &str, _channel: &str) -> String {
        String::new()
    }

    // ---- Files. Paths are the script's (Windows-style); mapping them is the host's job. ----

    /// A whole file's bytes, or `None` if it can't be read.
    fn read_file(&mut self, _path: &str) -> Option<Vec<u8>> {
        None
    }

    /// Replaces a file's contents (creating it). `false` on failure.
    fn write_file(&mut self, _path: &str, _bytes: &[u8]) -> bool {
        false
    }

    /// Deletes a file. `false` on failure.
    fn delete_file(&mut self, _path: &str) -> bool {
        false
    }

    /// A file's size in bytes, or `None` if it isn't there.
    fn file_size(&mut self, path: &str) -> Option<u64> {
        self.read_file(path).map(|b| b.len() as u64)
    }

    /// The entries of directory `path`, or `None` if it isn't one. For `/run` of batch files.
    fn list_dir(&mut self, _path: &str) -> Option<Vec<DirEntry>> {
        None
    }

    /// `whereis(file, root)`: the first match under `root`, or ''.
    fn find_file(&mut self, _name: &str, _root: &str) -> String {
        String::new()
    }

    /// Where `iniread`/`iniwrite` keep files given without a path (the \windows directory).
    fn windows_dir(&mut self) -> String {
        "C:\\WINDOWS".to_string()
    }

    // ---- Modal dialogs: block until the user answers. ----

    /// `messagebox(caption, message, flags)`: the button pressed (Windows IDOK = 1, …).
    fn message_box(&mut self, _caption: &str, _message: &str, _flags: i32) -> i32 {
        1
    }

    /// `inputquery`: the entered text, or `None` if cancelled.
    fn input_query(&mut self, _caption: &str, _prompt: &str, _initial: &str) -> Option<String> {
        None
    }

    /// `filequery`: the chosen file, or `None` if cancelled.
    fn file_query(
        &mut self,
        _title: &str,
        _dir: &str,
        _filter: &str,
        _initial: &str,
    ) -> Option<String> {
        None
    }

    // ---- GUI: the host owns the widget model (shared by all scripts) and renders changes. ----

    fn gui(&mut self) -> &mut Gui;

    /// The running script set the command for `event` on window or gadget `id` (`setevent`):
    /// for a host that has to know whose command it is when it runs.
    fn event_set(&mut self, _id: i32, _event: i32) {}

    /// Mirror these model changes in the native UI.
    fn render(&mut self, _changes: Vec<Change>) {}

    // ---- DDE (Windows only; other hosts can ignore it). ----

    fn dde_poke(&mut self, _service: &str, _topic: &str, _item: &str, _data: &str) {}

    fn dde_request(&mut self, _service: &str, _topic: &str, _item: &str) -> String {
        String::new()
    }
}

/// Test doubles.
pub mod testing {
    use super::{DirEntry, Host, Member};
    use crate::gui::{Change, Gui};
    use crate::value::Value;
    use std::collections::{HashMap, VecDeque};

    /// A host that records effects and answers from prepared data.
    #[derive(Debug, Default, Clone)]
    pub struct FakeHost {
        pub commands: Vec<String>,
        /// `setevent` calls, as (id, event).
        pub events_set: Vec<(i32, i32)>,
        pub output: Vec<String>,
        pub globals: HashMap<String, Value>,
        /// Values `random` returns, in order; then numbers from `seed` if set, else 0.
        pub random_values: VecDeque<i32>,
        /// State of a deterministic generator used once `random_values` runs out.
        pub seed: Option<u64>,
        pub time: i64,
        /// Local time offset from UTC, in seconds.
        pub utc_offset: i64,
        /// When the clocks change, and the offset from then on.
        pub clock_change: Option<(i64, i64)>,
        pub breaths: u32,
        /// Names lists by lowercase channel name.
        pub channels: HashMap<String, Vec<Member>>,
        /// User levels by lowercase `address channel`.
        pub user_levels: HashMap<String, String>,
        /// Files by lowercase path (Windows paths ignore case).
        pub files: HashMap<String, Vec<u8>>,
        /// Answers for `inputquery`/`filequery`, in order (then cancel).
        pub answers: VecDeque<Option<String>>,
        /// Results for `messagebox`, in order (then 1, IDOK).
        pub buttons: VecDeque<i32>,
        /// Every dialog and DDE call, as "kind|arg|arg…".
        pub dialogs: Vec<String>,
        pub gui: Gui,
        /// Every GUI change rendered, in order.
        pub rendered: Vec<Change>,
        /// Debugging for each run (none: no debugging).
        pub debug: Option<crate::debug::DebugSetup>,
        /// How to go on from each pause, in order (then Continue).
        pub debug_answers: VecDeque<crate::debug::DebugCommand>,
        /// Every pause, in order.
        pub pauses: Vec<crate::debug::Pause>,
    }

    impl FakeHost {
        pub fn new() -> Self {
            Self::default()
        }

        pub fn with_global(mut self, name: &str, value: impl Into<Value>) -> Self {
            self.globals.insert(name.to_ascii_lowercase(), value.into());
            self
        }

        pub fn with_file(mut self, path: &str, contents: &str) -> Self {
            self.files
                .insert(path.to_ascii_lowercase(), contents.as_bytes().to_vec());
            self
        }

        pub fn with_channel(mut self, name: &str, members: Vec<Member>) -> Self {
            self.channels.insert(name.to_ascii_lowercase(), members);
            self
        }
    }

    impl Host for FakeHost {
        fn command(&mut self, line: &str) {
            self.commands.push(line.to_string());
        }
        fn event_set(&mut self, id: i32, event: i32) {
            self.events_set.push((id, event));
        }
        fn debug_setup(&mut self) -> Option<crate::debug::DebugSetup> {
            self.debug.clone()
        }
        fn debug_pause(&mut self, pause: &crate::debug::Pause) -> crate::debug::DebugReply {
            self.pauses.push(pause.clone());
            self.debug_answers
                .pop_front()
                .unwrap_or(crate::debug::DebugCommand::Continue)
                .into()
        }
        fn writeln(&mut self, text: &str) {
            self.output.push(text.to_string());
        }
        fn global(&mut self, name: &str) -> Option<Value> {
            self.globals.get(name).cloned()
        }
        fn breathe(&mut self) {
            self.breaths += 1;
        }
        fn random(&mut self, range: i32) -> i32 {
            if let Some(v) = self.random_values.pop_front() {
                return v;
            }
            match &mut self.seed {
                Some(seed) => {
                    // 64-bit LCG (Knuth's MMIX constants); high bits are the best.
                    *seed = seed
                        .wrapping_mul(6_364_136_223_846_793_005)
                        .wrapping_add(1_442_695_040_888_963_407);
                    ((*seed >> 33) % range.max(1) as u64) as i32
                }
                None => 0,
            }
        }
        fn unix_time(&mut self) -> i64 {
            self.time
        }
        fn utc_offset(&mut self, unix: i64) -> i64 {
            match self.clock_change {
                Some((at, offset)) if unix >= at => offset,
                _ => self.utc_offset,
            }
        }
        fn channel_members(&mut self, channel: &str) -> Vec<Member> {
            self.channels
                .get(&channel.to_ascii_lowercase())
                .cloned()
                .unwrap_or_default()
        }
        fn user_level(&mut self, address: &str, channel: &str) -> String {
            self.user_levels
                .get(&format!("{address} {channel}").to_ascii_lowercase())
                .cloned()
                .unwrap_or_default()
        }
        fn read_file(&mut self, path: &str) -> Option<Vec<u8>> {
            self.files.get(&path.to_ascii_lowercase()).cloned()
        }
        fn write_file(&mut self, path: &str, bytes: &[u8]) -> bool {
            self.files.insert(path.to_ascii_lowercase(), bytes.to_vec());
            true
        }
        fn delete_file(&mut self, path: &str) -> bool {
            self.files.remove(&path.to_ascii_lowercase()).is_some()
        }
        /// Directories are implied by the paths in `files` (keys are lowercase).
        fn list_dir(&mut self, path: &str) -> Option<Vec<DirEntry>> {
            let dir = format!("{}\\", path.trim_end_matches('\\').to_ascii_lowercase());
            let mut entries: Vec<DirEntry> = Vec::new();
            for (p, bytes) in &self.files {
                let Some(rest) = p.strip_prefix(&dir) else {
                    continue;
                };
                let (name, is_dir) = match rest.split_once('\\') {
                    Some((d, _)) => (d, true),
                    None => (rest, false),
                };
                if !entries.iter().any(|e| e.name == name) {
                    entries.push(DirEntry {
                        name: name.to_string(),
                        is_dir,
                        size: if is_dir { 0 } else { bytes.len() as u64 },
                        modified: self.time,
                    });
                }
            }
            entries.sort_by(|a, b| a.name.cmp(&b.name));
            (!entries.is_empty()).then_some(entries)
        }
        fn find_file(&mut self, name: &str, root: &str) -> String {
            let (name, root) = (name.to_ascii_lowercase(), root.to_ascii_lowercase());
            let mut hits: Vec<&String> = self
                .files
                .keys()
                .filter(|p| p.starts_with(&root) && p.rsplit('\\').next() == Some(name.as_str()))
                .collect();
            hits.sort();
            hits.first().map(|p| p.to_string()).unwrap_or_default()
        }
        fn message_box(&mut self, caption: &str, message: &str, flags: i32) -> i32 {
            self.dialogs
                .push(format!("messagebox|{caption}|{message}|{flags}"));
            self.buttons.pop_front().unwrap_or(1)
        }
        fn input_query(&mut self, caption: &str, prompt: &str, initial: &str) -> Option<String> {
            self.dialogs
                .push(format!("inputquery|{caption}|{prompt}|{initial}"));
            self.answers.pop_front().flatten()
        }
        fn file_query(
            &mut self,
            title: &str,
            dir: &str,
            filter: &str,
            initial: &str,
        ) -> Option<String> {
            self.dialogs
                .push(format!("filequery|{title}|{dir}|{filter}|{initial}"));
            self.answers.pop_front().flatten()
        }
        fn gui(&mut self) -> &mut Gui {
            &mut self.gui
        }
        fn render(&mut self, changes: Vec<Change>) {
            self.rendered.extend(changes);
        }
        fn dde_poke(&mut self, service: &str, topic: &str, item: &str, data: &str) {
            self.dialogs
                .push(format!("ddepoke|{service}|{topic}|{item}|{data}"));
        }
        fn dde_request(&mut self, service: &str, topic: &str, item: &str) -> String {
            self.dialogs
                .push(format!("dderequest|{service}|{topic}|{item}"));
            String::new()
        }
    }
}

impl From<i32> for Value {
    fn from(n: i32) -> Self {
        Value::Number(n)
    }
}

impl From<&str> for Value {
    fn from(s: &str) -> Self {
        Value::Text(s.to_string())
    }
}
