//! Core text shaping into glyphs using rustybuzz.

#[cfg(feature = "nostd")]
use alloc::{string::ToString, vec, vec::Vec};

use core::ops::Range;

use crate::pipeline::font_set::FontSet;
use crate::utils::RenderError;
use rustybuzz::Direction;

use super::bidi::{single_runs, visual_runs, DirectionalRun};
use super::charmap::Charmap;
use super::face_runs::face_runs;
use super::faces::LoadedFace;
use super::font_select::{find_font, find_font_for_char};
use super::ink::ink_extents;
use super::script_runs::{script_runs, script_runs_from};
use super::sized_face::{RunFeatures, SizedFace, TextPiece};
use super::vertical::is_vertical_family;
use super::{GlyphSize, RunText, ShapeStyle, ShapedText, TextFlow};

/// Shape text into glyphs
pub fn shape_text(
    text: &str,
    font_family: &str,
    size: impl Into<GlyphSize>,
    fonts: &FontSet,
) -> Result<ShapedText, RenderError> {
    shape_text_with_style(text, font_family, size, ShapeStyle::default(), fonts)
}

/// Shape text with style, caching the result per thread keyed by
/// (fonts, text, font, size, style).
///
/// Avoids re-shaping the same run within a frame — the pipeline shapes for layout
/// and the backend re-shapes for rasterization — and across frames for content
/// whose glyphs do not change (e.g. transform-animated or karaoke text).
pub fn shape_text_cached<'t>(
    text: impl Into<RunText<'t>>,
    font_family: &str,
    size: impl Into<GlyphSize>,
    style: ShapeStyle,
    fonts: &FontSet,
) -> Result<ShapedText, RenderError> {
    #[cfg(not(feature = "nostd"))]
    {
        use ahash::AHashMap;
        use std::cell::RefCell;
        // (font set, text, what is around it, font family, font size bits, style)
        type ShapeCacheKey = (u64, String, Option<TextFlow>, String, [u64; 2], ShapeStyle);
        thread_local! {
            static CACHE: RefCell<AHashMap<ShapeCacheKey, ShapedText>> = RefCell::new(AHashMap::new());
        }
        let (text, size) = (text.into(), size.into());
        let key = (
            fonts.id(),
            text.text.to_string(),
            text.flow.cloned(),
            font_family.to_string(),
            size.key(),
            style,
        );
        if let Some(shaped) = CACHE.with(|c| c.borrow().get(&key).cloned()) {
            return Ok(shaped);
        }
        let shaped = shape_text_with_style(text, font_family, size, style, fonts)?;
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
        shape_text_with_style(text, font_family, size, style, fonts)
    }
}

/// Shape text with style options.
///
/// Each character is drawn from the first font that has it, as libass picks
/// fonts: the requested family, then the default family, then a system
/// fallback font. Runs of one face and script are shaped together, in bidi
/// display order. A piece of a text whose direction was worked out as a whole
/// is in one direction, and letter spacing doesn't take its letters apart.
/// A family starting with `@` lays its glyphs out for vertical text (see
/// `vertical`).
pub fn shape_text_with_style<'t>(
    text: impl Into<RunText<'t>>,
    font_family: &str,
    size: impl Into<GlyphSize>,
    style: ShapeStyle,
    fonts: &FontSet,
) -> Result<ShapedText, RenderError> {
    let RunText { text, flow } = text.into();
    let size = size.into();
    let ShapeStyle { weight, italic, .. } = style;
    let is_apart = style.spaced && flow.is_none();
    let font_database = fonts.database();
    let primary = LoadedFace::load(
        font_database,
        find_font(fonts, font_family, weight, italic)?,
    )?;
    let runs = {
        let face = primary.ttf()?;
        let charmap = Charmap::of(&face);
        face_runs(
            text,
            is_apart,
            primary.id,
            |ch| charmap.glyph(&face, ch).is_some(),
            |id, ch| LoadedFace::load(font_database, id).is_ok_and(|face| face.has(ch)),
            |ch| find_font_for_char(fonts, font_family, weight, italic, ch),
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
        .map(|face| SizedFace::new(face, size, style))
        .collect::<Result<Vec<_>, _>>()?;

    let vertical = is_vertical_family(font_family);
    let with = RunFeatures {
        features: style.features(vertical, is_apart),
        vertical,
        language: style.language,
        flow,
    };
    let scripts = match flow {
        Some(flow) => script_runs_from(text, flow.script()),
        None => script_runs(text),
    };
    let mut glyphs = Vec::new();
    let mut cursor = (0.0, 0.0);
    let directions = match flow {
        Some(flow) => vec![(0..text.len(), flow.direction())],
        None => directional_runs(text, is_apart),
    };
    for (range, direction) in directions {
        let mut pieces = Vec::new();
        for script in &scripts {
            let Some(range) = overlap(&range, &script.range) else {
                continue;
            };
            pieces.extend(runs.iter().filter_map(|run| {
                let piece = TextPiece {
                    range: overlap(&range, &run.range)?,
                    direction,
                    script: script.script,
                };
                Some((piece, run.face))
            }));
        }
        if direction == Direction::RightToLeft {
            pieces.reverse();
        }
        for (piece, id) in pieces {
            let face = faces.iter().find(|face| face.id == id).unwrap_or(&faces[0]);
            face.shape_run(text, &piece, &with, &mut glyphs, &mut cursor);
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
    let (ink_min, ink_max) = ink_extents(&glyphs).unwrap_or((0.0, width));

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

/// The part of `a` that lies in `b`, if any.
fn overlap(a: &Range<usize>, b: &Range<usize>) -> Option<Range<usize>> {
    let range = a.start.max(b.start)..a.end.min(b.end);
    (!range.is_empty()).then_some(range)
}

/// The text's directional runs in display order. With letter spacing
/// (`spaced`) each character is a run.
fn directional_runs(text: &str, spaced: bool) -> Vec<(Range<usize>, Direction)> {
    let runs = if spaced {
        single_runs(text)
    } else {
        visual_runs(text)
    };
    let with_direction = |run: DirectionalRun| {
        let direction = if run.rtl {
            Direction::RightToLeft
        } else {
            Direction::LeftToRight
        };
        (run.range, direction)
    };
    runs.into_iter().map(with_direction).collect()
}
