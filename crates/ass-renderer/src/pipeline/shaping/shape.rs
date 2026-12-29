//! Core text shaping into glyphs using rustybuzz.

#[cfg(feature = "nostd")]
use alloc::{string::ToString, vec, vec::Vec};

use core::ops::Range;

use crate::utils::RenderError;
use fontdb::Database as FontDatabase;
use rustybuzz::Direction;

use super::charmap::Charmap;
use super::face_runs::face_runs;
use super::faces::LoadedFace;
use super::font_select::{find_font, find_font_for_char, has_glyph};
use super::sized_face::{ink_extents, RunFeatures, SizedFace};
use super::vertical::is_vertical_family;
use super::{ShapeStyle, ShapedText};

/// Shape text into glyphs
pub fn shape_text(
    text: &str,
    font_family: &str,
    font_size: f32,
    font_database: &FontDatabase,
) -> Result<ShapedText, RenderError> {
    shape_text_with_style(
        text,
        font_family,
        font_size,
        ShapeStyle::default(),
        font_database,
    )
}

/// Shape text with style, caching the result per thread keyed by
/// (text, font, size, style).
///
/// Avoids re-shaping the same run within a frame — the pipeline shapes for layout
/// and the backend re-shapes for rasterization — and across frames for content
/// whose glyphs do not change (e.g. transform-animated or karaoke text). The
/// shaped result depends only on the font outlines, so it is valid across the
/// pipeline's and backend's (equivalent) system-font databases.
pub fn shape_text_cached(
    text: &str,
    font_family: &str,
    font_size: f32,
    style: ShapeStyle,
    font_database: &FontDatabase,
) -> Result<ShapedText, RenderError> {
    #[cfg(not(feature = "nostd"))]
    {
        use std::cell::RefCell;
        use std::collections::HashMap;
        // (text, font family, font size bits, style)
        type ShapeCacheKey = (String, String, u32, ShapeStyle);
        thread_local! {
            static CACHE: RefCell<HashMap<ShapeCacheKey, ShapedText>> = RefCell::new(HashMap::new());
        }
        let key = (
            text.to_string(),
            font_family.to_string(),
            font_size.to_bits(),
            style,
        );
        if let Some(shaped) = CACHE.with(|c| c.borrow().get(&key).cloned()) {
            return Ok(shaped);
        }
        let shaped = shape_text_with_style(text, font_family, font_size, style, font_database)?;
        CACHE.with(|c| {
            let mut map = c.borrow_mut();
            // Bound memory: drop the whole cache if it grows large (re-shaping a
            // cold entry is cheap next to the hot-path savings).
            if map.len() >= 8192 {
                map.clear();
            }
            map.insert(key, shaped.clone());
        });
        Ok(shaped)
    }
    #[cfg(feature = "nostd")]
    {
        shape_text_with_style(text, font_family, font_size, style, font_database)
    }
}

/// Shape text with style options.
///
/// Each character is drawn from the first font that has it, as libass picks
/// fonts: the requested family, then the default family, then a system
/// fallback font. Runs of one face are shaped together, in bidi display order.
/// A family starting with `@` lays its glyphs out for vertical text (see
/// `vertical`).
pub fn shape_text_with_style(
    text: &str,
    font_family: &str,
    font_size: f32,
    style: ShapeStyle,
    font_database: &FontDatabase,
) -> Result<ShapedText, RenderError> {
    let ShapeStyle { bold, italic, .. } = style;
    let primary = LoadedFace::load(
        font_database,
        find_font(font_database, font_family, bold, italic)?,
    )?;
    let runs = {
        let face = primary.ttf()?;
        let charmap = Charmap::of(&face);
        face_runs(
            text,
            primary.id,
            |ch| charmap.glyph(&face, ch).is_some(),
            |id, ch| has_glyph(font_database, id, Some(ch)),
            |ch| find_font_for_char(font_database, font_family, bold, italic, ch),
        )
    };
    let mut loaded = vec![primary];
    for run in &runs {
        if !loaded.iter().any(|face| face.id == run.face) {
            loaded.push(LoadedFace::load(font_database, run.face)?);
        }
    }
    let faces = loaded
        .iter()
        .map(|face| SizedFace::new(face, font_size))
        .collect::<Result<Vec<_>, _>>()?;

    let vertical = is_vertical_family(font_family);
    let with = RunFeatures {
        features: style.features(vertical),
        vertical,
    };
    let mut glyphs = Vec::new();
    let mut cursor = (0.0, 0.0);
    for (range, direction) in directional_runs(text) {
        let mut pieces: Vec<_> = runs
            .iter()
            .filter_map(|run| {
                let start = run.range.start.max(range.start);
                let end = run.range.end.min(range.end);
                (start < end).then_some((start..end, run.face))
            })
            .collect();
        if direction == Some(Direction::RightToLeft) {
            pieces.reverse();
        }
        for (piece, id) in pieces {
            let face = faces.iter().find(|face| face.id == id).unwrap_or(&faces[0]);
            let offset = u32::try_from(piece.start).unwrap_or(u32::MAX);
            face.shape_run(
                &text[piece],
                direction,
                offset,
                &with,
                &mut glyphs,
                &mut cursor,
            );
        }
    }
    let width = cursor.0;

    // `height` is the ascent+descent box (Windows metrics) of the faces used,
    // matching libass, which takes each line's ascent and descent from the
    // faces of its glyphs; the line-to-line advance is computed in the pipeline.
    let used = || {
        faces
            .iter()
            .filter(|face| runs.is_empty() || runs.iter().any(|run| run.face == face.id))
    };
    let ascent = used()
        .map(|face| face.ascent)
        .fold(f32::NEG_INFINITY, f32::max);
    let descent = used()
        .map(|face| face.descent)
        .fold(f32::INFINITY, f32::min);
    let (ink_min, ink_max) = ink_extents(&glyphs, &faces).unwrap_or((0.0, width));

    Ok(ShapedText {
        width,
        height: ascent - descent,
        baseline: ascent,
        font_size: faces[0].em_size,
        glyphs,
        ascent,
        descent,
        ink_min,
        ink_max,
    })
}

/// The text's directional runs in display order: one run in the guessed
/// direction for text without right-to-left characters, else the bidi runs.
fn directional_runs(text: &str) -> Vec<(Range<usize>, Option<Direction>)> {
    super::bidi::visual_runs(text).map_or_else(
        || vec![(0..text.len(), None)],
        |runs| {
            runs.into_iter()
                .map(|run| {
                    let direction = if run.rtl {
                        Direction::RightToLeft
                    } else {
                        Direction::LeftToRight
                    };
                    (run.range, Some(direction))
                })
                .collect()
        },
    )
}
