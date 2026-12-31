//! `Pipeline` trait implementation and per-event processing for the software pipeline.

#[cfg(feature = "nostd")]
use alloc::{sync::Arc, vec::Vec};
#[cfg(not(feature = "nostd"))]
use std::{sync::Arc, vec::Vec};

#[cfg(feature = "analysis-integration")]
use ass_core::analysis::ScriptAnalysis;
use ass_core::parser::{Event, Script};

use super::animated::is_animated;
use super::text::EventLayout;
use super::transition::Transition;
use super::{OwnedStyle, StyleSheet};
use crate::cache::KeptBytes;
use crate::collision::PositionedEvent;
use crate::pipeline::script_res::{header_value, parse_bool, parse_int_header};
use crate::pipeline::shaping::language_code;
use crate::pipeline::tag_processor::TagContext;
use crate::pipeline::text_segmenter::{segment_text_with_tags, TextSegment};
use crate::pipeline::{IntermediateLayer, Pipeline};
use crate::renderer::RenderContext;
use crate::utils::{DirtyRegion, EventTimes, FrameTime, Moment, RenderError};

impl super::SoftwarePipeline {
    fn process_event(
        &mut self,
        event: &Event,
        time: FrameTime,
        context: &RenderContext,
    ) -> Result<EventLayout, RenderError> {
        let moment = EventTimes::of(event).at(time);
        let transition = self.event_transition(event, moment, context);
        let banner = matches!(transition, Some(Transition::Banner { .. }));

        let style = Arc::clone(self.styles.of_event(event));
        let segments = self.read_segments(event, &style, moment, banner);

        // Process text segments with proper style inheritance
        self.process_text_segments(segments, event, &style, moment, transition, context)
    }

    /// The text of `event`, drawn in `style`, with its tags as they are at
    /// a `moment`. A null character ends it.
    fn read_segments(
        &self,
        event: &Event,
        style: &OwnedStyle,
        moment: Moment,
        banner: bool,
    ) -> Vec<TextSegment> {
        let context = TagContext {
            now_ms: moment.elapsed_ms,
            duration_ms: moment.duration_ms,
            wrap_style: self.wrap_style,
            play_res: (self.play_res_x.into(), self.play_res_y.into()),
            style: self.resolve_text_defaults(style).style_values(),
            named_style: &|name| {
                let style = self.styles.named(name)?;
                Some(self.resolve_text_defaults(style).style_values())
            },
        };
        let text = event.text.split('\0').next().unwrap_or_default();
        segment_text_with_tags(text, &context, banner)
    }
}

#[allow(dead_code)] // Utility for karaoke effects - used in future features
fn calculate_karaoke_progress(time_cs: u32, start_time_cs: u32, duration_cs: u32) -> f32 {
    if time_cs < start_time_cs {
        return 0.0;
    }
    let elapsed = time_cs - start_time_cs;
    if elapsed >= duration_cs {
        return 1.0;
    }
    elapsed as f32 / duration_cs as f32
}

impl Pipeline for super::SoftwarePipeline {
    fn prepare_script(
        &mut self,
        script: &Script,
        #[cfg(feature = "analysis-integration")] analysis: Option<&ScriptAnalysis>,
        #[cfg(not(feature = "analysis-integration"))] _analysis: Option<()>,
    ) -> Result<(), RenderError> {
        if self.prepared == Some(script.revision()) {
            return Ok(());
        }
        self.prepared = Some(script.revision());
        self.stacking.set_script(script);
        self.styles = StyleSheet::of_script(script);

        // Analysis results are not used for styles yet.
        #[cfg(feature = "analysis-integration")]
        let _use_resolved_styles = analysis.is_some();
        #[cfg(not(feature = "analysis-integration"))]
        let _use_resolved_styles = false;

        // Resolution headers, with libass's defaults for missing ones.
        let resolution = crate::pipeline::script_res::ScriptResolution::from_script(script);
        self.play_res_x = resolution.play_res.0;
        self.play_res_y = resolution.play_res.1;
        self.layout_res = resolution.layout_res;
        self.scaled_border_and_shadow = resolution.scaled_border_and_shadow;
        // Styles keep their script values: LayoutRes does not rescale them
        // (libass uses it only for the blur, and the border without
        // ScaledBorderAndShadow).
        // WrapStyle (0 smart / 1 greedy / 2 none / 3 smart)
        self.wrap_style = header_value(script, "WrapStyle")
            .and_then(|value| u8::try_from(parse_int_header(value)).ok())
            .unwrap_or_default();
        self.kerning = header_value(script, "Kerning").is_some_and(parse_bool);
        self.language = header_value(script, "Language").and_then(language_code);

        Ok(())
    }

    fn script(&self) -> Option<&Script<'_>> {
        None // We don't store the script reference directly
    }

    fn kept_bytes(&self) -> KeptBytes {
        self.cache.drawing_bytes()
    }

    fn drop_unused(&mut self) {
        self.cache.drop_unused_drawings();
    }

    fn process_events(
        &mut self,
        events: &[&Event],
        time: FrameTime,
        context: &RenderContext,
    ) -> Result<Vec<IntermediateLayer>, RenderError> {
        self.fonts = context.fonts().clone();

        // Lay out in script order, which decides what fonts are added for text
        // that others lack. Draw by layer, and in script order within a layer,
        // as libass does.
        let mut events_by_layer = Vec::with_capacity(events.len());
        for event in events {
            let layer = parse_int_header(event.layer.trim());
            events_by_layer.push((layer, *event, self.process_event(event, time, context)?));
        }
        events_by_layer.sort_by_key(|(layer, ..)| *layer);

        self.stacking.set_frame(context);
        let mut layouts = Vec::with_capacity(events_by_layer.len());
        let mut stacked = Vec::new();
        for (layer, event, layout) in events_by_layer {
            if let Some(bbox) = layout.room {
                let positioned = PositionedEvent {
                    bbox,
                    layer,
                    margin_v: 0,
                    margin_l: 0,
                    margin_r: 0,
                    alignment: layout.alignment,
                    priority: 0,
                };
                stacked.push((self.stacking.key(event), positioned));
            }
            layouts.push(layout);
        }

        // Simultaneous events stack instead of overlapping (libass "Normal"
        // collisions).
        let mut shifts = self.stacking.place(stacked).into_iter();
        let mut all_layers = Vec::with_capacity(layouts.len() * 3);
        for (index, mut layout) in layouts.into_iter().enumerate() {
            let shift = layout.room.and_then(|_| shifts.next()).unwrap_or(0.0);
            for layer in &mut layout.layers {
                if let IntermediateLayer::Text(run) = layer {
                    run.event = index;
                    run.shift = shift as i32;
                }
            }
            all_layers.append(&mut layout.layers);
        }
        Ok(all_layers)
    }

    fn compute_dirty_regions(
        &self,
        events: &[&Event],
        time: FrameTime,
        previous_time: FrameTime,
    ) -> Result<Vec<DirtyRegion>, RenderError> {
        let is_changed = |event: &&Event| {
            let times = EventTimes::of(event);
            let is_moving = time != previous_time && is_animated(event);
            times.contain(previous_time) != times.contain(time) || is_moving
        };
        let region = events.iter().any(is_changed);
        Ok(region.then(DirtyRegion::full_screen).into_iter().collect())
    }
}
