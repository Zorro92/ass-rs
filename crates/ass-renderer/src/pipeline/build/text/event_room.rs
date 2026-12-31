//! The room an event takes up among the others of its frame, as libass's
//! `ass_render_event` measures it: the box of its lines and the widest
//! border around it, in whole pixels.

use super::border::border_width;
use super::position::EventBox;
use super::types::TextDefaults;
use super::Scales;
use crate::collision::BoundingBox;
use crate::pipeline::text_segmenter::TextSegment;

/// The room of an event whose `lines` have this `event_box` and are laid out
/// from `origin`, in frame pixels. `None` without lines. It has no width or a
/// negative one when letter spacing puts the end of the text at its start or
/// before that.
///
/// The box grows by the border of the first line on top, of the last line
/// below, and by the widest one on both sides.
pub(super) fn event_room(
    lines: &[Vec<TextSegment>],
    defaults: &TextDefaults,
    scales: &Scales,
    event_box: &EventBox,
    origin: (f64, f64),
) -> Option<BoundingBox> {
    let border = |line: &Vec<TextSegment>| line_border(line, defaults, scales);
    let side = f64::from(lines.iter().map(|line| border(line).0).max()?);
    let above = f64::from(border(lines.first()?).1);
    let below = f64::from(border(lines.last()?).1);

    let left = (origin.0 + event_box.left) * scales.aspect - side + 0.5;
    let top = origin.1 + event_box.top - above;
    let width = (event_box.right - event_box.left) * scales.aspect + 2.0 * side + 0.5;
    let height = event_box.bottom - event_box.top + above + below;
    let whole = |value: f64| value.trunc() as f32;
    Some(BoundingBox::new(
        whole(left),
        whole(top),
        whole(width),
        whole(height),
    ))
}

/// Whether the event with this `room` and others keep clear of each other. As in
/// libass, one with a negative width does.
pub(super) fn has_area(room: &BoundingBox) -> bool {
    room.width != 0.0 && room.height != 0.0
}

/// The widest border of a line's runs per axis, in whole pixels. Empty runs
/// only count when the line has no others.
fn line_border(line: &[TextSegment], defaults: &TextDefaults, scales: &Scales) -> (i32, i32) {
    let is_empty = line.iter().all(|segment| segment.text.is_empty());
    line.iter()
        .filter(|segment| is_empty || !segment.text.is_empty())
        .map(|segment| border_width(&segment.tags, defaults, scales))
        .fold((0, 0), |widest, border| {
            (
                widest.0.max((border.0 + 0.5) as i32),
                widest.1.max((border.1 + 0.5) as i32),
            )
        })
}
