//! Pure string built-ins. Indexes are 1-based, like Delphi's Copy/Delete/Insert/Pos,
//! which PIRCH (written in Delphi) almost certainly used directly.
//!
//! Strings count characters: scripts are Windows-1252, so one byte is one character.
//!
//! ASSUMPTIONS (revisit if scripts disagree):
//! - `strmatch` is case-insensitive, like IRC host masks (its main use).
//! - `strupper`/`strlower` change ASCII letters only (Delphi UpperCase/LowerCase).
//! - `strtoken` skips leading spaces, takes the word up to the next space, and leaves the rest
//!   without its leading spaces.

use crate::encoding::{decode_windows_1252, encode_char_windows_1252};

/// `strcopy($s, index, len)`: at most `len` characters from `index` (Delphi Copy).
pub fn copy(s: &str, index: i32, len: i32) -> String {
    let start = (index.max(1) - 1) as usize;
    if len <= 0 {
        return String::new();
    }
    s.chars().skip(start).take(len as usize).collect()
}

/// `strdel(var $s, index, len)`: removes up to `len` characters from `index` (Delphi Delete:
/// an index outside the string changes nothing).
pub fn delete(s: &str, index: i32, len: i32) -> String {
    let count = s.chars().count() as i32;
    if index < 1 || index > count || len <= 0 {
        return s.to_string();
    }
    let (start, end) = (
        (index - 1) as usize,
        (index - 1).saturating_add(len) as usize,
    );
    s.chars()
        .enumerate()
        .filter(|(i, _)| *i < start || *i >= end)
        .map(|(_, c)| c)
        .collect()
}

/// `strins($source, var $target, index)`: inserts `source` before position `index` (Delphi
/// Insert: below 1 means the start, past the end means append).
pub fn insert(source: &str, target: &str, index: i32) -> String {
    let at = ((index.max(1) - 1) as usize).min(target.chars().count());
    let mut out: String = target.chars().take(at).collect();
    out.push_str(source);
    out.extend(target.chars().skip(at));
    out
}

/// `strpos($searchstr, $s)`: 1-based position of `needle` in `s`, or 0 (case-sensitive).
pub fn pos(needle: &str, s: &str) -> i32 {
    if needle.is_empty() {
        return 0;
    }
    s.find(needle)
        .map_or(0, |byte| s[..byte].chars().count() as i32 + 1)
}

/// `strmatch($pattern, $s)`: `*` matches any run, `?` any one character.
pub fn matches(pattern: &str, s: &str) -> bool {
    let p: Vec<char> = pattern.to_lowercase().chars().collect();
    let t: Vec<char> = s.to_lowercase().chars().collect();
    let (mut pi, mut ti, mut star, mut mark) = (0, 0, None, 0);
    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            mark = ti;
            pi += 1;
        } else if let Some(sp) = star {
            pi = sp + 1;
            mark += 1;
            ti = mark;
        } else {
            return false;
        }
    }
    p[pi..].iter().all(|&c| c == '*')
}

/// `strtoken(var $s)`: returns (first word, rest of `s`).
pub fn token(s: &str) -> (String, String) {
    let trimmed = s.trim_start_matches(' ');
    match trimmed.split_once(' ') {
        Some((word, rest)) => (word.to_string(), rest.trim_start_matches(' ').to_string()),
        None => (trimmed.to_string(), String::new()),
    }
}

pub fn upper(s: &str) -> String {
    s.to_ascii_uppercase()
}

pub fn lower(s: &str) -> String {
    s.to_ascii_lowercase()
}

/// `char(n)`: the character with code `n` in the Windows-1252 table (n taken modulo 256).
pub fn char(n: i32) -> String {
    decode_windows_1252(&[(n & 0xFF) as u8])
}

/// `ord($c)`: the Windows-1252 code of the first character, or 0 for an empty string.
pub fn ord(s: &str) -> i32 {
    s.chars().next().map_or(0, |c| {
        i32::from(encode_char_windows_1252(c).unwrap_or(b'?'))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copy_follows_the_reference_and_delphi() {
        assert_eq!(copy("this is a test", 1, 4), "this"); // reference example
        assert_eq!(copy("abc", 2, 10), "bc"); // "returns only as many characters as it can"
        assert_eq!(copy("abc", 0, 2), "ab");
        assert_eq!(copy("abc", 5, 2), "");
        assert_eq!(copy("abc", 1, 0), "");
    }

    #[test]
    fn delete_follows_the_reference_and_delphi() {
        assert_eq!(delete("this is a test", 1, 4), " is a test"); // reference example
        assert_eq!(delete("abcdef", 3, 100), "ab");
        assert_eq!(delete("abc", 0, 1), "abc");
        assert_eq!(delete("abc", 4, 1), "abc");
    }

    #[test]
    fn insert_follows_the_reference_and_delphi() {
        assert_eq!(insert("new ", "this is a test", 11), "this is a new test"); // reference example
        assert_eq!(insert("x", "abc", 0), "xabc");
        assert_eq!(insert("x", "abc", 99), "abcx");
    }

    #[test]
    fn pos_is_one_based_and_zero_when_missing() {
        assert_eq!(pos("is", "This is a test"), 3); // reference example ("This" contains "is")
        assert_eq!(pos("zz", "abc"), 0);
        assert_eq!(pos("", "abc"), 0);
        assert_eq!(pos("é", "café é"), 4);
    }

    #[test]
    fn wildcard_matching() {
        assert!(matches("*is*", "This is a test")); // reference example
        assert!(matches(
            "*!*@*.microsoft.com",
            "Billy!BillG@ppp01.microsoft.com"
        ));
        assert!(matches("a?c", "ABC"));
        assert!(!matches("a?c", "abbc"));
        assert!(matches("*", ""));
        assert!(!matches("abc", "abcd"));
    }

    #[test]
    fn token_splits_off_the_first_word() {
        assert_eq!(token("This is a test"), ("This".into(), "is a test".into())); // reference
        assert_eq!(token("  two   words"), ("two".into(), "words".into()));
        assert_eq!(token("single"), ("single".into(), String::new()));
        assert_eq!(token(""), (String::new(), String::new()));
    }

    #[test]
    fn case_and_character_codes() {
        assert_eq!(upper("This is a test"), "THIS IS A TEST");
        assert_eq!(lower("MiXeD"), "mixed");
        assert_eq!(char(35) + "pirch", "#pirch"); // reference example
        assert_eq!(ord("#"), 35);
        assert_eq!(ord(""), 0);
        assert_eq!(ord(&char(0x80)), 0x80);
        assert_eq!(char(2), "\u{2}");
    }
}

/// `addressmask($address, mode)`: turns `nick!ident@host` into a ban/user mask. Modes from the
/// reference: 0 nick!ident@port.server, 1 *!ident@port.server, 2 *!ident@*.server,
/// 3 *!*@port.server, 4 nick!*@*, 5 *!*@*.server. Since 0.90, idents starting with `~` are
/// trimmed and prefixed with a wildcard (changelog: "Changed mask modes that use idents").
///
/// ASSUMPTIONS: for a numeric IP host, the "*.server" form masks the last octet (`1.2.3.*`),
/// as IRC clients usually do; a host without dots is left whole. Unknown modes act as mode 0.
pub fn address_mask(address: &str, mode: i32) -> String {
    let (nick, rest) = address.split_once('!').unwrap_or((address, ""));
    let (ident, host) = rest.split_once('@').unwrap_or((rest, ""));
    let ident = match ident.strip_prefix('~') {
        Some(stripped) => format!("*{stripped}"),
        None => ident.to_string(),
    };
    let wide_host = || -> String {
        let is_ip = !host.is_empty()
            && host
                .split('.')
                .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()));
        if is_ip {
            match host.rsplit_once('.') {
                Some((net, _)) => format!("{net}.*"),
                None => host.to_string(),
            }
        } else {
            match host.split_once('.') {
                Some((_, domain)) => format!("*.{domain}"),
                None => host.to_string(),
            }
        }
    };
    match mode {
        1 => format!("*!{ident}@{host}"),
        2 => format!("*!{ident}@{}", wide_host()),
        3 => format!("*!*@{host}"),
        4 => format!("{nick}!*@*"),
        5 => format!("*!*@{}", wide_host()),
        _ => format!("{nick}!{ident}@{host}"),
    }
}

/// `iptolongip($ip)`: dotted quad to a 32-bit number in network order, as text
/// ("206.9.80.39" gives "3456716839"). Malformed input gives "0".
pub fn ip_to_long(ip: &str) -> String {
    let parts: Vec<u32> = ip
        .trim()
        .split('.')
        .filter_map(|p| p.parse::<u32>().ok().filter(|n| *n < 256))
        .collect();
    if parts.len() != 4 || ip.trim().split('.').count() != 4 {
        return "0".into();
    }
    parts.iter().fold(0u32, |acc, p| (acc << 8) | p).to_string()
}

/// `longiptoip($long)`: the reverse of `ip_to_long`. Malformed input gives "0.0.0.0".
pub fn long_to_ip(long: &str) -> String {
    let n: u32 = long.trim().parse().unwrap_or(0);
    format!(
        "{}.{}.{}.{}",
        n >> 24,
        (n >> 16) & 255,
        (n >> 8) & 255,
        n & 255
    )
}

#[cfg(test)]
mod network_tests {
    use super::*;

    #[test]
    fn address_masks_for_every_mode() {
        // Examples from the /ADDUSER mask mode table in the 0.80 changelog.
        let a = "Billy!BillG@ppp01.microsoft.com";
        assert_eq!(address_mask(a, 0), "Billy!BillG@ppp01.microsoft.com");
        assert_eq!(address_mask(a, 1), "*!BillG@ppp01.microsoft.com");
        assert_eq!(address_mask(a, 2), "*!BillG@*.microsoft.com");
        assert_eq!(address_mask(a, 3), "*!*@ppp01.microsoft.com");
        assert_eq!(address_mask(a, 4), "Billy!*@*");
        assert_eq!(address_mask(a, 5), "*!*@*.microsoft.com");
    }

    #[test]
    fn address_masks_trim_tilde_idents_and_handle_ips() {
        assert_eq!(
            address_mask("n!~joe@host.example.com", 2),
            "*!*joe@*.example.com"
        );
        assert_eq!(address_mask("n!joe@10.1.2.3", 2), "*!joe@10.1.2.*");
        assert_eq!(address_mask("n!joe@localhost", 5), "*!*@localhost");
    }

    #[test]
    fn long_ip_round_trip() {
        assert_eq!(ip_to_long("206.9.80.39"), "3456716839"); // reference example
        assert_eq!(long_to_ip("3456716839"), "206.9.80.39");
        assert_eq!(ip_to_long("1.2.3"), "0");
        assert_eq!(ip_to_long("1.2.3.256"), "0");
    }
}
