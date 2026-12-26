//! Pure INI handling behind `iniread`/`iniwrite`, following Windows' private profile functions
//! (GetPrivateProfileString/WritePrivateProfileString), which PIRCH called.
//!
//! - Section and key names match case-insensitively, ignoring surrounding spaces.
//! - Values lose surrounding spaces and one pair of matching surrounding quotes.
//! - Lines starting with `;` are comments.
//! - Writing replaces the key's line, or adds it after the section's last entry, or appends
//!   a new section at the end.

fn section_name(line: &str) -> Option<&str> {
    let t = line.trim();
    t.strip_prefix('[')?
        .split_once(']')
        .map(|(name, _)| name.trim())
}

fn entry(line: &str) -> Option<(&str, &str)> {
    let t = line.trim_start();
    if t.starts_with(';') {
        return None;
    }
    t.split_once('=').map(|(k, v)| (k.trim(), v.trim()))
}

fn unquote(v: &str) -> &str {
    for q in ['"', '\''] {
        if v.len() >= 2 && v.starts_with(q) && v.ends_with(q) {
            return &v[1..v.len() - 1];
        }
    }
    v
}

/// The index range of the lines inside `section` (after its header), if it exists.
fn section_range(lines: &[String], section: &str) -> Option<(usize, usize)> {
    let header = lines
        .iter()
        .position(|l| section_name(l).is_some_and(|n| n.eq_ignore_ascii_case(section)))?;
    let end = lines[header + 1..]
        .iter()
        .position(|l| section_name(l).is_some())
        .map_or(lines.len(), |p| header + 1 + p);
    Some((header + 1, end))
}

fn key_index(lines: &[String], (start, end): (usize, usize), key: &str) -> Option<usize> {
    (start..end).find(|&i| entry(&lines[i]).is_some_and(|(k, _)| k.eq_ignore_ascii_case(key)))
}

/// `iniread`: the value of `key` in `section`, if present.
pub fn read(lines: &[String], section: &str, key: &str) -> Option<String> {
    let range = section_range(lines, section.trim())?;
    let i = key_index(lines, range, key.trim())?;
    entry(&lines[i]).map(|(_, v)| unquote(v).to_string())
}

/// `iniwrite`: the lines with `key` in `section` set to `value`.
pub fn write(lines: &[String], section: &str, key: &str, value: &str) -> Vec<String> {
    let (section, key) = (section.trim(), key.trim());
    let line = format!("{key}={value}");
    let mut out = lines.to_vec();
    match section_range(lines, section) {
        Some(range) => match key_index(lines, range, key) {
            Some(i) => out[i] = line,
            None => {
                let (start, end) = range;
                let after = (start..end)
                    .rev()
                    .find(|&i| !lines[i].trim().is_empty())
                    .map_or(start, |i| i + 1);
                out.insert(after, line);
            }
        },
        None => {
            out.push(format!("[{section}]"));
            out.push(line);
        }
    }
    out
}

/// `/remini`: the lines without `key` in `section`, or without the whole section (header,
/// entries and any blank lines before the next section) when `key` is `None`.
pub fn remove(lines: &[String], section: &str, key: Option<&str>) -> Vec<String> {
    let Some((start, end)) = section_range(lines, section.trim()) else {
        return lines.to_vec();
    };
    let mut out = lines.to_vec();
    match key {
        Some(key) => {
            if let Some(i) = key_index(lines, (start, end), key.trim()) {
                out.remove(i);
            }
        }
        None => {
            out.drain(start - 1..end);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remove_keys_and_sections() {
        let ini = v(&["[a]", "x=1", "y=2", "", "[b]", "z=3"]);
        assert_eq!(
            remove(&ini, "A", Some("X")),
            v(&["[a]", "y=2", "", "[b]", "z=3"])
        );
        assert_eq!(remove(&ini, "a", None), v(&["[b]", "z=3"]));
        assert_eq!(remove(&ini, "b", None), v(&["[a]", "x=1", "y=2", ""]));
        assert_eq!(remove(&ini, "nope", None), ini);
        assert_eq!(remove(&ini, "a", Some("nope")), ini);
    }

    fn v(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn reading_is_case_insensitive_and_trims() {
        let ini = v(&[
            "; comment",
            "[Saying]",
            " Time = hh:nn ",
            "q=\"quoted\"",
            "",
            "[other]",
            "time=x",
        ]);
        assert_eq!(read(&ini, "saying", "TIME").as_deref(), Some("hh:nn"));
        assert_eq!(read(&ini, "Saying", "q").as_deref(), Some("quoted"));
        assert_eq!(read(&ini, "other", "time").as_deref(), Some("x"));
        assert_eq!(read(&ini, "saying", "missing"), None);
        assert_eq!(read(&ini, "nosuch", "time"), None);
    }

    #[test]
    fn writing_replaces_inserts_or_appends() {
        let ini = v(&["[a]", "x=1", "", "[b]", "y=2"]);
        assert_eq!(
            write(&ini, "A", "X", "9"),
            v(&["[a]", "X=9", "", "[b]", "y=2"])
        );
        assert_eq!(
            write(&ini, "a", "z", "3"),
            v(&["[a]", "x=1", "z=3", "", "[b]", "y=2"])
        );
        assert_eq!(
            write(&ini, "c", "k", "v"),
            v(&["[a]", "x=1", "", "[b]", "y=2", "[c]", "k=v"])
        );
        assert_eq!(write(&[], "s", "k", "v"), v(&["[s]", "k=v"]));
        assert_eq!(write(&v(&["[s]"]), "s", "k", "v"), v(&["[s]", "k=v"]));
    }
}
