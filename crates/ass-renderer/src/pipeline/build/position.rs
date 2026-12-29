//! Position, alignment, and margin resolution for the software pipeline.

use crate::pipeline::{tag_processor::ProcessedTags, IntermediateLayer, TextEffect};
use crate::renderer::RenderContext;
use ass_core::parser::Event;

impl super::SoftwarePipeline {
    /// Shift every layer of an event vertically by `dy`, along with the points
    /// they turn about (used after collision resolution moves the event to a
    /// free slot).
    pub(super) fn offset_layers_y(layers: &mut [IntermediateLayer], dy: f32) {
        for layer in layers {
            match layer {
                IntermediateLayer::Text(text) => {
                    text.y += dy;
                    for effect in &mut text.effects {
                        if let TextEffect::Rotation {
                            origin: Some((_, y)),
                            ..
                        } = effect
                        {
                            *y += dy;
                        }
                    }
                }
                IntermediateLayer::Raster(raster) => {
                    raster.y = (raster.y as f32 + dy).max(0.0) as u32;
                }
                IntermediateLayer::Vector(_) => {}
            }
        }
    }

    pub(super) fn calculate_position_from_tags(
        &self,
        tags: &ProcessedTags,
        event: &Event,
        context: &RenderContext,
        time_cs: u32,
        default_alignment: u8,
    ) -> (f32, f32) {
        // Calculate scaling factors
        let scale_x = context.width() as f32 / self.play_res_x;
        let scale_y = context.height() as f32 / self.play_res_y;

        // Check for explicit position
        if let Some((px, py)) = tags.position {
            // Positions are in PlayRes coordinates (LayoutRes does not move them).
            return (px * scale_x, py * scale_y);
        }

        // Check for movement
        if let Some((x1, y1, x2, y2, t1, t2)) = tags.movement {
            // Movement times are relative to event start. With both zero the
            // movement spans the whole event duration (libass default).
            let start_cs = event.start_time_cs().unwrap_or(0);
            let since_start = |cs: u32| f64::from(cs.saturating_sub(start_cs)) * 10.0;
            let (start, end) = if t1 == 0 && t2 == 0 {
                (0.0, since_start(event.end_time_cs().unwrap_or(u32::MAX)))
            } else {
                (f64::from(t1), f64::from(t2))
            };
            let now = since_start(time_cs);
            let progress = if now <= start {
                0.0
            } else if now >= end {
                1.0
            } else {
                ((now - start) / (end - start)) as f32
            };
            let x = x1 + (x2 - x1) * progress;
            let y = y1 + (y2 - y1) * progress;

            // Scale from script (PlayRes) coordinates to render coordinates
            return (x * scale_x, y * scale_y);
        }

        // Calculate based on alignment
        let alignment = tags.formatting.alignment.unwrap_or(default_alignment);
        self.calculate_position_from_alignment(alignment, event, context)
    }

    pub(super) fn calculate_position_from_alignment(
        &self,
        alignment: u8,
        event: &Event,
        context: &RenderContext,
    ) -> (f32, f32) {
        let width = context.width() as f32;
        let height = context.height() as f32;

        // Calculate scaling factors for margins
        let scale_x = width / self.play_res_x;
        let scale_y = height / self.play_res_y;

        let margins = self.event_margins(event);

        // ASS alignment uses numpad layout
        // SubStation numpad-style alignment:
        // 7 8 9  (top-left, top-center, top-right)
        // 4 5 6  (middle-left, middle-center, middle-right)
        // 1 2 3  (bottom-left, bottom-center, bottom-right)

        // For legacy alignment (\a tag), map to numpad:
        // 1-3: bottom, 4-6: unused, 7-9: top, 10-12: middle
        let mapped_alignment = if alignment > 9 {
            // Legacy alignment mapping
            match alignment {
                10 => 4, // Left middle
                11 => 5, // Center middle
                12 => 6, // Right middle
                _ => alignment,
            }
        } else {
            alignment
        };

        let margin_v = margins.vertical as f32;
        // Horizontal anchor: the margin band's left edge, centre or right edge.
        let x = margins.anchor_x(mapped_alignment, self.play_res_x) * scale_x;

        // Position calculation following libass approach
        // libass uses: (PlayResY - MarginV) * scale_y for bottom alignment
        // Calculate position in script coordinates first, then scale to screen
        let y_script = match mapped_alignment {
            4..=6 => self.play_res_y / 2.0,  // Middle row: PlayResY / 2
            7..=9 => margin_v,               // Top row: MarginV
            _ => self.play_res_y - margin_v, // Bottom row (and default)
        };

        // Transform from script coordinates to screen coordinates
        let y = y_script * scale_y;

        (x, y)
    }

    /// Apply alignment offset to convert from anchor point to top-left corner
    /// Takes the anchor point and text dimensions, returns top-left corner for rendering
    pub(super) fn apply_alignment_offset(
        &self,
        anchor_x: f32,
        anchor_y: f32,
        text_width: f32,
        text_height: f32,
        alignment: u8,
    ) -> (f32, f32) {
        // Map legacy alignment if needed
        let mapped_alignment = if alignment > 9 {
            match alignment {
                10 => 4,
                11 => 5,
                12 => 6,
                _ => alignment,
            }
        } else {
            alignment
        };

        // Calculate horizontal offset based on alignment
        // ASS alignment uses numpad layout: 1,4,7 = left; 2,5,8 = center; 3,6,9 = right
        let x = match mapped_alignment {
            1 | 4 | 7 => anchor_x,                    // Left-aligned: anchor is left edge
            2 | 5 | 8 => anchor_x - text_width / 2.0, // Center-aligned: anchor is center
            3 | 6 | 9 => anchor_x - text_width,       // Right-aligned: anchor is right edge
            _ => anchor_x - text_width / 2.0,         // Default center
        };

        // Calculate vertical offset based on alignment
        // For ASS/SSA subtitles, the anchor point represents:
        // - Bottom alignment: where the bottom of the text block should be
        // - Middle alignment: center of text box
        // - Top alignment: top of text box
        // We return the top-left corner position for rendering
        let y = match mapped_alignment {
            1..=3 => {
                // Bottom: anchor is where bottom of text should be
                // Subtract text_height to get top of text box
                // libass uses font metrics for exact positioning, not hardcoded factors
                anchor_y - text_height
            }
            4..=6 => anchor_y - text_height / 2.0, // Middle: anchor is center
            7..=9 => anchor_y,                     // Top: anchor is top edge
            _ => anchor_y - text_height,           // Default bottom
        };

        (x, y)
    }
}
