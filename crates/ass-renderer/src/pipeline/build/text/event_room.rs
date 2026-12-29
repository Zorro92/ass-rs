//! The room an event takes up among the others of its frame, as libass's
//! `ass_render_event` measures it: the box of its lines and the widest
//! border around it, in whole pixels.

use super::position::Block;
use super::types::TextDefaults;
use crate::collision::BoundingBox;
use crate::pipeline::text_segmenter::TextSegment;
use crate::renderer::RenderContext;

impl super::super::SoftwarePipeline {
    /// The room of an event whose `lines` form `block`, in frame pixels. `None`
    /// when it has no area.
    ///
    /// The block grows by the border of the first line on top, of the last
    /// line below, and by the widest one on both sides.
    pub(super) fn event_room(
        &self,
        lines: &[Vec<TextSegment>],
        defaults: &TextDefaults,
        context: &RenderContext,
        block: &Block,
    ) -> Option<BoundingBox> {
        let border = |line: &Vec<TextSegment>| self.line_border(line, defaults, context);
        let side = lines.iter().map(|line| border(line).0).max()?;
        let above = border(lines.first()?).1;
        let below = border(lines.last()?).1;

        let aspect = f64::from(self.pixel_aspect(context));
        let left = f64::from(block.left) * aspect - f64::from(side) + 0.5;
        let top = f64::from(block.top) - f64::from(above);
        let width = f64::from(block.width) * aspect + 2.0 * f64::from(side) + 0.5;
        let height = f64::from(block.height) + f64::from(above) + f64::from(below);
        let whole = |value: f64| value.trunc() as f32;
        let room = BoundingBox::new(whole(left), whole(top), whole(width), whole(height));
        (room.width > 0.0 && room.height > 0.0).then_some(room)
    }

    /// The widest border of a line's runs per axis, in whole pixels. Empty
    /// runs only count when the line has no others.
    fn line_border(
        &self,
        line: &[TextSegment],
        defaults: &TextDefaults,
        context: &RenderContext,
    ) -> (i32, i32) {
        let is_empty = line.iter().all(|segment| segment.text.is_empty());
        line.iter()
            .filter(|segment| is_empty || !segment.text.is_empty())
            .map(|segment| self.border_width(&segment.tags, defaults, context))
            .fold((0, 0), |widest, border| {
                (
                    widest.0.max((border.0 + 0.5) as i32),
                    widest.1.max((border.1 + 0.5) as i32),
                )
            })
    }
}
