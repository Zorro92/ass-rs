//! Where the text of an event breaks into lines, decided as in libass's
//! `wrap_lines_naive` and `wrap_lines_rebalance`.

use smallvec::{smallvec, SmallVec};

/// What a character means for the lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CellKind {
    /// A space, the only place a line may wrap.
    Space,
    Newline,
    /// Any other character, or a drawing.
    Letter,
}

/// A character of the event as if all of its text were on one line. The
/// edges are those of its ink, in 1/64 pixels like all of libass's layout:
/// whole numbers keep lines of equal width equal.
#[derive(Debug, Clone, Copy)]
pub(super) struct Cell {
    pub(super) kind: CellKind,
    pub(super) left: i64,
    pub(super) right: i64,
}

impl Cell {
    fn is_space(&self) -> bool {
        self.kind == CellKind::Space
    }
}

/// A cell that starts a line.
#[derive(Debug, Clone, Copy)]
struct LineStart {
    at: usize,
    /// Whether the line before was too full, not ended by a newline.
    wrapped: bool,
}

/// The cells that start a line because the one before would reach
/// `max_width` pixels. `balance` evens out the widths of neighbouring lines.
/// There is always a space before such a cell.
pub(super) fn wrapped_starts(
    cells: &[Cell],
    max_width: f64,
    balance: bool,
) -> impl Iterator<Item = usize> {
    let mut starts = fill_lines(cells, max_width);
    while balance && balance_lines(cells, &mut starts) {}
    starts
        .into_iter()
        .filter(|start| start.wrapped)
        .map(|start| start.at)
}

/// Fill each line up to its last space before `max_width`.
fn fill_lines(cells: &[Cell], max_width: f64) -> SmallVec<[LineStart; 2]> {
    let mut starts = smallvec![LineStart {
        at: 0,
        wrapped: false,
    }];
    let mut line_start = 0;
    let mut last_space = None;
    for (at, cell) in cells.iter().enumerate() {
        let line_end = match cell.kind {
            CellKind::Newline => Some(at),
            CellKind::Letter if ink_width(cells, line_start, at) as f64 / 64.0 >= max_width => {
                last_space
            }
            CellKind::Letter => None,
            CellKind::Space => {
                last_space = Some(at);
                None
            }
        };
        let next = line_end.map_or(cells.len(), |end| end + 1);
        if next < cells.len() {
            starts.push(LineStart {
                at: next,
                wrapped: cell.kind != CellKind::Newline,
            });
            line_start = next;
            last_space = None;
        }
    }
    starts
}

/// Move the last word of each full line to the next one where that makes the
/// two more equal in width. Returns whether a word moved.
fn balance_lines(cells: &[Cell], starts: &mut [LineStart]) -> bool {
    let mut moved = false;
    for line in 1..starts.len() {
        if !starts[line].wrapped {
            continue;
        }
        let (first, second) = (starts[line - 1].at, starts[line].at);
        let end = starts.get(line + 1).map_or(cells.len(), |next| next.at);
        let first_last = last_before(cells, first, second);
        let second_last = last_before(cells, second, end);
        let Some((word, rest_last)) = last_word(cells, first, first_last) else {
            continue;
        };
        let now =
            ink_width(cells, first, first_last).abs_diff(ink_width(cells, second, second_last));
        let then = ink_width(cells, first, rest_last).abs_diff(ink_width(cells, word, second_last));
        if then < now {
            starts[line].at = word;
            moved = true;
        }
    }
    moved
}

/// The last cell of the line from `start` to `end` that is not a space, or
/// `start` when all others are.
fn last_before(cells: &[Cell], start: usize, end: usize) -> usize {
    (start + 1..end)
        .rev()
        .find(|&at| !cells[at].is_space())
        .unwrap_or(start)
}

/// The start of the last word of the line from `start` to `last`, and the
/// last cell of the words before it. `None` when the word is the whole line.
fn last_word(cells: &[Cell], start: usize, last: usize) -> Option<(usize, usize)> {
    let space = (start..=last).rev().find(|&at| cells[at].is_space())?;
    Some((space + 1, last_before(cells, start, space)))
}

/// Width from the left edge of the cell `first` to the right edge of `last`.
fn ink_width(cells: &[Cell], first: usize, last: usize) -> i64 {
    cells[last].right - cells[first].left
}

#[cfg(test)]
mod tests;
