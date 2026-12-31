//! Where lines end: at `\n`, `\r\n` or, as in old files and in libass, at `\r`.

/// How many bytes are searched for the end of a line at once.
const BLOCK: usize = 8;

/// Where the first line end in `block` is, if there is one.
const fn end_in(block: [u8; BLOCK]) -> Option<usize> {
    let text = u64::from_le_bytes(block);
    let ends = zeros(text ^ repeated(b'\n')) | zeros(text ^ repeated(b'\r'));
    if ends == 0 {
        None
    } else {
        Some(ends.trailing_zeros() as usize / 8)
    }
}

/// A word that has `byte` in all its places.
const fn repeated(byte: u8) -> u64 {
    u64::from_le_bytes([byte; BLOCK])
}

/// A word that has the highest bit of the first byte set that is zero in `word`, and
/// none of the bytes before it. It may have those of bytes after it.
const fn zeros(word: u64) -> u64 {
    word.wrapping_sub(repeated(1)) & !word & repeated(0x80)
}

/// The length of the first line of `text`, and of what ends it: nothing for the
/// last line.
fn line_length(text: &str) -> (usize, usize) {
    let bytes = text.as_bytes();
    let mut length = 0;
    let end = loop {
        let rest = &bytes[length..];
        let Some(block) = rest.first_chunk() else {
            break rest.iter().position(|byte| matches!(byte, b'\n' | b'\r'));
        };
        if let Some(end) = end_in(*block) {
            break Some(end);
        }
        length += BLOCK;
    };
    length = end.map_or(bytes.len(), |end| length + end);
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
