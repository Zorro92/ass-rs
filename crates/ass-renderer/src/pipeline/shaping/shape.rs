//! Core text shaping into glyphs using harfrust.

#[cfg(feature = "nostd")]
use alloc::{string::ToString, vec, vec::Vec};

use core::ops::Range;

use crate::pipeline::font_set::FontSet;
use crate::utils::RenderError;
use fontdb::ID as FontId;
use harfrust::{Buffer, Direction};

use super::bidi::{single_runs, visual_runs, DirectionalRun};
use super::charmap::Charmap;
use super::face_runs::{face_runs, FaceRun};
use super::faces::LoadedFace;
use super::font_select::{find_font, find_font_for_char};
use super::ink::ink_extents;
use super::script_runs::{script_runs, script_runs_from, ScriptRun};
use super::shape_key::ShapeKey;
use super::shaped_run::{FaceHeight, RunGlyphs, ShapedRun};
use super::sized_face::{RunFeatures, SizedFace, TextPiece};
use super::text_flow::PieceFlow;
use super::vertical::{cut_turns, is_vertical_family, turns};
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

/// Shape text with style, or take it from the texts that were shaped with
/// `fonts` before.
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
    shared_text(text, font_family, size, style, fonts).map(RunGlyphs::into_owned)
}

/// Share a whole run between layout and drawing.
pub(crate) fn shared_text<'t>(
    text: impl Into<RunText<'t>>,
    font_family: &str,
    size: impl Into<GlyphSize>,
    style: ShapeStyle,
    fonts: &FontSet,
) -> Result<RunGlyphs, RenderError> {
    let (text, size) = (text.into(), size.into());
    let key = ShapeKey {
        text: text.whole,
        flow: text.flow,
        family: font_family,
        size: size.key(),
        style,
    };
    let shape = || shape_run(&text, font_family, size, style, fonts);
    let run = fonts.shaped().get_or_shape(key, shape)?;
    Ok(if text.part == (0..text.whole.len()) {
        RunGlyphs::Whole(run)
    } else {
        RunGlyphs::Owned(run.part(&text))
    })
}

/// Shape text with style options.
///
/// Each character is drawn from the first font that has it, as libass picks
/// fonts: the requested family, then the default family, then a system
/// fallback font. Runs of one face and script are shaped together and put in bidi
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
    let text = text.into();
    let run = shape_run(&text, font_family, size.into(), style, fonts)?;
    Ok(if text.part == (0..text.whole.len()) {
        run.whole
    } else {
        run.part(&text)
    })
}

/// Shape the whole run that `text` is a part of.
pub(super) fn shape_run(
    text: &RunText<'_>,
    font_family: &str,
    size: GlyphSize,
    style: ShapeStyle,
    fonts: &FontSet,
) -> Result<ShapedRun, RenderError> {
    let RunText {
        whole: text, flow, ..
    } = *text;
    let ShapeStyle { weight, italic, .. } = style;
    let piece = flow.and_then(TextFlow::piece);
    let is_apart = style.spaced && piece.is_none();
    let primary = LoadedFace::load(fonts, find_font(fonts, font_family, weight, italic)?)?;
    let vertical = is_vertical_family(font_family);
    let mut scripts = match flow {
        Some(flow) => script_runs_from(text, flow.script()),
        None => script_runs(text),
    };
    let mut follows = piece.and_then(PieceFlow::follows);
    if vertical {
        scripts = cut_turns(scripts, text);
        follows = follows.filter(|&before| text.starts_with(|ch| turns(ch) == turns(before)));
    }
    let runs = {
        let font = primary.shaping_font(fonts)?;
        let starts_script = |start| scripts.iter().skip(1).any(|run| run.range.start == start);
        let charmap = Charmap::of(&font.rules.tables());
        let fallback = |ch| {
            fonts.added().face(
                (font_family.into(), weight, italic),
                |id| LoadedFace::load(fonts, id).is_ok_and(|face| face.has(ch)),
                || find_font_for_char(fonts, font_family, weight, italic, ch),
            )
        };
        face_runs(
            text,
            follows,
            |start| is_apart || starts_script(start),
            primary.id,
            |ch| charmap.glyph(ch).is_some(),
            fallback,
        )
    };
    let mut loaded = vec![primary];
    for run in &runs {
        if !loaded.iter().any(|face| face.id == run.face) {
            loaded.push(LoadedFace::load(fonts, run.face)?);
        }
    }
    let faces = loaded
        .iter()
        .map(|face| SizedFace::new(fonts, face, size, style))
        .collect::<Result<Vec<_>, _>>()?;

    let with = RunFeatures {
        features: style.features(vertical),
        turns: vertical.then(|| fonts.turned().of((font_family.into(), weight, italic))),
        language: style.language,
        piece,
    };
    let face_of = |id| faces.iter().find(|face| face.id == id).unwrap_or(&faces[0]);
    let mut glyphs = Vec::new();
    let mut cursor = (0.0, 0.0);
    let directions = match piece {
        Some(piece) => vec![(0..text.len(), piece.direction())],
        None => directional_runs(text, is_apart),
    };
    let is_mixed = piece.is_none()
        && !is_apart
        && directions
            .iter()
            .any(|(_, direction)| *direction == Direction::RightToLeft);
    let pieces = displayed_pieces(directions, &scripts, &runs);
    for (face, piece, shaped) in &shape_as_read(text, pieces, &with, face_of)? {
        face.place(text, piece, shaped, vertical, &mut glyphs, &mut cursor);
    }
    let width = cursor.0;

    // `height` is the ascent+descent box (Windows metrics) of the faces used,
    // matching libass, which takes each line's ascent and descent from the
    // faces of its glyphs; the line-to-line advance is computed in the pipeline.
    let heights: Vec<FaceHeight> = runs
        .into_iter()
        .map(|run| {
            let face = face_of(run.face);
            FaceHeight {
                range: run.range,
                ascent: face.ascent,
                descent: face.descent,
            }
        })
        .collect();
    let (ascent, descent) = heights
        .iter()
        .map(|face| (face.ascent, face.descent))
        .reduce(|a, b| (a.0.max(b.0), a.1.min(b.1)))
        .unwrap_or((faces[0].ascent, faces[0].descent));
    let (ink_min, ink_max) = ink_extents(&glyphs).unwrap_or((0.0, width));

    let whole = ShapedText {
        width,
        height: ascent - descent,
        baseline: ascent,
        font_size: faces[0].em_size,
        glyphs,
        ascent,
        descent,
        ink_min,
        ink_max,
    };
    Ok(ShapedRun {
        whole,
        heights,
        is_mixed,
    })
}

/// The parts of a text that are each in one of its `directions` and `scripts` and
/// one of the faces of its `runs`, from left to right on screen.
fn displayed_pieces(
    directions: Vec<(Range<usize>, Direction)>,
    scripts: &[ScriptRun],
    runs: &[FaceRun],
) -> Vec<(TextPiece, FontId)> {
    let mut displayed = Vec::new();
    for (range, direction) in directions {
        let start = displayed.len();
        for script in scripts {
            let Some(range) = overlap(&range, &script.range) else {
                continue;
            };
            displayed.extend(runs.iter().filter_map(|run| {
                let piece = TextPiece {
                    range: overlap(&range, &run.range)?,
                    direction,
                    script: script.script,
                };
                Some((piece, run.face))
            }));
        }
        if direction == Direction::RightToLeft {
            displayed[start..].reverse();
        }
    }
    displayed
}

/// The faces and the glyphs of the `displayed` pieces of `text`. They are shaped in
/// the order in which they are read, as in libass.
fn shape_as_read<'f, 'd: 'f>(
    text: &str,
    displayed: Vec<(TextPiece, FontId)>,
    with: &RunFeatures<'_>,
    face_of: impl Fn(FontId) -> &'f SizedFace<'d>,
) -> Result<Vec<(&'f SizedFace<'d>, TextPiece, Buffer)>, RenderError> {
    let mut pieces: Vec<_> = displayed.into_iter().enumerate().collect();
    pieces.sort_unstable_by_key(|(_, (piece, _))| piece.range.start);
    let shape = |(place, (piece, id))| {
        let face = face_of(id);
        let shaped = face.shape(text, &piece, with)?;
        Ok((place, (face, piece, shaped)))
    };
    let shaped = pieces.into_iter().map(shape);
    let mut shaped = shaped.collect::<Result<Vec<_>, RenderError>>()?;
    shaped.sort_unstable_by_key(|(place, _)| *place);
    Ok(shaped.into_iter().map(|(_, piece)| piece).collect())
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
        visual_runs(text, 0..text.len())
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
