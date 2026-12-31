//! A part of the text of a style run, such as what one line has of it.
//!
//! As in libass, a run is shaped before it is broken into lines, so a part
//! remembers the whole that it was cut out of.

use core::fmt;
use core::ops::{Deref, Range};

#[cfg(feature = "nostd")]
use alloc::{string::String, sync::Arc};
#[cfg(not(feature = "nostd"))]
use std::sync::Arc;

/// A part of a text. It reads like the part alone.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct TextPart {
    whole: Arc<String>,
    /// Its bytes in the whole.
    range: Range<usize>,
}

impl TextPart {
    /// The text that it was cut out of.
    #[must_use]
    pub fn whole(&self) -> &str {
        &self.whole
    }

    /// Its bytes in the text that it was cut out of.
    #[must_use]
    pub fn range(&self) -> Range<usize> {
        self.range.clone()
    }

    /// Leave out the first `len` bytes.
    pub(crate) fn cut_start(&mut self, len: usize) {
        self.range.start += self[..len].len();
    }

    /// Leave out what comes after the first `len` bytes.
    pub(crate) fn cut_end(&mut self, len: usize) {
        self.range.end = self.range.start + self[..len].len();
    }

    /// Put `text` behind the part, which is a whole text with it.
    pub(crate) fn append(&mut self, text: &str) {
        if self.len() < self.whole.len() {
            *self = Self::from(&**self);
        }
        Arc::make_mut(&mut self.whole).push_str(text);
        self.range.end = self.whole.len();
    }
}

impl Deref for TextPart {
    type Target = str;

    fn deref(&self) -> &str {
        &self.whole[self.range()]
    }
}

impl From<String> for TextPart {
    fn from(text: String) -> Self {
        Self {
            range: 0..text.len(),
            whole: Arc::new(text),
        }
    }
}

impl From<&str> for TextPart {
    fn from(text: &str) -> Self {
        String::from(text).into()
    }
}

impl fmt::Debug for TextPart {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&**self, f)
    }
}

#[cfg(test)]
mod tests {
    use super::TextPart;

    #[test]
    fn a_part_reads_like_the_text_it_is() {
        let mut part = TextPart::from("one two three");
        part.cut_start(4);
        part.cut_end(3);
        assert_eq!((&*part, part.whole()), ("two", "one two three"));
        assert_eq!(part.range(), 4..7);
        part.cut_start(1);
        assert_eq!((&*part, part.range()), ("wo", 5..7));
        assert_eq!(format!("{part:?}"), "\"wo\"");
        assert_eq!(part.clone(), part);
        assert_ne!(part, TextPart::from("wo"));
    }

    #[test]
    fn text_added_to_a_part_makes_a_whole() {
        let mut part = TextPart::from("one two");
        part.cut_end(3);
        part.append("!");
        assert_eq!((&*part, part.whole()), ("one!", "one!"));
        part.append("?");
        assert_eq!(part, TextPart::from("one!?"));
    }
}
