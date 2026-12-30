//! `\p` drawings and drawing `\clip`s: their commands, their outline and
//! their place in a line.
//!
//! How the commands are read and turned into contours is ported from libass's
//! `ass_drawing.c`, which has this notice:
//!
//! Copyright (C) 2009 Grigori Goronzy <greg@geekmind.org>
//!
//! Permission to use, copy, modify, and distribute this software for any
//! purpose with or without fee is hereby granted, provided that the above
//! copyright notice and this permission notice appear in all copies.
//!
//! THE SOFTWARE IS PROVIDED "AS IS" AND THE AUTHOR DISCLAIMS ALL WARRANTIES
//! WITH REGARD TO THIS SOFTWARE INCLUDING ALL IMPLIED WARRANTIES OF
//! MERCHANTABILITY AND FITNESS. IN NO EVENT SHALL THE AUTHOR BE LIABLE FOR
//! ANY SPECIAL, DIRECT, INDIRECT, OR CONSEQUENTIAL DAMAGES OR ANY DAMAGES
//! WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR PROFITS, WHETHER IN AN
//! ACTION OF CONTRACT, NEGLIGENCE OR OTHER TORTIOUS ACTION, ARISING OUT OF
//! OR IN CONNECTION WITH THE USE OR PERFORMANCE OF THIS SOFTWARE.

mod clip_shape;
mod outline;
mod shape;
#[cfg(test)]
mod tests;
mod tokens;

pub use clip_shape::ClipShape;
pub use outline::DrawingOutline;
pub use shape::DrawingShape;
pub(crate) use shape::GlyphBox;
