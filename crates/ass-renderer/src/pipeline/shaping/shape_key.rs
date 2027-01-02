//! What a shaped text is kept by, and how it is found without a copy of the
//! text.

use std::borrow::Borrow;
use std::hash::{Hash, Hasher};

use super::{ShapeStyle, TextFlow};

/// Everything the glyphs of a text depend on besides the fonts, before they get
/// their size.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct ShapeKey<'a> {
    pub(super) text: &'a str,
    /// The place of the text in its event.
    pub(super) flow: Option<&'a TextFlow>,
    pub(super) family: &'a str,
    pub(super) is_of_font: bool,
    pub(super) style: ShapeStyle,
}

/// The copy of a [`ShapeKey`] that a text is kept by.
pub(super) struct KeptShapeKey {
    text: String,
    flow: Option<TextFlow>,
    family: String,
    is_of_font: bool,
    style: ShapeStyle,
}

impl From<ShapeKey<'_>> for KeptShapeKey {
    fn from(key: ShapeKey) -> Self {
        Self {
            text: key.text.to_owned(),
            flow: key.flow.cloned(),
            family: key.family.to_owned(),
            is_of_font: key.is_of_font,
            style: key.style,
        }
    }
}

/// Both kinds of keys, which are equal and have the same hash if what they say
/// is the same.
pub(super) trait AsShapeKey {
    fn as_key(&self) -> ShapeKey<'_>;
}

impl AsShapeKey for ShapeKey<'_> {
    fn as_key(&self) -> ShapeKey<'_> {
        *self
    }
}

impl AsShapeKey for KeptShapeKey {
    fn as_key(&self) -> ShapeKey<'_> {
        ShapeKey {
            text: &self.text,
            flow: self.flow.as_ref(),
            family: &self.family,
            is_of_font: self.is_of_font,
            style: self.style,
        }
    }
}

impl PartialEq for dyn AsShapeKey + '_ {
    fn eq(&self, other: &Self) -> bool {
        self.as_key() == other.as_key()
    }
}

impl Eq for dyn AsShapeKey + '_ {}

impl Hash for dyn AsShapeKey + '_ {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.as_key().hash(state);
    }
}

impl PartialEq for KeptShapeKey {
    fn eq(&self, other: &Self) -> bool {
        self.as_key() == other.as_key()
    }
}

impl Eq for KeptShapeKey {}

impl Hash for KeptShapeKey {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.as_key().hash(state);
    }
}

impl<'a> Borrow<dyn AsShapeKey + 'a> for KeptShapeKey {
    fn borrow(&self) -> &(dyn AsShapeKey + 'a) {
        self
    }
}
