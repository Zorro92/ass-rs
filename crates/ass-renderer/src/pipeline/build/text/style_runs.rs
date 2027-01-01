//! Joining an event's text into runs that look the same, as libass's
//! `split_style_runs` divides it: a tag that changes nothing starts no run.
//! A run is shaped, swept and drawn as a whole.

#[cfg(feature = "nostd")]
use alloc::sync::Arc;
#[cfg(not(feature = "nostd"))]
use std::sync::Arc;

use super::super::OwnedStyle;
use super::border::{script_border, script_shadow};
use super::colors::run_palette;
use super::karaoke::KaraokeTags;
use super::reset_style::segment_style;
use super::types::TextDefaults;
use crate::pipeline::tag_processor::Boldness;
use crate::pipeline::text_segmenter::{Segments, TextSegment};

/// The properties a difference in which starts a new run.
#[derive(PartialEq)]
struct Look<'a> {
    family: &'a str,
    /// Size, stretch per axis and letter spacing.
    font: [f64; 4],
    bold: Boldness,
    /// Italic, underline and strikeout.
    flags: [bool; 3],
    colors: [[u8; 4]; 4],
    border: (f64, f64),
    shadow: (f64, f64),
    border_style: i32,
    /// `\blur` and `\be`.
    blur: [f64; 2],
    /// `\frx`, `\fry`, `\frz`, `\fax` and `\fay`.
    angles: [f64; 5],
}

impl<'a> Look<'a> {
    fn of(segment: &'a TextSegment, style: &'a OwnedStyle, defaults: &TextDefaults<'a>) -> Self {
        let tags = &segment.tags;
        let (font, format) = (&tags.font, &tags.formatting);
        Self {
            family: font.name.as_deref().unwrap_or(defaults.font_name),
            font: [
                font.size.unwrap_or(defaults.font_size_base),
                font.scale_x.unwrap_or(defaults.scale_x),
                font.scale_y.unwrap_or(defaults.scale_y),
                font.spacing.unwrap_or(defaults.spacing),
            ],
            bold: format.bold.unwrap_or(defaults.bold),
            flags: [
                format.italic.unwrap_or(defaults.italic),
                format.underline.unwrap_or(defaults.underline),
                format.strikeout.unwrap_or(defaults.strikeout),
            ],
            colors: run_palette(tags, defaults),
            border: script_border(tags, defaults),
            shadow: script_shadow(tags, defaults),
            border_style: style.border_style,
            blur: [format.blur, format.blur_edges].map(Option::unwrap_or_default),
            angles: [
                font.rotation_x.unwrap_or_default(),
                font.rotation_y.unwrap_or_default(),
                font.rotation_z.unwrap_or(defaults.angle),
                tags.shear_x.unwrap_or_default(),
                tags.shear_y.unwrap_or_default(),
            ],
        }
    }
}

/// Whether nothing that is seen changes between two segments with text.
fn look_alike(
    segments: [&TextSegment; 2],
    style: &OwnedStyle,
    reset_styles: &[Arc<OwnedStyle>],
    defaults: &TextDefaults,
) -> bool {
    let look = |segment| {
        let style = segment_style(segment, reset_styles, style);
        Look::of(segment, style, defaults)
    };
    let [a, b] = segments;
    !a.is_drawing() && !b.is_drawing() && look(a) == look(b)
}

/// Join the neighbouring `segments` of an event (with `\t` animations
/// applied) that look the same and belong to one karaoke syllable. A run takes
/// the tags of its first segment, but `karaoke` learns all the karaoke tags. A
/// drawing is always its own run.
pub(super) fn join_runs(
    segments: &mut Segments,
    style: &OwnedStyle,
    reset_styles: &[Arc<OwnedStyle>],
    defaults: &TextDefaults,
    karaoke: &mut KaraokeTags,
) {
    if let Some(first) = segments.first() {
        karaoke.read(first, false);
    }
    segments.dedup_by(|segment, run| {
        let looks_alike = look_alike([segment, run], style, reset_styles, defaults);
        let goes_on = !karaoke.read(segment, looks_alike);
        if goes_on {
            run.append(segment);
        }
        goes_on
    });
}
