//! The font a run is shaped with and the width it takes up, resolved from its
//! tags and the event's defaults. Wrapping, measuring and layout all use it,
//! so they agree on a run's size.

use super::types::TextDefaults;
use super::Scales;
use crate::pipeline::font_set::FontSet;
use crate::pipeline::shaping::{
    shape_text_cached, GlyphSize, RunText, ShapeStyle, ShapedGlyph, ShapedText, TextLines,
};
use crate::pipeline::tag_processor::ProcessedTags;
use crate::pipeline::text_segmenter::TextSegment;
use crate::utils::{to_64ths, RenderError};

/// Family, size and style of a run's font, and its horizontal layout.
pub(super) struct RunFont<'a> {
    pub(super) family: &'a str,
    /// Font size in frame pixels, scaled by `\fscx` and `\fscy`.
    pub(super) size: GlyphSize,
    pub(super) style: ShapeStyle,
    /// Letter spacing in frame pixels, scaled by `\fscx`.
    pub(super) spacing: f32,
    /// `\fscx` and `\fscy` as fractions, the way libass gets them back from the
    /// size of the glyphs.
    pub(super) scale: (f64, f64),
}

impl<'a> RunFont<'a> {
    /// The font of a run with `tags`. As in libass, the height of the frame
    /// scales font sizes on both axes and its width scales the letter spacing,
    /// which `\fscx` stretches too; as drawn, that is a whole number of 64ths
    /// of a pixel.
    pub(super) fn resolve(
        tags: &'a ProcessedTags,
        defaults: &TextDefaults<'a>,
        scales: &Scales,
    ) -> Self {
        let scale_x = tags.font.scale_x.unwrap_or(defaults.scale_x);
        let scale_y = tags.font.scale_y.unwrap_or(defaults.scale_y);
        let size = tags.font.size.unwrap_or(defaults.font_size_base).abs();
        let size = scales.down(size);
        let spacing = tags.font.spacing.unwrap_or(defaults.spacing);
        let spacing = scales.across(spacing);
        let of_glyphs = |scale: f64| {
            if size == 0.0 {
                scale
            } else {
                scale * size * (1.0 / size)
            }
        };
        Self {
            family: tags.font.name.as_deref().unwrap_or(defaults.font_name),
            size: GlyphSize::scaled(size, (scale_x, scale_y)),
            style: ShapeStyle {
                weight: tags.formatting.bold.unwrap_or(defaults.bold).weight(),
                italic: tags.formatting.italic.unwrap_or(defaults.italic),
                kerning: defaults.kerning,
                language: defaults.language,
                spaced: spacing != 0.0,
                lines: TextLines {
                    underline: tags.formatting.underline.unwrap_or(defaults.underline),
                    strikeout: tags.formatting.strikeout.unwrap_or(defaults.strikeout),
                },
            },
            spacing: to_64ths(spacing * scale_x) as f32,
            scale: (of_glyphs(scale_x), of_glyphs(scale_y)),
        }
    }

    /// Whether there is letter spacing, however little.
    pub(super) fn is_spaced(&self) -> bool {
        self.style.spaced
    }

    /// Shape `text` with this font.
    pub(super) fn shape<'t>(
        &self,
        text: impl Into<RunText<'t>>,
        fonts: &FontSet,
    ) -> Result<ShapedText, RenderError> {
        shape_text_cached(text, self.family, self.size, self.style, fonts)
    }

    /// Shape the text of `run`, with room for the slant of its last letter
    /// where upright text follows.
    pub(super) fn shape_run(
        &self,
        run: &TextSegment,
        fonts: &FontSet,
    ) -> Result<ShapedText, RenderError> {
        let flow = run.piece.as_ref().map(|piece| &piece.flow);
        let mut shaped = self.shape(RunText::new(&run.text, flow), fonts)?;
        if let Some(letter) = run.roomy_letter {
            shaped.make_room_for_letter(letter, self.spacing);
        }
        Ok(shaped)
    }

    /// The glyph that the character `ch` has by itself, which is part of the
    /// letter that starts with `whole`.
    pub(super) fn part(
        &self,
        whole: &ShapedGlyph,
        ch: char,
        fonts: &FontSet,
    ) -> Result<ShapedGlyph, RenderError> {
        whole.of_part(ch, self.style, fonts)
    }

    /// The width `shaped` takes up on its line.
    pub(super) fn width(&self, shaped: &ShapedText) -> f32 {
        shaped.spaced_width(self.spacing)
    }

    /// The leftmost start and the rightmost end of a letter of `shaped`.
    pub(super) fn letter_span(&self, shaped: &ShapedText) -> Option<(f32, f32)> {
        shaped.letter_span(self.spacing)
    }
}

impl super::super::SoftwarePipeline {
    /// Shape `runs` in the order of the text. Whatever they are shaped for in
    /// another order later on, their fonts have got the faces that draw what
    /// they lack by then, and in the order that libass adds them in.
    pub(super) fn add_faces(
        &self,
        runs: &[TextSegment],
        defaults: &TextDefaults,
        scales: &Scales,
    ) -> Result<(), RenderError> {
        for run in runs.iter().filter(|run| !run.is_drawing()) {
            RunFont::resolve(&run.tags, defaults, scales).shape_run(run, &self.fonts)?;
        }
        Ok(())
    }
}
