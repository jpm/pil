# PIL

PIL, the PIRCH Interpreted Language, is the Pascal-like scripting language of [PIRCH](https://en.wikipedia.org/wiki/PIRCH), a Windows IRC client of the nineties. This is a lexer, parser and interpreter for it, in Rust with no dependencies, that runs the original scripts unmodified.

It's the engine of [Polarity](https://polaritychat.app), an IRC client for the Mac.

```pascal
{ Greets someone, or everyone. }
begin
  $who := $1;
  if $who = '' then $who := 'everyone';
  writeln('Hello, ', $who, '!');
  command('/msg #pil hi ', $who);
end.
```

## Try it

You need [Rust](https://rustup.rs) 1.88 or later.

```sh
cargo run -- run examples/hello.pil joe
```

```
Hello, joe!
> /msg #pil hi joe
```

Text the script writes is printed as it is. Commands it sends to PIRCH are printed after a `>`, since there's no IRC client to carry them out. Windows it leaves open are listed when it ends:

```sh
cargo run -- run examples/greetings.pil open
```

```
[Window] Greetings
  [ListBox]
  [Edit]
  [Button] Add -> /runscript [greetings] add
```

`pil check <script.pil>...` says whether scripts parse, `pil tree <script.pil>` prints a syntax tree, and `pil help` lists the options. To install the command, run `cargo install --path .`.

## Use it in a program

```rust
use pil::host::testing::FakeHost;
use pil::interp::{Limits, ScriptState, run};

let program = pil::parse("begin writeln('Hello, ', $1); end")?;
let mut host = FakeHost::new();
run(&program, &mut ScriptState::default(), "joe", &mut host, Limits::default())?;
assert_eq!(host.output, ["Hello, joe"]);
```

Everything a script does to the outside world goes through the [`Host`](src/host.rs) trait: commands, files, dialogs, windows, the clock and random numbers. Implement it for your own program; [`src/console.rs`](src/console.rs) is a small example. Keep the `ScriptState` between runs if you want a script's variables to last, as they did in PIRCH.

| Module | What it does |
|---|---|
| `lexer`, `parser`, `ast` | From text to a syntax tree |
| `interp` | Runs a tree against a `Host` |
| `gui` | PIL's windows and controls as plain data, for a host to draw |
| `include` | PIRCH98's `{$I [NAME]}` |
| `debug` | Breakpoints, stepping and watches |
| `highlight` | Colors for an editor |
| `stdlib`, `datetime`, `files`, `ini` | The functions behind the built-in routines |

## How faithful is it?

The [PIL Script Archive](https://github.com/jpm/pil-script-archive) holds 684 PIL scripts published from 1996 on, and we test against every one. 668 parse and run without an error; the other 16 are damaged or incomplete files.

PIRCH had several dialects: scripts from 0.82 have no main block, and words such as `repeat` only became keywords later. This engine accepts them all. Where PIRCH's own reference says one thing and scripts relied on another, the scripts win.

A few things differ from PIRCH on purpose:

- A script stops after 50 million steps, so a runaway loop can't hang the program (`Limits`).
- Calls and expressions may nest only as deeply as about 320 KB of stack allows (some 200 calls), and arrays and joined strings have a largest size, so a script that recurses without end stops with an error instead of ending the program.
- `^` works. PIRCH98 accepted it but never calculated it.
- Numbers that overflow wrap around; PIRCH switched to floating point.

The language itself is described in Polarity's [PIL reference](https://polaritychat.app/help/pil/index.html).

## Scripts to try

The [PIL Script Archive](https://github.com/jpm/pil-script-archive) keeps the PIRCH scripts we could find, as they were published. Browse them [by name](https://github.com/jpm/pil-script-archive/blob/main/INDEX.md) or [by author](https://github.com/jpm/pil-script-archive/blob/main/AUTHORS.md).

## Tests

```sh
cargo test
cargo test --release --test fuzz -- --ignored
PIL_SCRIPTS=~/my-scripts cargo test --test examples          # try your own scripts
PIL_ARCHIVE=../pil-script-archive cargo test --test examples   # run the whole archive
```

## Credits

By Joao Prado Maia.

PIRCH was made by PolarGeek and published by Northwest Computer Services. This project is independent of them and contains none of PIRCH's code.

## License

[MIT](LICENSE)
