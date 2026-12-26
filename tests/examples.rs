//! The scripts in examples/, run against a fake host.
//!
//! `PIL_ARCHIVE=<checkout of github.com/jpm/pil-script-archive> cargo test --test examples` runs
//! every archived script too.
//!
//! `PIL_SCRIPTS=<folder> cargo test --test examples` also parses and runs every .pil file in a
//! folder of your own, and prints the ones that don't work.

use pil::host::testing::FakeHost;
use pil::interp::{Limits, ScriptState, run};
use std::path::{Path, PathBuf};

fn script(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("examples")
        .join(name);
    pil::decode_windows_1252(&std::fs::read(path).unwrap())
}

fn host() -> FakeHost {
    let mut host = FakeHost::new()
        .with_global("$me", "joe")
        .with_global("$channel", "#pil")
        .with_global("$activewin", "#pil")
        .with_global("$pirchpath", "c:\\pirch98\\");
    host.time = 889_279_509;
    host.seed = Some(1998);
    host
}

fn runs(source: &str, state: &mut ScriptState, params: &str, host: &mut FakeHost) {
    let program = pil::parse(source).expect("parses");
    run(&program, state, params, host, Limits::default()).expect("runs");
}

#[test]
fn hello_greets() {
    let mut host = host();
    runs(
        &script("hello.pil"),
        &mut ScriptState::default(),
        "joe",
        &mut host,
    );
    assert_eq!(host.output, ["Hello, joe!"]);
    assert_eq!(host.commands, ["/msg #pil hi joe"]);
}

#[test]
fn dice_adds_up() {
    let mut host = host();
    host.random_values = [0, 5].into();
    runs(
        &script("dice.pil"),
        &mut ScriptState::default(),
        "2",
        &mut host,
    );
    assert_eq!(host.output, ["1 #", "6 ######", "Total: 7"]);
}

#[test]
fn an_include_brings_in_its_routines() {
    let source = pil::expand_includes(&script("include.pil"), &|name| {
        name.eq_ignore_ascii_case("[mathlib]")
            .then(|| script("mathlib.pil"))
    })
    .expect("finds the library");
    let mut host = host();
    runs(&source, &mut ScriptState::default(), "5 6", &mut host);
    assert_eq!(host.output, ["5 + 6 = 11"]);
}

#[test]
fn greetings_opens_a_window_adds_and_says_one() {
    let source = script("greetings.pil");
    let mut host = host();
    let mut state = ScriptState::default();
    runs(&source, &mut state, "open", &mut host);
    let id = |name: &str| match state.get(name) {
        Some(pil::Value::Number(id)) => *id,
        other => panic!("no {name}: {other:?}"),
    };
    let (window, entry) = (id("window"), id("entry"));
    assert_eq!(host.gui.text(window), "Greetings");

    host.gui.set_text(entry, "Good evening");
    runs(&source, &mut state, "add", &mut host);
    assert_eq!(host.gui.text(entry), "");
    assert!(host.files.contains_key("c:\\pirch98\\greetings.ini"));

    runs(&source, &mut state, "say joe", &mut host);
    assert_eq!(host.commands, ["/msg #pil Good evening, joe!"]);
}

fn collect(dir: &Path, out: &mut Vec<PathBuf>) {
    for p in std::fs::read_dir(dir).unwrap().flatten().map(|e| e.path()) {
        if p.is_dir() {
            collect(&p, out);
        } else if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("pil")) {
            out.push(p);
        }
    }
}

/// Every script in a folder that doesn't parse or run, with its error, and how many there are in all.
fn failures(folder: &Path) -> (Vec<(PathBuf, String)>, usize) {
    let mut files = Vec::new();
    collect(folder, &mut files);
    files.sort();
    let total = files.len();
    let failures = files
        .into_iter()
        .filter_map(|path| {
            let source = pil::decode_windows_1252(&std::fs::read(&path).unwrap());
            let error = match pil::parse(&source) {
                Err(e) => e.to_string(),
                Ok(program) => run(
                    &program,
                    &mut ScriptState::default(),
                    "joe #pil hello world",
                    &mut host(),
                    Limits {
                        max_steps: 20_000_000,
                    },
                )
                .err()?
                .to_string(),
            };
            Some((path, error))
        })
        .collect();
    (failures, total)
}

/// Archived files that were already damaged or incomplete when they were found.
const DAMAGED: [&str; 16] = [
    "142PILS/REPCAPS.PIL",
    "142PILS/WARCARDS.PIL",
    "142PILS/counter.pil",
    "BaronSengir15/repcaps.pil",
    "Rokbot1/RANDOM2.PIL",
    "colour/COLOUR.PIL",
    "gui8ball/8ballgui.pil",
    "mad97/COUNT.PIL",
    "nick/nick.pil",
    "paragon/awaywin.pil",
    "phreak30/SDC.PIL",
    "player/player.pil",
    "rogueping/pingtime.pil",
    "snd2all/snd2all.pil",
    "track/track.pil",
    "watch/watch.pil",
];

#[test]
fn the_archive_runs() {
    let Ok(archive) = std::env::var("PIL_ARCHIVE") else {
        return;
    };
    let folder = Path::new(&archive).join("scripts");
    let (failures, total) = failures(&folder);
    assert_eq!(total, 684);
    let failed: Vec<PathBuf> = failures
        .iter()
        .map(|(path, _)| path.strip_prefix(&folder).unwrap().to_path_buf())
        .collect();
    assert_eq!(failed, DAMAGED.map(PathBuf::from), "{failures:#?}");
}

#[test]
fn your_own_scripts_run() {
    let Ok(folder) = std::env::var("PIL_SCRIPTS") else {
        return;
    };
    let (failures, total) = failures(Path::new(&folder));
    assert!(
        failures.is_empty(),
        "{} of {total} scripts don't work:\n{}",
        failures.len(),
        failures
            .iter()
            .map(|(path, error)| format!("{}:{error}", path.display()))
            .collect::<Vec<_>>()
            .join("\n")
    );
}
