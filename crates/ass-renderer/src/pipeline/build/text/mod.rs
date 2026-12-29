//! Text-segment layout for the software pipeline: resolving style defaults,
//! per-run colours/alpha/fade, effects, and the positioned `TextData` layers.

#[cfg(feature = "nostd")]
use alloc::{string::ToString, vec::Vec};
#[cfg(not(feature = "nostd"))]
use std::{string::ToString, vec::Vec};

use ass_core::parser::Event;
use smallvec::SmallVec;

use super::OwnedStyle;
use crate::collision::BoundingBox;
use crate::pipeline::{
    tag_processor::KaraokeStyle, text_segmenter::TextSegment, IntermediateLayer, TextData,
    TextEffect,
};
use crate::renderer::RenderContext;
use crate::utils::RenderError;

mod border;
mod clip;
mod colors;
mod defaults;
mod effects;
mod event_room;
mod line_measure;
mod opaque_box;
mod position;
mod reset_style;
mod rotation_origin;
mod run_font;
mod trim;
mod types;
mod wrap;

use colors::{resolve_run_colors, split_into_logical_lines, RunColors};
use line_measure::LineMeasure;
use opaque_box::{BoxLayers, BoxedRun};
use rotation_origin::{set_rotation_centre, EventBox};
use run_font::RunFont;
use trim::{has_visible_text, trim_spaces};
use types::{LineLayout, Pen, RunCtx};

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
        time_cs: u32,
        context: &RenderContext,
    ) -> Result<EventLayout, RenderError> {
        let mut all_layers = Vec::new();
        let mut boxes = BoxLayers::default();

        // Calculate scaling factors for sizes
        let scale_x = context.width() as f32 / self.play_res_x;
        let scale_y = context.height() as f32 / self.play_res_y;

        // Resolve the style-derived defaults (font/size/colours/formatting) once.
        let defaults = self.resolve_text_defaults(style, scale_y);
        // `\rName` segments take their unset overrides from the named style.
        let reset_styles = self.apply_reset_styles(&mut segments);
        // Every segment carries the tags that belong to the whole event.
        let event_tags = &segments[0].tags;
        let event_alignment = event_tags
            .formatting
            .alignment
            .unwrap_or(defaults.alignment);
        let org = event_tags.origin.map(|(x, y)| (x * scale_x, y * scale_y));
        let pos_anchor = event_tags.is_positioned().then(|| {
            self.calculate_position_from_tags(
                event_tags,
                event,
                context,
                time_cs,
                defaults.alignment,
            )
        });
        let is_pinned = event_tags.is_pinned();
        let mut event_box = EventBox::default();

        let transition = self.event_transition(event, time_cs, context);
        let event_wrap_style = segments[0]
            .tags
            .formatting
            .wrap_style
            .unwrap_or(self.wrap_style);

        let start_cs = event.start_time_cs().unwrap_or(0);
        let end_cs = event.end_time_cs().unwrap_or(u32::MAX);
        let clip = segments[0].tags.clip_at(
            time_cs.saturating_sub(start_cs).saturating_mul(10),
            end_cs.saturating_sub(start_cs).saturating_mul(10),
            (self.play_res_x, self.play_res_y),
        );
        let clip_shape = self.clip_shape(&segments[0].tags, (scale_x, scale_y));

        // Restructure segments into logical lines
        let mut logical_lines = split_into_logical_lines(segments);

        // Width-based auto-wrap. WrapStyle 2 disables width wrapping entirely (only
        // explicit \N breaks, already split into logical_lines). WrapStyle 1 wraps
        // greedily with no balancing; 0/3 balance the lines (libass smart wrapping).
        if event_wrap_style != 2 {
            let margins = super::margins::Margins::resolve(event, style);
            let available = (margins.band_width(self.play_res_x) * scale_x).max(1.0);
            let balance = event_wrap_style != 1;
            let mut wrapped: Vec<Vec<TextSegment>> = Vec::with_capacity(logical_lines.len());
            for line in logical_lines {
                wrapped.extend(self.wrap_segments(
                    &line,
                    &defaults,
                    (scale_x, scale_y),
                    available,
                    balance,
                ));
            }
            logical_lines = wrapped;
        }

        logical_lines.iter_mut().for_each(trim_spaces);

        let default_colors = (
            defaults.primary_color,
            defaults.secondary_color,
            defaults.outline_color,
            defaults.back_color,
        );
        for segment in logical_lines.iter_mut().flatten() {
            segment.tags.font.rotation_z.get_or_insert(defaults.angle);
            self.apply_transform_animations(
                &mut segment.tags,
                start_cs,
                end_cs,
                time_cs,
                default_colors,
                defaults.font_size_base,
            );
        }
        let measures: Vec<LineMeasure> = logical_lines
            .iter()
            .map(|line| self.measure_line(line, &defaults, (scale_x, scale_y)))
            .collect();
        let block_height: f32 = measures.iter().map(|m| m.ascent + m.descent).sum();
        let block_width = measures.iter().map(|m| m.width).fold(0.0, f32::max);
        let mut line_top = 0.0;

        let room = if is_pinned || transition.is_some() {
            None
        } else {
            let (x, y) = self.calculate_position_from_alignment(event_alignment, event, context);
            let size = (block_width, block_height);
            let corner = self.apply_alignment_offset(x, y, size.0, size.1, event_alignment);
            self.event_room(&logical_lines, &defaults, context, corner, size)
        };

        let run_ctx = RunCtx {
            event,
            context,
            time_cs,
            scale_x,
            scale_y,
            transition,
            clip,
            clip_shape,
        };

        for (line_segments, measure) in logical_lines.into_iter().zip(measures) {
            let mut pen = Pen {
                current_x: 0.0,
                needs_initial_position: true,
            };
            let mut karaoke_accumulated_time = 0u32; // Track cumulative karaoke time for this line

            let layout = LineLayout {
                line_width: measure.width,
                block_height,
                block_width,
                line_top,
                line_ascent: measure.ascent,
            };

            let line_is_visible = has_visible_text(&line_segments);
            for segment in line_segments.into_iter().filter(|seg| !seg.text.is_empty()) {
                let tags = segment.tags.clone();
                let line_text = &segment.text;
                let segment_style = tags
                    .reset
                    .as_deref()
                    .and_then(|name| reset_styles.iter().find(|s| s.name == name))
                    .or(style);

                // Shape the text first to get dimensions for proper alignment
                let font = RunFont::resolve(&tags, &defaults, (scale_x, scale_y));
                let font_scale_x = tags.font.scale_x.unwrap_or(defaults.scale_x) / 100.0;
                let font_scale_y = tags.font.scale_y.unwrap_or(defaults.scale_y) / 100.0;

                let drawing = self.drawing_shape(
                    line_text,
                    &tags,
                    (font_scale_x * 100.0, font_scale_y * 100.0),
                    (scale_x, scale_y),
                );
                if drawing.is_none() && tags.drawing_mode.is_some_and(|level| level > 0) {
                    continue;
                }
                let shaped = match &drawing {
                    Some(shape) => shape.shaped(),
                    None => font.shape(line_text, &self.font_database)?,
                };

                // Calculate position for this segment
                let (segment_x, segment_y) = self.position_segment(
                    &tags,
                    &shaped,
                    &layout,
                    &mut pen,
                    &run_ctx,
                    defaults.alignment,
                );

                let font_size = if drawing.is_some() {
                    shaped.height
                } else {
                    font.size
                };

                // Resolve colours, alpha overrides, and fade for this run.
                let RunColors {
                    fill: color,
                    outline: outline_color,
                    shadow: shadow_color,
                    border_under_fill,
                    shadow_under_fill,
                } = resolve_run_colors(&tags, &defaults, &run_ctx);

                // As in libass, letter spacing does not apply to drawings.
                let (spacing, run_width) = match &drawing {
                    Some(shape) => (0.0, shape.advance),
                    None => (font.spacing, font.width(&shaped)),
                };

                // Create text layer
                let mut layer = TextData {
                    text: line_text.to_string(),
                    font_family: font.family.to_string(),
                    font_size,
                    color,
                    x: segment_x,
                    y: segment_y,
                    effects: SmallVec::new(),
                    spacing,
                    kerning: defaults.kerning,
                    border_under_fill,
                    shadow_under_fill,
                    drawing,
                };

                // Add effects (formatting, outline/shadow/blur, rotation, shear,
                // scale, clip).
                let border = self.run_border(
                    &tags,
                    segment_style,
                    &defaults,
                    &run_ctx,
                    (outline_color, shadow_color),
                );
                self.push_text_effects(&mut layer, &tags, &border, &run_ctx, &defaults);
                if border.boxed && line_is_visible {
                    boxes.add_run(&BoxedRun {
                        text: &layer,
                        shaped: &shaped,
                        border: &border,
                        stretch: font.stretch,
                        font_scale: (font_scale_x, font_scale_y),
                    });
                }
                Self::fit_effects_to_drawing(&mut layer, (font_scale_x, font_scale_y));

                // Handle karaoke - track per-syllable timing
                if let Some(karaoke) = &tags.karaoke {
                    // The syllable's start comes from the segmenter, which times
                    // each karaoke tag once; summing durations per segment is the
                    // fallback for karaoke data without a start.
                    let syllable_start =
                        start_cs + karaoke.start_time.unwrap_or(karaoke_accumulated_time);
                    let syllable_end = syllable_start + karaoke.duration;

                    let progress = if time_cs < syllable_start {
                        0.0 // Not yet started
                    } else if time_cs >= syllable_end {
                        1.0 // Fully highlighted
                    } else {
                        // In progress
                        (time_cs - syllable_start) as f32 / karaoke.duration as f32
                    };

                    // Unsung syllables use the secondary colour. `\2c` overrides are
                    // 6-digit (no alpha), so inherit alpha from the style default.
                    let mut karaoke_secondary =
                        tags.colors.secondary.unwrap_or(defaults.secondary_color);
                    karaoke_secondary[3] = defaults.secondary_color[3];

                    // Add karaoke effect with correct progress
                    layer.effects.push(TextEffect::Karaoke {
                        progress,
                        style: match karaoke.style {
                            KaraokeStyle::Basic => 0,
                            KaraokeStyle::Fill => 1,
                            KaraokeStyle::Outline => 2,
                            KaraokeStyle::Sweep => 3,
                        },
                        secondary: karaoke_secondary,
                    });

                    // Accumulate time for next syllable
                    karaoke_accumulated_time += karaoke.duration;
                }

                // The next run on the line starts where this one ends.
                pen.current_x += run_width;
                event_box.include(layer.x, layer.y, run_width, shaped.height);
                all_layers.push(IntermediateLayer::Text(layer));
            }

            line_top += measure.ascent + measure.descent;
        }

        let mut all_layers = boxes.under(all_layers);
        if let Some(centre) = org
            .or(pos_anchor)
            .or_else(|| event_box.alignment_point(event_alignment))
        {
            set_rotation_centre(&mut all_layers, centre);
        }
        Ok(EventLayout {
            layers: all_layers,
            alignment: event_alignment,
            room,
        })
    }
}
