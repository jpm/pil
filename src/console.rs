//! A host for the command line: text and commands are printed, dialogs are asked in the
//! terminal, and files are kept in memory or under one folder.

use pil::Value;
use pil::gui::{Change, Gui, Id, Kind};
use pil::host::Host;
use std::collections::HashMap;
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub struct Console {
    globals: HashMap<String, String>,
    /// Where files are kept; `None` keeps them in `memory`.
    folder: Option<PathBuf>,
    memory: HashMap<String, Vec<u8>>,
    seed: u64,
    gui: Gui,
    /// Every window and control made, in order (some may be gone).
    made: Vec<Id>,
}

impl Console {
    pub fn new(folder: Option<PathBuf>, globals: Vec<(String, String)>) -> Self {
        let defaults = [
            ("$me", "you"),
            ("$channel", "#pil"),
            ("$audience", "#pil"),
            ("$activewin", "#pil"),
            ("$pirchpath", "c:\\pirch98\\"),
        ];
        let globals = defaults
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .into_iter()
            .chain(
                globals
                    .into_iter()
                    .map(|(k, v)| (k.to_ascii_lowercase(), v)),
            )
            .collect();
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        Self {
            globals,
            folder,
            memory: HashMap::new(),
            seed: now.as_nanos() as u64,
            gui: Gui::new(),
            made: Vec::new(),
        }
    }

    /// The windows still open, as an outline.
    pub fn print_windows(&self) {
        for &id in &self.made {
            let Some(widget) = self.gui.get(id) else {
                continue;
            };
            let mut depth = 0;
            let mut parent = widget.parent;
            while let Some(p) = parent {
                depth += 1;
                parent = self.gui.get(p).and_then(|w| w.parent);
            }
            let kind = match widget.kind {
                Kind::Window => "Window".to_string(),
                k => format!("{k:?}"),
            };
            let text = self.gui.text(id);
            let runs = widget
                .events
                .get(&1)
                .map(|c| format!(" -> {c}"))
                .unwrap_or_default();
            println!(
                "{}[{kind}] {}{}",
                "  ".repeat(depth),
                visible(text.trim()),
                visible(&runs)
            );
        }
    }
}

/// Control characters (IRC's color and bold codes, terminal escapes) as `^C`, so a script can't
/// change the terminal.
fn visible(text: &str) -> String {
    text.chars()
        .flat_map(|c| match c {
            '\t' | '\n' => vec![c],
            '\r' => vec![],
            c if (c as u32) < 32 => vec!['^', char::from(c as u8 + 64)],
            c if c.is_control() => vec!['?'],
            c => vec![c],
        })
        .collect()
}

/// Where a script's Windows path is kept under `folder`: `c:\a\b.ini` is `c/a/b.ini`, in lower
/// case as Windows ignores it. `None` for a path that would lead out of the folder.
fn place(folder: &Path, path: &str) -> Option<PathBuf> {
    let mut out = folder.to_owned();
    let mut parts = 0;
    for part in path.to_lowercase().split(['\\', '/']) {
        let part = part.strip_suffix(':').unwrap_or(part);
        match part {
            "" | "." => continue,
            ".." => return None,
            p if p.contains([':', '\0']) => return None,
            p => out.push(p),
        }
        parts += 1;
    }
    (parts > 0).then_some(out)
}

fn ask(prompt: &str) -> Option<String> {
    print!("{prompt}");
    std::io::stdout().flush().ok()?;
    let mut line = String::new();
    match std::io::stdin().lock().read_line(&mut line) {
        Ok(n) if n > 0 => Some(line.trim_end_matches(['\r', '\n']).to_string()),
        _ => None,
    }
}

impl Host for Console {
    fn command(&mut self, line: &str) {
        println!("> {}", visible(line));
    }

    fn writeln(&mut self, text: &str) {
        println!("{}", visible(text));
    }

    fn global(&mut self, name: &str) -> Option<Value> {
        self.globals.get(name).map(|v| Value::Text(v.clone()))
    }

    fn random(&mut self, range: i32) -> i32 {
        // Knuth's MMIX generator; its high bits are the best.
        self.seed = self
            .seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((self.seed >> 33) % range.max(1) as u64) as i32
    }

    fn unix_time(&mut self) -> i64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() as i64)
    }

    fn read_file(&mut self, path: &str) -> Option<Vec<u8>> {
        match &self.folder {
            Some(folder) => std::fs::read(place(folder, path)?).ok(),
            None => self.memory.get(&path.to_lowercase()).cloned(),
        }
    }

    fn write_file(&mut self, path: &str, bytes: &[u8]) -> bool {
        match &self.folder {
            Some(folder) => place(folder, path).is_some_and(|p| {
                p.parent()
                    .is_some_and(|dir| std::fs::create_dir_all(dir).is_ok())
                    && std::fs::write(p, bytes).is_ok()
            }),
            None => {
                self.memory.insert(path.to_lowercase(), bytes.to_vec());
                true
            }
        }
    }

    fn delete_file(&mut self, path: &str) -> bool {
        match &self.folder {
            Some(folder) => place(folder, path).is_some_and(|p| std::fs::remove_file(p).is_ok()),
            None => self.memory.remove(&path.to_lowercase()).is_some(),
        }
    }

    fn message_box(&mut self, caption: &str, message: &str, _flags: i32) -> i32 {
        println!("[{}] {}", visible(caption), visible(message));
        1
    }

    fn input_query(&mut self, caption: &str, prompt: &str, initial: &str) -> Option<String> {
        let answer = ask(&format!(
            "[{}] {} [{}] ",
            visible(caption),
            visible(prompt),
            visible(initial)
        ))?;
        Some(if answer.is_empty() {
            initial.to_string()
        } else {
            answer
        })
    }

    fn gui(&mut self) -> &mut Gui {
        &mut self.gui
    }

    fn render(&mut self, changes: Vec<Change>) {
        self.made.extend(changes.iter().filter_map(|c| match c {
            Change::Created { id, .. } => Some(*id),
            _ => None,
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_paths_stay_in_the_folder() {
        let at = |p| place(Path::new("/files"), p);
        assert_eq!(
            at("C:\\PIRCH98\\Op.INI"),
            Some("/files/c/pirch98/op.ini".into())
        );
        assert_eq!(at("notes.txt"), Some("/files/notes.txt".into()));
        assert_eq!(at("/etc/passwd"), Some("/files/etc/passwd".into()));
        assert_eq!(at("c:\\..\\..\\secret"), None);
        assert_eq!(at("..:\\secret"), None);
        assert_eq!(at("a:b"), None);
        assert_eq!(at(""), None);
    }

    #[test]
    fn control_codes_are_shown_not_sent() {
        assert_eq!(visible("\u{3}4red\u{1b}[2J\r"), "^C4red^[[2J");
    }
}
