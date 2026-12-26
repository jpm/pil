//! The pure string, date, file-line and ini functions scripts call must never panic, whatever
//! text and numbers they get (scripts feed them what other people type).
//! `cargo test --release --test fuzz -- --ignored`.

use pil::{datetime, files, ini, stdlib};

#[test]
#[ignore = "slow; run on purpose"]
fn fuzz_pure_functions_never_panic() {
    let rounds: usize = std::env::var("FUZZ_ROUNDS")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(300_000);
    let mut seed: u64 = 0x1234_5678_9ABC_DEF1;
    let mut next = move |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n as u64) as usize
    };
    const PIECES: &[&str] = &[
        "",
        "a",
        "abc",
        " ",
        "\u{3b1}",
        "\u{3b1}\u{3b2}",
        "\u{1F600}",
        "e\u{301}",
        "\u{0}",
        "*",
        "?",
        "!",
        "@",
        ".",
        "..",
        "\\",
        "joe!j@x.net",
        "j@",
        "!@",
        "1.2.3.4",
        "999.1.1.1",
        "4294967296",
        "-1",
        "dd/mm/yyyy",
        "hh:nn:ss",
        "ampm",
        "a/p",
        "\"",
        "'",
        "c",
        "ddddd",
        "yyyy-mm-dd hh:nn",
        "[s]",
        "[",
        "]",
        "=",
        "k=v",
        ";x",
        "\r",
        "\n",
        "2026-11-09 12:34",
        "13/45/2026",
    ];
    const NUMBERS: &[i32] = &[
        i32::MIN,
        -100_000,
        -2,
        -1,
        0,
        1,
        2,
        3,
        4,
        5,
        6,
        7,
        8,
        9,
        10,
        255,
        256,
        1 << 20,
        0x110000,
        i32::MAX,
    ];
    let text = |next: &mut dyn FnMut(usize) -> usize| {
        (0..next(4))
            .map(|_| PIECES[next(PIECES.len())])
            .collect::<String>()
    };
    for _ in 0..rounds {
        let (s, t) = (text(&mut next), text(&mut next));
        let (i, j) = (NUMBERS[next(NUMBERS.len())], NUMBERS[next(NUMBERS.len())]);
        let _ = stdlib::copy(&s, i, j);
        let _ = stdlib::delete(&s, i, j);
        let _ = stdlib::insert(&s, &t, i);
        let _ = stdlib::pos(&s, &t);
        let _ = stdlib::matches(&s, &t);
        let _ = stdlib::token(&s);
        let _ = (
            stdlib::upper(&s),
            stdlib::lower(&s),
            stdlib::char(i),
            stdlib::ord(&s),
        );
        let _ = stdlib::address_mask(&s, i);
        let _ = (stdlib::ip_to_long(&s), stdlib::long_to_ip(&s));
        let unix = i64::from(i) * i64::from(j.clamp(-100_000, 100_000));
        let _ = datetime::format(&s, &datetime::civil(unix, i64::from(j)));
        let _ = datetime::parse(&s, i64::from(j));
        let lines: Vec<String> = files::lines(s.as_bytes());
        let _ = files::read_line(&lines, i);
        let _ = files::write_line(&lines, i, &t);
        let _ = ini::read(&lines, &t, &s);
        let _ = ini::remove(&ini::write(&lines, &t, &s, &t), &t, Some(&s));
    }
}
