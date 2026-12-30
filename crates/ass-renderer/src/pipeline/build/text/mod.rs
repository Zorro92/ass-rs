//! Text-segment layout for the software pipeline: resolving style defaults,
//! per-run colours/alpha/fade, effects, and the positioned `TextData` layers.

#[cfg(feature = "nostd")]
use alloc::{boxed::Box, string::ToString, vec::Vec};
#[cfg(not(feature = "nostd"))]
use std::{boxed::Box, string::ToString, vec::Vec};

use ass_core::parser::Event;
use smallvec::SmallVec;

use super::{margins::Margins, OwnedStyle};
use crate::collision::BoundingBox;
use crate::pipeline::{text_segmenter::TextSegment, DrawPass, IntermediateLayer, TextData};
use crate::renderer::RenderContext;
use crate::utils::{EventTimes, FrameTime, RenderError};

mod border;
mod clip;
mod colors;
mod defaults;
mod effects;
mod event_room;
mod italic_end;
mod karaoke;
mod line_breaks;
mod line_measure;
mod opaque_box;
mod position;
mod reset_style;
mod rotation_origin;
mod run_font;
mod shadow_box;
mod style_runs;
mod trim;
mod types;
mod wrap;

use colors::{resolve_run_colors, split_into_logical_lines};
use italic_end::mark_italic_ends;
use karaoke::karaoke_effect;
use line_measure::LineMeasure;
use opaque_box::BoxedRun;
use reset_style::segment_style;
use rotation_origin::{set_rotation_centre, EventBox};
use run_font::RunFont;
use shadow_box::drop_shadow;
use style_runs::join_runs;
use trim::{has_visible_text, trim_spaces};
use types::RunCtx;

/// An event laid out where its tags and margins put it.
pub(super) struct EventLayout {
    pub(super) layers: Vec<IntermediateLayer>,
    /// Numpad alignment, which says which way the event may move.
    pub(super) alignment: u8,
    /// The room it takes up. `None` when it moves for no other event and no
    /// other event moves for it.
    pub(super) room: Option<BoundingBox>,
}

impl super::SoftwarePipeline {
    pub(super) fn process_text_segments(
        &mut self,
        mut segments: Vec<TextSegment>,
        event: &Event,
        style: Option<&OwnedStyle>,
        time: FrameTime,
        context: &RenderContext,
    ) -> Result<EventLayout, RenderError> {
        let mut all_layers = Vec::new();

        // Events are laid out in square pixels.
        let scales = self.scales(context);
        let scale = scales.square;

        // Resolve the style-derived defaults (font/size/colours/formatting) once.
        let defaults = self.resolve_text_defaults(style);
        // `\rName` segments take their unset overrides from the named style.
        let reset_styles = self.apply_reset_styles(&mut segments);
        // Every segment carries the tags that belong to the whole event.
        let event_tags = &segments[0].tags;
        let event_alignment = event_tags
            .formatting
            .alignment
            .unwrap_or(defaults.alignment);
        let org = event_tags.origin.map(|(x, y)| (x * scale.0, y * scale.1));
        // libass keeps the style of the last `\r` as the event's own.
        let end = &segments[segments.len() - 1];
        let end_style = segment_style(end, &reset_styles, style);
        let margins = Margins::resolve(event, end_style);
        let shadow_box = self.shadow_box(&end.tags, end_style, &defaults, context);
        let anchor = self.calculate_position_from_tags(
            event_tags,
            event,
            scale,
            time,
            event_alignment,
            margins,
        );
        let pos_anchor = event_tags.is_positioned().then_some(anchor);
        let is_pinned = event_tags.is_pinned();

        let transition = self.event_transition(event, time, context);
        let event_wrap_style = segments[0]
            .tags
            .formatting
            .wrap_style
            .unwrap_or(self.wrap_style);

        let now_ms = i64::from(EventTimes::of(event).elapsed_ms(time));
        let clip = segments[0].tags.clip.clone();
        let clip_shape = self.clip_shape(&segments[0].tags, scales.frame);

        for segment in &mut segments {
            let rotation_z = &mut segment.tags.font.rotation_z;
            rotation_z.get_or_insert(defaults.angle);
        }

        segments.retain(|segment| !segment.text.is_empty());

        let mut segments = join_runs(segments, style, &reset_styles, &defaults);
        mark_italic_ends(&mut segments, &defaults);

        if event_wrap_style != 2 {
            let available = (margins.band_width(self.play_res_x) * scale.0).max(1.0);
            self.wrap_lines(
                &mut segments,
                &defaults,
                scale,
                available,
                event_wrap_style != 1,
            )?;
        }

        let mut logical_lines = split_into_logical_lines(segments);
        logical_lines.iter_mut().for_each(trim_spaces);

        let measures: Vec<LineMeasure> = logical_lines
            .iter()
            .map(|line| self.measure_line(line, &defaults, scale))
            .collect();
        let block_height: f32 = measures.iter().map(|m| m.ascent + m.descent).sum();
        let block_width = measures.iter().map(|m| m.width).fold(0.0, f32::max);

        let run_ctx = RunCtx {
            context,
            scales,
            transition,
            clip,
            clip_shape,
        };
        let size = (block_width, block_height);
        let block = self.place_block(size, anchor, event_alignment, &run_ctx);
        let room = self.event_room(&logical_lines, &defaults, context, &block);

        let start = pos_anchor
            .is_none()
            .then_some(margins.left as f32 * scale.0);
        let mut line_top = measures
            .first()
            .map_or(block.top, |line| block.first_line_top(line.ascent));
        let mut event_box = EventBox::new(line_top, block_height);
        for (line_segments, measure) in logical_lines.into_iter().zip(measures) {
            let baseline = line_top + measure.ascent;
            line_top += measure.ascent + measure.descent;
            if !has_visible_text(&line_segments) {
                continue;
            }
            let line_left = block.line_left(measure.width, event_alignment, start);
            let mut pen_x = line_left;
            for segment in line_segments.into_iter().filter(|seg| !seg.text.is_empty()) {
                let tags = segment.tags.clone();
                let line_text = &segment.text;
                let segment_style = segment_style(&segment, &reset_styles, style);

                // Shape the text first to get dimensions for proper alignment
                let font = RunFont::resolve(&tags, &defaults, scale);
                let font_scale_x = tags.font.scale_x.unwrap_or(defaults.scale_x) / 100.0;
                let font_scale_y = tags.font.scale_y.unwrap_or(defaults.scale_y) / 100.0;

                let drawing = self.drawing_shape(&segment, defaults.scale(), scale);
                let shaped = match &drawing {
                    Some(shape) => shape.shaped(),
                    None => font.shape_run(&segment, &self.fonts)?,
                };
                if drawing.is_none() && font.flat {
                    pen_x += font.width(&shaped);
                    continue;
                }

                let font_size = if drawing.is_some() {
                    shaped.height
                } else {
                    font.size
                };

                // Resolve colours, alpha overrides, and fade for this run.
                let mut colors = resolve_run_colors(&tags, &defaults);
                let karaoke = tags.karaoke.and_then(|run| {
                    let rotation_z = tags.font.rotation_z.unwrap_or(0.0);
                    karaoke_effect(run, now_ms, rotation_z, &mut colors)
                });

                // As in libass, letter spacing does not apply to drawings.
                let (spacing, run_width) = match &drawing {
                    Some(shape) => (0.0, shape.advance),
                    None => (font.spacing, font.width(&shaped)),
                };

                // Create text layer
                let mut layer = TextData {
                    event: 0,
                    fill_pass: DrawPass::Fill,
                    text: line_text.to_string(),
                    font_family: font.family.to_string(),
                    font_size,
                    color: colors.fill,
                    x: pen_x,
                    y: baseline - shaped.baseline,
                    shift: 0,
                    pixel_aspect: scales.aspect,
                    effects: SmallVec::new(),
                    spacing,
                    spaced: font.is_spaced(),
                    kerning: defaults.kerning,
                    language: defaults.language,
                    border_under_fill: colors.border_under_fill,
                    shadow_under_fill: colors.shadow_under_fill,
                    drawing: drawing.map(Box::new),
                };

                // Add effects (formatting, outline/shadow/blur, rotation, shear,
                // scale, clip).
                let border = self.run_border(
                    &tags,
                    segment_style,
                    &defaults,
                    &run_ctx,
                    (colors.outline, colors.shadow),
                );
                self.push_text_effects(&mut layer, &tags, &border, &run_ctx, &defaults);
                if border.boxed {
                    let run = BoxedRun {
                        text: &layer,
                        shaped: &shaped,
                        border: &border,
                        stretch: font.stretch,
                        font_scale: (font_scale_x, font_scale_y),
                    };
                    all_layers.extend(run.box_layer().map(IntermediateLayer::Text));
                }
                Self::fit_effects_to_drawing(&mut layer, (font_scale_x, font_scale_y));

                layer.effects.extend(karaoke);

                // The next run on the line starts where this one ends.
                pen_x += run_width;
                all_layers.push(IntermediateLayer::Text(layer));
            }
            event_box.include(line_left, pen_x);
        }

        if let Some(centre) = org
            .or(pos_anchor.filter(|_| transition.is_none()))
            .or_else(|| event_box.alignment_point(event_alignment))
        {
            set_rotation_centre(&mut all_layers, centre);
        }
        if let Some(shadow_box) = shadow_box {
            all_layers.iter_mut().for_each(drop_shadow);
            let layer = room.and_then(|room| shadow_box.layer(&room, context));
            all_layers.splice(0..0, layer.map(IntermediateLayer::Text));
        }
        Ok(EventLayout {
            layers: all_layers,
            alignment: event_alignment,
            room: room.filter(|_| !is_pinned && transition.is_none()),
        })
    }
}
