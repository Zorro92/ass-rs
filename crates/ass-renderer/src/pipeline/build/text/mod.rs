//! Text-segment layout for the software pipeline: resolving style defaults,
//! per-run colours/alpha/fade, effects, and the positioned `TextData` layers.

#[cfg(feature = "nostd")]
use alloc::{boxed::Box, string::ToString, vec::Vec};
#[cfg(not(feature = "nostd"))]
use std::{boxed::Box, string::ToString, vec::Vec};

use ass_core::parser::Event;
use smallvec::SmallVec;

use super::{
    margins::Margins, position::script_position, scale::Scales, transition::Transition, OwnedStyle,
};
use crate::collision::BoundingBox;
use crate::pipeline::{text_segmenter::TextSegment, DrawPass, IntermediateLayer, TextData};
use crate::renderer::RenderContext;
use crate::utils::{to_64ths, EventTimes, FrameTime, RenderError};

mod border;
mod characters;
mod clip;
mod colors;
mod defaults;
mod directed_lines;
mod directions;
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

use border::RunBorder;
use colors::{resolve_run_colors, split_into_logical_lines};
use directed_lines::DirectedLines;
use directions::{cut_directions, in_text_order, place_runs, Climb, AUTOMATIC};
use event_room::{event_room, has_area};
use karaoke::{karaoke_effect, KaraokeTags};
use line_measure::LineMeasure;
use opaque_box::BoxedRun;
use position::{align_lines, baselines, EventBox, EventPlace};
use reset_style::segment_style;
use rotation_origin::EventCentre;
use run_font::RunFont;
use shadow_box::{drop_shadow, ShadowBox};
use style_runs::join_runs;
use trim::trim_spaces;
use types::RunCtx;

/// An event laid out where its tags and margins put it.
pub(super) struct EventLayout {
    pub(super) layers: Vec<IntermediateLayer>,
    /// Numpad alignment, which says which way the event may move.
    pub(super) alignment: u8,
    /// The room it takes up. `None` when it moves for no other event and no
    /// other event moves for it, as when all its lines are blank.
    pub(super) room: Option<BoundingBox>,
}

impl super::SoftwarePipeline {
    pub(super) fn process_text_segments(
        &mut self,
        mut segments: Vec<TextSegment>,
        event: &Event,
        style: &OwnedStyle,
        time: FrameTime,
        context: &RenderContext,
    ) -> Result<EventLayout, RenderError> {
        let mut all_layers = Vec::new();

        // Events are laid out in square pixels.
        let scales = self.scales(context);

        // Resolve the style-derived defaults (font/size/colours/formatting) once.
        let defaults = self.resolve_text_defaults(style);
        // `\rName` segments take their unset overrides from the named style.
        let reset_styles = self.apply_reset_styles(&mut segments);
        // Every segment carries the tags that belong to the whole event.
        let event_tags = &segments[0].tags;
        let event_alignment = self.event_alignment(event_tags, &defaults);
        let org = event_tags.origin;
        // libass keeps the style of the last `\r` as the event's own.
        let end = &segments[segments.len() - 1];
        let end_style = segment_style(end, &reset_styles, style);
        let margins = Margins::resolve(event, end_style);
        let shadow_box = ShadowBox::of_event(&end.tags, end_style, &defaults, &scales);
        let position = script_position(event_tags, event, time);
        let is_pinned = event_tags.is_pinned();
        let encoding = end.tags.formatting.encoding;
        let is_flowing = encoding.unwrap_or_else(|| end_style.encoding()) == AUTOMATIC;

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

        let mut karaoke = KaraokeTags::default();
        let mut segments = join_runs(segments, style, &reset_styles, &defaults, &mut karaoke);
        if is_flowing {
            segments = cut_directions(segments);
            self.add_faces(&segments, &defaults, &scales)?;
        } else {
            place_runs(&mut segments);
        }
        self.mark_italic_ends(&mut segments, &defaults, &scales)?;

        // The room between the margins.
        let right = scales.play_res.0 - f64::from(margins.right);
        let room = scales.column(right) - scales.column(margins.left.into());
        if event_wrap_style != 2 {
            let balance = event_wrap_style != 1;
            self.wrap_lines(&mut segments, &defaults, &scales, room, balance)?;
        }

        let directed = is_flowing.then(|| DirectedLines::new(&segments));
        let mut logical_lines = split_into_logical_lines(segments);
        logical_lines.iter_mut().for_each(trim_spaces);
        karaoke.time(&mut logical_lines);
        if let Some(directed) = directed {
            for (number, line) in logical_lines.iter_mut().enumerate() {
                directed.order(number, line);
            }
        }

        let mut measures: Vec<LineMeasure> = logical_lines
            .iter()
            .map(|line| self.measure_line(line, &defaults, &scales))
            .collect();
        // The lines of a banner are lined up with the widest one.
        let room = match transition {
            Some(Transition::Banner { .. }) => {
                let widths = measures.iter().map(|line| f64::from(line.width));
                widths.fold(0.0, f64::max)
            }
            _ => room,
        };
        align_lines(&mut measures, room, event_alignment);

        let place = EventPlace {
            alignment: event_alignment,
            position,
            margins,
            transition,
            scales: &scales,
        };
        let event_box = EventBox::around(&measures);
        let origin = place.origin(&event_box);
        let is_blank = measures.iter().all(|line| line.is_blank);
        let room = event_room(&logical_lines, &defaults, &scales, &event_box, origin)
            .filter(|_| !is_blank);
        let run_ctx = RunCtx {
            context,
            scales,
            transition,
            clip,
            clip_shape,
        };

        let centre = EventCentre::new(origin, &event_box, event_alignment, org, &scales);
        let first_baseline = to_64ths(origin.1);
        let steps = baselines(&measures);
        for ((line_segments, measure), step) in logical_lines.into_iter().zip(measures).zip(steps) {
            if measure.is_blank {
                continue;
            }
            let mut pen_x = measure.start;
            let mut climb = Climb::default();
            let mut line_layers = Vec::with_capacity(line_segments.len());
            for segment in line_segments.into_iter().filter(|seg| !seg.text.is_empty()) {
                climb.reach(&segment);
                let tags = segment.tags.clone();
                let karaoke_letters = karaoke.letters_of(&segment);
                let segment_style = segment_style(&segment, &reset_styles, style);

                // Shape the text first to get dimensions for proper alignment
                let font = RunFont::resolve(&tags, &defaults, &scales);
                let font_scale_x = tags.font.scale_x.unwrap_or(defaults.scale_x);
                let font_scale_y = tags.font.scale_y.unwrap_or(defaults.scale_y);

                let drawing = self.drawing_shape(&segment, defaults.scale(), &scales);
                let shaped = match &drawing {
                    Some(shape) => shape.shaped(),
                    None => font.shape_run(&segment, &self.fonts)?,
                };
                // As in libass, letter spacing does not apply to drawings.
                let (font_size, spacing, run_width) = match &drawing {
                    Some(shape) => (shaped.height.into(), 0.0, shape.width()),
                    None => (font.size, font.spacing, font.width(&shaped)),
                };
                // The next run on the line starts where this one ends, even
                // when this one has no width or height to be drawn with.
                let run_x = pen_x;
                pen_x += f64::from(run_width);
                if font_scale_x == 0.0 || font_scale_y == 0.0 {
                    continue;
                }

                // Resolve colours, alpha overrides, and fade for this run.
                let mut colors = resolve_run_colors(&tags, &defaults);
                let karaoke = tags.karaoke.and_then(|run| {
                    let rotation_z = tags.font.rotation_z.unwrap_or(0.0);
                    karaoke_effect(run, now_ms, rotation_z, &mut colors)
                });

                let border = RunBorder::resolve(
                    &tags,
                    segment_style,
                    &defaults,
                    &run_ctx,
                    (colors.outline, colors.shadow),
                );

                // Create text layer
                let mut layer = TextData {
                    event: 0,
                    fill_pass: DrawPass::Fill,
                    text: segment.text.clone(),
                    font_family: font.family.to_string(),
                    font_size,
                    color: colors.fill,
                    x: origin.0 + run_x,
                    y: first_baseline + step - f64::from(shaped.baseline),
                    view: centre.run_view((run_x, step), &border, &scales),
                    shift: 0,
                    pixel_aspect: scales.aspect,
                    effects: SmallVec::new(),
                    spacing,
                    spaced: font.is_spaced(),
                    kerning: defaults.kerning,
                    language: defaults.language,
                    border_under_fill: colors.border_under_fill,
                    shadow_under_fill: colors.shadow_under_fill,
                    flow: segment
                        .piece
                        .as_ref()
                        .map(|piece| Box::new(piece.flow.clone())),
                    goes_on: false,
                    roomy_letter: segment.roomy_letter,
                    karaoke_letters,
                    drawing: drawing.map(Box::new),
                    boxes: None,
                };

                // Add effects (formatting, outline/shadow/blur, rotation, shear,
                // scale, clip).
                self.push_text_effects(&mut layer, &tags, &border, &run_ctx, &defaults);
                climb.lift(&mut layer, &shaped);
                if border.boxed {
                    let run = BoxedRun {
                        text: &layer,
                        shaped: &shaped,
                        border: &border,
                        font_scale: match layer.drawing {
                            Some(_) => (font_scale_x, font_scale_y),
                            None => font.scale,
                        },
                    };
                    layer.boxes = run.boxes().map(Box::new);
                    // Boxes and their shadows show through the text.
                    layer.border_under_fill = true;
                    layer.shadow_under_fill = true;
                }

                layer.effects.extend(karaoke);

                line_layers.push((segment.piece, Box::new(layer)));
            }
            let layers = in_text_order(line_layers);
            all_layers.extend(layers.map(IntermediateLayer::Text));
        }

        if let Some(shadow_box) = shadow_box {
            all_layers.iter_mut().for_each(drop_shadow);
            let layer = room.and_then(|room| shadow_box.layer(&room, context));
            all_layers.splice(
                0..0,
                layer.map(|layer| IntermediateLayer::Text(Box::new(layer))),
            );
        }
        Ok(EventLayout {
            layers: all_layers,
            alignment: event_alignment,
            room: room.filter(|room| !is_pinned && transition.is_none() && has_area(room)),
        })
    }
}
