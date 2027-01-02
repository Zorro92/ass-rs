use super::{wrapped_starts, Cell, CellKind};

/// Cells of 10 pixels, a newline's outline included.
fn cells(text: &str) -> Vec<Cell> {
    let kind = |ch| match ch {
        ' ' => CellKind::Space,
        '\n' => CellKind::Newline,
        _ => CellKind::Letter,
    };
    let edges = (0..).step_by(640);
    text.chars()
        .zip(edges)
        .map(|(ch, left)| Cell {
            kind: kind(ch),
            left,
            right: left + 640,
        })
        .collect()
}

/// `text` with a `|` before the cells that start a line.
fn wrap(text: &str, max_width: f64, balance: bool) -> String {
    let starts: Vec<_> = wrapped_starts(&cells(text), max_width, balance).collect();
    let mut wrapped = String::new();
    for (at, ch) in text.chars().enumerate() {
        if starts.contains(&at) {
            wrapped.push('|');
        }
        wrapped.push(ch);
    }
    wrapped
}

#[test]
fn a_line_stays_below_the_width() {
    assert_eq!(wrap("aaa bbb", 71.0, false), "aaa bbb");
    assert_eq!(wrap("aaa bbb", 70.0, false), "aaa |bbb");
    assert_eq!(wrap("aaa b c d e f", 60.0, false), "aaa b |c d e |f");
}

#[test]
fn a_word_that_is_too_long_stays_whole() {
    assert_eq!(wrap("aaaaaaaa", 50.0, true), "aaaaaaaa");
    assert_eq!(wrap("aaaaaaaa b", 50.0, true), "aaaaaaaa |b");
    assert_eq!(wrap(" aaaaaaaa", 50.0, true), " |aaaaaaaa");
}

#[test]
fn spaces_do_not_fill_a_line() {
    assert_eq!(wrap("aaa    b", 40.0, false), "aaa    |b");
    assert_eq!(wrap("aaa     ", 40.0, false), "aaa     ");
}

#[test]
fn lines_are_balanced_from_the_end() {
    assert_eq!(wrap("aa bb cc dd", 110.0, false), "aa bb cc |dd");
    assert_eq!(wrap("aa bb cc dd", 110.0, true), "aa bb |cc dd");
    let filled = "aaaa bb c |d eeeee f |g h";
    assert_eq!(wrap("aaaa bb c d eeeee f g h", 100.0, false), filled);
    let balanced = "aaaa bb c |d eeeee |f g h";
    assert_eq!(wrap("aaaa bb c d eeeee f g h", 100.0, true), balanced);
}

#[test]
fn lines_that_get_no_more_equal_stay() {
    assert_eq!(wrap("aa bb cc", 80.0, true), "aa bb |cc");
    assert_eq!(wrap("aa bb cc dd ee", 90.0, true), "aa bb cc |dd ee");
    assert_eq!(wrap("a  bb", 50.0, true), "a  |bb");
}

#[test]
fn spaces_around_the_words_do_not_count_when_balancing() {
    assert_eq!(wrap("aaa bbb cc", 100.0, true), "aaa |bbb cc");
    assert_eq!(wrap("aaa bbb cc    ", 100.0, true), "aaa |bbb cc    ");
    assert_eq!(wrap("aaa bbb    cc", 100.0, true), "aaa bbb    |cc");
    assert_eq!(wrap("a   bb cc", 90.0, true), "a   bb |cc");
}

#[test]
fn only_wrapped_lines_are_balanced() {
    assert_eq!(wrap("aa bb cc\ndd", 200.0, true), "aa bb cc\ndd");
    assert_eq!(wrap("aa\nbb cc dd", 200.0, true), "aa\nbb cc dd");
    assert_eq!(wrap("a\nbb cc dd ee", 110.0, true), "a\nbb cc |dd ee");
}

/// The outline a font draws for a newline ends the line, after its spaces.
#[test]
fn a_newline_adds_to_the_width_of_its_line() {
    assert_eq!(wrap("aaa bbb cc", 100.0, true), "aaa |bbb cc");
    assert_eq!(wrap("aaa bbb cc\nd", 100.0, true), "aaa bbb |cc\nd");
    assert_eq!(wrap("aaa bbb c\nd", 90.0, true), "aaa |bbb c\nd");
    assert_eq!(wrap("aaa bbb c \nd", 90.0, true), "aaa bbb |c \nd");
}

#[test]
fn an_event_without_text_has_no_lines_to_wrap() {
    assert_eq!(wrap("", 50.0, true), "");
}
