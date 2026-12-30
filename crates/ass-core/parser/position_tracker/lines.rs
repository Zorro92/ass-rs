//! Where lines end: at `\n`, `\r\n` or, as in old files and in libass, at `\r`.

/// The length of the first line of `text`, and of what ends it: nothing for the
/// last line.
fn line_length(text: &str) -> (usize, usize) {
    let bytes = text.as_bytes();
    let is_end = |byte: &u8| matches!(byte, b'\n' | b'\r');
    let length = bytes.iter().position(is_end).unwrap_or(bytes.len());
    let end = match bytes[length..] {
        [b'\r', b'\n', ..] => 2,
        [_, ..] => 1,
        [] => 0,
    };
    (length, end)
}

/// The first line of `text`, without its end.
pub(in crate::parser) fn first_line(text: &str) -> &str {
    &text[..line_length(text).0]
}

/// The text after the first line of `text`, or `None` when there is no other.
pub(in crate::parser) fn after_first_line(text: &str) -> Option<&str> {
    let (length, end) = line_length(text);
    (end > 0).then(|| &text[length + end..])
}

#[cfg(test)]
mod tests {
    use super::{after_first_line, first_line};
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
}
