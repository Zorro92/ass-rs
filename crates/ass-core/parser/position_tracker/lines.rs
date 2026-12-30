//! Where lines end: at `\n`, `\r\n` or, as in old files and in libass, at `\r`.

/// How many bytes are searched for the end of a line at once.
const BLOCK: usize = 32;

/// Whether `byte` ends a line, alone or with the one after it.
const fn is_line_end(byte: u8) -> bool {
    matches!(byte, b'\n' | b'\r')
}

/// Whether a line goes on through all of `block`. It looks at every byte, which
/// a compiler turns into a few vector instructions.
fn has_no_end(block: &&[u8]) -> bool {
    let mut found = false;
    for &byte in *block {
        found |= is_line_end(byte);
    }
    !found
}

/// The length of the first line of `text`, and of what ends it: nothing for the
/// last line.
fn line_length(text: &str) -> (usize, usize) {
    let bytes = text.as_bytes();
    let blocks = bytes.chunks_exact(BLOCK).take_while(has_no_end).count();
    let rest = &bytes[blocks * BLOCK..];
    let end = rest.iter().position(|&byte| is_line_end(byte));
    let length = blocks * BLOCK + end.unwrap_or(rest.len());
    let end = match bytes[length..] {
        [b'\r', b'\n', ..] => 2,
        [_, ..] => 1,
        [] => 0,
    };
    (length, end)
}

/// The first line of `text`, without its end.
pub(in crate::parser) fn first_line(text: &str) -> &str {
    split_first_line(text).0
}

/// The text after the first line of `text`, or `None` when there is no other.
pub(in crate::parser) fn after_first_line(text: &str) -> Option<&str> {
    split_first_line(text).1
}

/// The first line of `text`, without its end, and the text after it, or `None`
/// when there is no other line.
pub(super) fn split_first_line(text: &str) -> (&str, Option<&str>) {
    let (length, end) = line_length(text);
    (&text[..length], (end > 0).then(|| &text[length + end..]))
}

#[cfg(test)]
mod tests {
    use super::{after_first_line, first_line, BLOCK};
    use alloc::vec::Vec;

    fn lines(mut text: &str) -> Vec<&str> {
        let mut lines = Vec::new();
        loop {
            lines.push(first_line(text));
            match after_first_line(text) {
                Some(rest) => text = rest,
                None => return lines,
            }
        }
    }

    #[test]
    fn lines_have_three_kinds_of_ends() {
        let text = "one\ntwo\r\n\u{e9}\rfour\n\r\r\n";
        assert_eq!(lines(text), ["one", "two", "\u{e9}", "four", "", "", ""]);
        assert_eq!(lines("one"), ["one"]);
        assert_eq!(lines(""), [""]);
    }

    #[test]
    fn lines_can_have_any_length() {
        for length in 0..3 * BLOCK {
            let line = "a".repeat(length);
            for end in ["\n", "\r", "\r\n"] {
                let text = alloc::format!("{line}{end}b");
                assert_eq!(lines(&text), [line.as_str(), "b"]);
            }
        }
    }
}
