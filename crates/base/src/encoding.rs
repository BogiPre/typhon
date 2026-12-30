//! The encoding of a file, which a comment in its first two lines can name.

use std::ops::Range;

/// The encoding that a text names, as in `# coding: latin-1`, and the line with it.
pub fn encoding(text: &[u8]) -> Option<(&str, Range<usize>)> {
    let mut start = 0;
    for line in text.split_inclusive(|&c| c == b'\n').take(2) {
        let code = line.strip_prefix(b"\xef\xbb\xbf").unwrap_or(line).trim_ascii_start();
        if code.starts_with(b"#") {
            let name = code.windows(7).enumerate().find_map(|(at, word)| {
                let rest = matches!(word, b"coding:" | b"coding=").then(|| code[at + 7..].trim_ascii_start())?;
                let is_part = |c: &u8| c.is_ascii_alphanumeric() || b"-_.".contains(c);
                let end = rest.iter().position(|c| !is_part(c)).unwrap_or(rest.len());
                std::str::from_utf8(&rest[..end]).ok().filter(|name| !name.is_empty())
            });
            if let Some(name) = name {
                return Some((name, start..start + line.trim_ascii_end().len()));
            }
        } else if !code.is_empty() {
            // Only a comment can come before that.
            break;
        }
        start += line.len();
    }
    None
}
