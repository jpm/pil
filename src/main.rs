//! `pil`: checks and runs PIL scripts from the command line. See `USAGE`.

mod console;

use console::Console;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const USAGE: &str = "\
Runs scripts written in PIL, the language of the PIRCH IRC client.

Usage:
  pil run [options] <script.pil> [parameters...]
  pil check <script.pil>...      say whether each script parses
  pil tree <script.pil>          print a script's syntax tree

Options for run:
  --files <folder>    where the script's files are kept: c:\\pirch98\\x.ini is
                      <folder>/c/pirch98/x.ini. Without it, files live in memory
                      and are gone when the script ends
  --set <name=value>  gives a global a value, e.g. --set '$me=joe'

Commands the script sends to PIRCH are printed, not carried out. An include,
{$I [NAME]}, reads NAME.pil from the script's folder.";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let result = match words.as_slice() {
        ["run", rest @ ..] => run(rest),
        ["check", files @ ..] if !files.is_empty() => check(files),
        ["tree", file] => tree(file),
        ["help" | "--help" | "-h"] => {
            println!("{USAGE}");
            Ok(())
        }
        ["--version" | "-V"] => {
            println!("pil {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        _ => Err(USAGE.to_string()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

/// A script's text with its includes, or what's wrong with it.
fn load(path: &str) -> Result<String, String> {
    let source = read(Path::new(path)).map_err(|e| format!("{path}: {e}"))?;
    let folder = Path::new(path).parent().unwrap_or(Path::new("")).to_owned();
    pil::expand_includes(&source, &|name| module(&folder, name)).map_err(|e| format!("{path}:{e}"))
}

fn read(path: &Path) -> std::io::Result<String> {
    std::fs::read(path).map(|bytes| pil::decode_windows_1252(&bytes))
}

/// The included module `[NAME]`: NAME.pil in `folder`, ignoring case.
fn module(folder: &Path, name: &str) -> Option<String> {
    let wanted = format!("{}.pil", name.trim_matches(['[', ']']));
    let folder = if folder.as_os_str().is_empty() {
        Path::new(".")
    } else {
        folder
    };
    std::fs::read_dir(folder)
        .ok()?
        .flatten()
        .find(|e| {
            e.file_name()
                .to_string_lossy()
                .eq_ignore_ascii_case(&wanted)
        })
        .and_then(|e| read(&e.path()).ok())
}

fn parse(path: &str) -> Result<pil::ast::Program, String> {
    pil::parse(&load(path)?).map_err(|e| format!("{path}:{e}"))
}

fn check(files: &[&str]) -> Result<(), String> {
    let mut failed = 0;
    for file in files {
        match parse(file) {
            Ok(_) => println!("{file}: OK"),
            Err(e) => {
                println!("{e}");
                failed += 1;
            }
        }
    }
    match failed {
        0 => Ok(()),
        n => Err(format!("{n} of {} scripts don't parse", files.len())),
    }
}

fn tree(file: &str) -> Result<(), String> {
    println!("{}", pil::sexpr::program(&parse(file)?));
    Ok(())
}

fn run(args: &[&str]) -> Result<(), String> {
    let mut files: Option<PathBuf> = None;
    let mut globals: Vec<(String, String)> = Vec::new();
    let mut rest = args;
    let (script, params) = loop {
        match rest {
            ["--files", folder, more @ ..] => {
                files = Some(PathBuf::from(folder));
                rest = more;
            }
            ["--set", pair, more @ ..] => {
                let (name, value) = pair
                    .split_once('=')
                    .ok_or_else(|| format!("--set needs name=value, not {pair}"))?;
                globals.push((name.to_string(), value.to_string()));
                rest = more;
            }
            [option, ..] if option.starts_with("--") => {
                return Err(format!("Unknown option {option}\n\n{USAGE}"));
            }
            [script, params @ ..] => break (*script, params.join(" ")),
            [] => return Err(USAGE.to_string()),
        }
    };
    let program = parse(script)?;
    let mut host = Console::new(files, globals);
    let result = pil::interp::run(
        &program,
        &mut pil::interp::ScriptState::default(),
        &params,
        &mut host,
        pil::interp::Limits::default(),
    );
    host.print_windows();
    result.map(|_| ()).map_err(|e| format!("{script}:{e}"))
}
