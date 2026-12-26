//! Pure text-file operations behind `fileread` and `filewrite`: the host only reads and writes
//! whole files as bytes. Files are Windows-1252 text with CRLF line breaks.
//!
//! ASSUMPTIONS: a final line break does not start another line; `fileread` past the end fails;
//! `filewrite` inserting past the end appends; replacing a line that doesn't exist fails.

use crate::encoding::{decode_windows_1252, encode_windows_1252};

/// The lines of a file's bytes (CRLF or LF breaks).
pub fn lines(bytes: &[u8]) -> Vec<String> {
    decode_windows_1252(bytes)
        .lines()
        .map(str::to_string)
        .collect()
}

/// Lines back to bytes, each ended by CRLF.
pub fn to_bytes(lines: &[String]) -> Vec<u8> {
    encode_windows_1252(&lines.iter().map(|l| format!("{l}\r\n")).collect::<String>())
}

/// `fileread` with a positive line number: the 1-based line, if there is one.
pub fn read_line(lines: &[String], line: i32) -> Option<String> {
    usize::try_from(line)
        .ok()?
        .checked_sub(1)
        .and_then(|i| lines.get(i))
        .cloned()
}

/// `filewrite`: 0 appends, `n` > 0 inserts before line `n`, `-n` replaces line `n`.
/// `None` if the change is impossible.
pub fn write_line(lines: &[String], line: i32, text: &str) -> Option<Vec<String>> {
    let mut out = lines.to_vec();
    match line {
        0 => out.push(text.to_string()),
        n if n > 0 => out.insert((n as usize - 1).min(out.len()), text.to_string()),
        n => *out.get_mut(n.unsigned_abs() as usize - 1)? = text.to_string(),
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn lines_split_on_either_break_and_round_trip_as_crlf() {
        assert_eq!(lines(b"a\r\nb\nc\r\n"), v(&["a", "b", "c"]));
        assert_eq!(lines(b""), Vec::<String>::new());
        assert_eq!(to_bytes(&v(&["a", "\u{e9}"])), b"a\r\n\xe9\r\n");
    }

    #[test]
    fn reading_lines_is_one_based() {
        let l = v(&["one", "two"]);
        assert_eq!(read_line(&l, 1).as_deref(), Some("one"));
        assert_eq!(read_line(&l, 2).as_deref(), Some("two"));
        assert_eq!(read_line(&l, 3), None);
        assert_eq!(read_line(&l, -1), None);
    }

    #[test]
    fn writing_follows_the_reference() {
        let l = v(&["one", "two"]);
        assert_eq!(write_line(&l, 0, "end"), Some(v(&["one", "two", "end"])));
        assert_eq!(
            write_line(&l, 1, "first"),
            Some(v(&["first", "one", "two"]))
        );
        assert_eq!(write_line(&l, -1, "uno"), Some(v(&["uno", "two"])));
        assert_eq!(write_line(&l, 9, "x"), Some(v(&["one", "two", "x"])));
        assert_eq!(write_line(&l, -3, "x"), None);
        assert_eq!(write_line(&[], 0, "x"), Some(v(&["x"])));
    }
}
