//! Where a karaoke sweep splits a run.
//!
//! Ported from libass's `ass_outline.c` (`ass_outline_update_min_transformed_x`)
//! and `ass_render.c` (`render_and_combine_glyphs`). The latter has this notice:
//!
//! Copyright (C) 2006 Evgeniy Stepanov <eugeni.stepanov@gmail.com>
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

use crate::backends::whole_path::MAX_PLACE;
use crate::pipeline::outline::PlacedOutline;

use super::placement::RunGlyph;
use super::run_projection::RunProjection;
use super::step_map::LEAST_DEPTH;

/// How many pixels libass sweeps over once a run is sung. That is not enough
/// where the perspective takes a part of it further away than this.
pub(super) const WHOLE_SWEEP: f64 = 1_562_500.0;

/// The column of the frame that the part of a run ends at that is as wide as
/// `sung` square pixels, a whole number of 64ths. It starts at the leftmost
/// point of the `glyphs` that it may start at.
pub(super) fn sweep_column(glyphs: &[RunGlyph], projection: &RunProjection, sung: f64) -> i32 {
    let furthest = f64::from(MAX_PLACE);
    let start = glyphs
        .iter()
        .filter(|glyph| glyph.starts_sweep)
        .map(|glyph| leftmost(&glyph.glyph, projection))
        .fold(furthest, f64::min);
    (start / 64.0 + sung * projection.aspect()).round() as i32
}

/// Let a sweep start only at the first one of the `glyphs` of a letter, which
/// have the number of its first character. libass does not count the others as
/// karaoke text, except in the letters right after a karaoke tag, which start at
/// the bytes `after_tags` of the text.
pub(super) fn start_at_letters(glyphs: &mut [RunGlyph], after_tags: &[usize]) {
    for letter in glyphs.chunk_by_mut(|a, b| a.cluster == b.cluster) {
        if after_tags.contains(&(letter[0].cluster as usize)) {
            continue;
        }
        for glyph in &mut letter[1..] {
            glyph.starts_sweep = false;
        }
    }
}

/// The leftmost point of a glyph in whole 64ths of a pixel, before the glyph is
/// moved to a step.
fn leftmost(glyph: &PlacedOutline, projection: &RunProjection) -> f64 {
    let furthest = f64::from(MAX_PLACE);
    let matrix = projection.matrix(&glyph.place);
    let outline = glyph.outline.iter();
    let points = outline.flat_map(|outline| outline.whole().points());
    let columns = points.map(|&(x, y)| {
        let [x, _, depth] = matrix.apply((x.into(), y.into()));
        x / depth.max(LEAST_DEPTH)
    });
    columns
        .filter(|column| !column.is_nan())
        .map(|column| column.clamp(-furthest, furthest).round_ties_even())
        .fold(furthest, f64::min)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use tiny_skia::{PathBuilder, Point, Rect};

    use super::super::effects::RunEffects;
    use super::{start_at_letters, sweep_column, PlacedOutline, RunGlyph, RunProjection};
    use crate::pipeline::outline::{GlyphPlace, SourceOutline};
    use crate::pipeline::{RunView, TextEffect};

    /// A box, 10 by 8 pixels, `x` pixels from the start of its run.
    fn glyph(x: f32) -> RunGlyph {
        let rect = Rect::from_ltrb(0.0, -512.0, 640.0, 0.0).expect("rect");
        let outline = SourceOutline::new(&PathBuilder::from_rect(rect)).expect("outline");
        let place = GlyphPlace {
            scale: (1.0 / 64.0, 1.0 / 64.0),
            pen: Point::from_xy(x, 0.0),
            ..GlyphPlace::default()
        };
        RunGlyph {
            glyph: PlacedOutline {
                outline: Some(Arc::new(outline)),
                place,
            },
            backdrop: None,
            cluster: 0,
            starts_sweep: true,
        }
    }

    fn column(effects: &[TextEffect], glyphs: &[RunGlyph], aspect: f64, sung: f64) -> i32 {
        let view = RunView {
            origin: (20.0, 30.0),
            camera: 300.0,
            ..RunView::default()
        };
        let projection = RunProjection::new(&view, aspect, &RunEffects::with(effects));
        sweep_column(glyphs, &projection, sung)
    }

    #[test]
    fn a_sweep_starts_at_the_leftmost_point() {
        let glyphs = [glyph(5.0), glyph(-3.0)];
        assert_eq!(column(&[], &glyphs, 1.0, 0.0), 17);
        assert_eq!(column(&[], &glyphs, 1.0, 4.484375), 21);
        assert_eq!(column(&[], &glyphs, 1.0, 4.5), 22);
        assert_eq!(column(&[], &glyphs, 2.0, 4.5), 43);
        let turn = TextEffect::Rotation {
            x: 0.0,
            y: 0.0,
            z: 180.0,
        };
        assert_eq!(column(&[turn], &glyphs[..1], 1.0, 0.0), 5);
    }

    #[test]
    fn a_sweep_starts_at_the_first_glyphs_of_letters() {
        let start = |clusters: [u32; 4], after_tags: &[usize]| {
            let places = [9.0, 2.0, 4.0, -3.0].map(glyph);
            let mut glyphs: Vec<_> = clusters
                .into_iter()
                .zip(places)
                .map(|(cluster, glyph)| RunGlyph { cluster, ..glyph })
                .collect();
            start_at_letters(&mut glyphs, after_tags);
            column(&[], &glyphs, 1.0, 0.0) - 20
        };
        assert_eq!(start([0, 2, 4, 6], &[]), -3);
        assert_eq!(start([0, 2, 2, 2], &[0]), 2);
        assert_eq!(start([0, 0, 2, 2], &[0]), 2);
        assert_eq!(start([0, 0, 2, 2], &[]), 4);
        assert_eq!(start([0, 0, 2, 2], &[0, 2]), -3);
    }

    #[test]
    fn a_run_without_ink_is_split_far_away() {
        let mut space = glyph(0.0);
        space.glyph.outline = None;
        assert!(column(&[], &[space], 1.0, 9.0) > 4_000_000);
    }
}
