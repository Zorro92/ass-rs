//! `Pipeline` trait implementation and per-event processing for the software pipeline.

#[cfg(feature = "nostd")]
use alloc::{string::ToString, vec::Vec};
#[cfg(not(feature = "nostd"))]
use std::{string::ToString, vec::Vec};

#[cfg(feature = "analysis-integration")]
use ass_core::analysis::ScriptAnalysis;
use ass_core::parser::{Event, Script};

use super::text::EventLayout;
use super::transition::Transition;
use super::OwnedStyle;
use crate::collision::PositionedEvent;
use crate::pipeline::tag_processor::TagContext;
use crate::pipeline::text_segmenter::{segment_text_with_tags, TextSegment};
use crate::pipeline::{IntermediateLayer, Pipeline};
use crate::renderer::RenderContext;
use crate::utils::{DirtyRegion, RenderError};

impl super::SoftwarePipeline {
    fn process_event(
        &mut self,
        event: &Event,
        time_cs: u32,
        context: &RenderContext,
    ) -> Result<EventLayout, RenderError> {
        let transition = self.event_transition(event, time_cs, context);
        let banner = matches!(transition, Some(Transition::Banner { .. }));

        // Clone the style to avoid borrow issues
        let style_cloned = self
            .styles_map
            .get(event.style)
            .or(self.default_style.as_ref())
            .cloned();
        let segments = self.read_segments(event, style_cloned.as_ref(), time_cs, banner);

        // Process text segments with proper style inheritance
        self.process_text_segments(segments, event, style_cloned.as_ref(), time_cs, context)
    }

    /// The text of `event`, drawn in `style`, with its tags as they are at
    /// `time_cs`.
    fn read_segments(
        &self,
        event: &Event,
        style: Option<&OwnedStyle>,
        time_cs: u32,
        banner: bool,
    ) -> Vec<TextSegment> {
        let start_cs = event.start_time_cs().unwrap_or(0);
        let end_cs = event.end_time_cs().unwrap_or(u32::MAX);
        let since_start = |cs: u32| {
            let ms = i64::from(cs.saturating_sub(start_cs)) * 10;
            i32::try_from(ms).unwrap_or(i32::MAX)
        };
        let context = TagContext {
            now_ms: since_start(time_cs),
            duration_ms: since_start(end_cs),
            wrap_style: self.wrap_style,
            play_res: (self.play_res_x, self.play_res_y),
            style: self.resolve_text_defaults(style).style_values(),
            named_style: &|name| {
                let style = self.styles_map.get(name)?;
                Some(self.resolve_text_defaults(Some(style)).style_values())
            },
        };
        segment_text_with_tags(event.text, &context, banner)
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
        // Clear and rebuild styles map
        self.styles_map.clear();
        self.default_style = None;

        // Analysis results are not used for styles yet.
        #[cfg(feature = "analysis-integration")]
        let _use_resolved_styles = analysis.is_some();
        #[cfg(not(feature = "analysis-integration"))]
        let _use_resolved_styles = false;

        // Resolution headers, with libass's defaults for missing ones.
        let resolution = crate::pipeline::script_res::ScriptResolution::from_script(script);
        self.play_res_x = resolution.play_res.0 as f32;
        self.play_res_y = resolution.play_res.1 as f32;
        self.layout_res = resolution.layout_res;
        self.scaled_border_and_shadow = resolution.scaled_border_and_shadow;
        self.wrap_style = 0;
        self.kerning = false;

        // Extract the wrap style and styles from the script. Styles keep their
        // script values: LayoutRes does not rescale them (libass uses it only
        // for the blur, and the border without ScaledBorderAndShadow).
        for section in script.sections() {
            match section {
                ass_core::parser::Section::ScriptInfo(info) => {
                    // Extract WrapStyle (0 smart / 1 greedy / 2 none / 3 smart)
                    self.wrap_style = info.wrap_style();
                    self.kerning = info
                        .get_field("Kerning")
                        .is_some_and(crate::pipeline::script_res::parse_bool);
                }
                ass_core::parser::Section::Styles(styles) => {
                    let ssa = crate::pipeline::script_res::is_ssa_script(script);
                    for style in styles {
                        let style_name = style.name.to_string();
                        let owned_style = OwnedStyle::from_style(style, ssa);

                        if style_name == "Default" || style_name == "*Default" {
                            self.default_style = Some(owned_style.clone());
                        }

                        self.styles_map.insert(style_name, owned_style);
                    }
                }
                _ => {}
            }
        }

        // If no default style found, use the first one
        if self.default_style.is_none() && !self.styles_map.is_empty() {
            self.default_style = self.styles_map.values().next().cloned();
        }

        Ok(())
    }

    fn script(&self) -> Option<&Script<'_>> {
        None // We don't store the script reference directly
    }

    fn process_events(
        &mut self,
        events: &[&Event],
        time_cs: u32,
        context: &RenderContext,
    ) -> Result<Vec<IntermediateLayer>, RenderError> {
        self.fonts = context.fonts().clone();

        // Draw by layer, and in script order within a layer, as libass does.
        let layer_of = |event: &Event| event.layer.parse::<i32>().unwrap_or(0);
        let mut sorted_events = events.to_vec();
        sorted_events.sort_by_key(|event| layer_of(event));

        let play_res = (self.play_res_x, self.play_res_y);
        self.stacking.set_sizes(context, play_res);
        let mut layouts = Vec::with_capacity(sorted_events.len());
        let mut stacked = Vec::new();
        for event in sorted_events {
            let layout = self.process_event(event, time_cs, context)?;
            if let Some(bbox) = layout.room {
                let positioned = PositionedEvent {
                    bbox,
                    layer: layer_of(event),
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
            if layout.room.is_some() {
                let shift = shifts.next().unwrap_or(0.0);
                Self::offset_layers_y(&mut layout.layers, shift);
            }
            for layer in &mut layout.layers {
                if let IntermediateLayer::Text(run) = layer {
                    run.event = index;
                }
            }
            all_layers.append(&mut layout.layers);
        }
        Ok(all_layers)
    }

    fn compute_dirty_regions(
        &self,
        events: &[&Event],
        time_cs: u32,
        prev_time_cs: u32,
    ) -> Result<Vec<DirtyRegion>, RenderError> {
        let mut regions = Vec::new();

        for event in events {
            let was_active = event.start_time_cs().unwrap_or(0) <= prev_time_cs
                && event.end_time_cs().unwrap_or(u32::MAX) > prev_time_cs;
            let is_active = event.start_time_cs().unwrap_or(0) <= time_cs
                && event.end_time_cs().unwrap_or(u32::MAX) > time_cs;

            if was_active != is_active {
                // Event visibility changed, mark entire screen as dirty for now
                regions.push(DirtyRegion::full_screen());
                break;
            }
        }

        Ok(regions)
    }
}
