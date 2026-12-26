//! Decoding of script files. PIL scripts were written on Windows in the Windows-1252 code page.

/// Characters for bytes 0x80–0x9F in Windows-1252. The five undefined bytes map to the
/// matching C1 control code, as Windows itself does.
const HIGH: [char; 32] = [
    '\u{20AC}', '\u{81}', '\u{201A}', '\u{192}', '\u{201E}', '\u{2026}', '\u{2020}', '\u{2021}',
    '\u{2C6}', '\u{2030}', '\u{160}', '\u{2039}', '\u{152}', '\u{8D}', '\u{17D}', '\u{8F}',
    '\u{90}', '\u{2018}', '\u{2019}', '\u{201C}', '\u{201D}', '\u{2022}', '\u{2013}', '\u{2014}',
    '\u{2DC}', '\u{2122}', '\u{161}', '\u{203A}', '\u{153}', '\u{9D}', '\u{17E}', '\u{178}',
];

/// Decodes Windows-1252 bytes. Total: every byte maps to exactly one character.
pub fn decode_windows_1252(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|&b| match b {
            0x80..=0x9F => HIGH[(b - 0x80) as usize],
            _ => b as char, // ASCII and 0xA0–0xFF match Latin-1
        })
        .collect()
}

/// The Windows-1252 byte for `c`, if it has one.
pub fn encode_char_windows_1252(c: char) -> Option<u8> {
    match c as u32 {
        n @ (0..=0x7F | 0xA0..=0xFF) => Some(n as u8),
        _ => HIGH.iter().position(|&h| h == c).map(|i| 0x80 + i as u8),
    }
}

/// Encodes text as Windows-1252; characters outside the code page become `?`.
pub fn encode_windows_1252(s: &str) -> Vec<u8> {
    s.chars()
        .map(|c| encode_char_windows_1252(c).unwrap_or(b'?'))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ascii_passes_through() {
        assert_eq!(decode_windows_1252(b"begin end;"), "begin end;");
    }

    #[test]
    fn high_range_uses_windows_1252() {
        assert_eq!(
            decode_windows_1252(&[0x80, 0x93, 0x94, 0xA9, 0xE9]),
            "€\u{201C}\u{201D}©é"
        );
    }

    #[test]
    fn every_byte_decodes_to_one_char() {
        let all: Vec<u8> = (0..=255).collect();
        assert_eq!(decode_windows_1252(&all).chars().count(), 256);
    }

    #[test]
    fn encoding_round_trips_every_byte() {
        let all: Vec<u8> = (0..=255).collect();
        assert_eq!(encode_windows_1252(&decode_windows_1252(&all)), all);
        assert_eq!(encode_windows_1252("a\u{4E2D}"), b"a?");
    }
}
