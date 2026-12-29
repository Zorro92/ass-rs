//! Drawing command processing module

mod clip_shape;
mod parse;
mod shape;
mod spline;

pub use clip_shape::ClipShape;
pub use parse::parse_draw_commands;
pub use shape::DrawingShape;
use spline::spline_to_bezier;

use crate::utils::RenderError;
use tiny_skia::{Path, PathBuilder};

#[cfg(feature = "nostd")]
use alloc::vec::Vec;
#[cfg(not(feature = "nostd"))]
use std::vec::Vec;

/// Drawing command types
#[derive(Debug, Clone)]
pub enum DrawCommand {
    /// Move to position (m command)
    MoveTo { x: f32, y: f32 },
    /// Move without drawing (n command)
    MoveToNoDraw { x: f32, y: f32 },
    /// Line to position (l command)
    LineTo { x: f32, y: f32 },
    /// Cubic Bezier curve (b command)
    BezierTo {
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        x3: f32,
        y3: f32,
    },
    /// B-spline (s command - converted to bezier internally)
    Spline { points: Vec<(f32, f32)> },
    /// Extended B-spline (p command)
    ExtendSpline { points: Vec<(f32, f32)> },
    /// Close path (c command)
    ClosePath,
}

/// Process ASS drawing commands into a path
pub fn process_drawing_commands(commands: &str) -> Result<Option<Path>, RenderError> {
    // Try to parse the commands, return None for invalid input
    let draw_commands = match parse_draw_commands(commands) {
        Ok(commands) => commands,
        Err(_) => return Ok(None), // Invalid drawing commands return None
    };
    if draw_commands.is_empty() {
        return Ok(None);
    }

    let mut builder = PathBuilder::new();
    let mut started = false;
    for cmd in draw_commands {
        started = add_draw_command(&mut builder, cmd, started);
    }
    if started {
        builder.close();
    }
    Ok(builder.finish())
}

/// Add one command to `builder`, given whether a contour is `started`, and
/// return whether one is open afterwards. As in libass, `m` closes the open
/// contour, `n` moves only while no contour is open, and the last contour is
/// closed by the caller, so a border goes all the way round each contour.
fn add_draw_command(builder: &mut PathBuilder, cmd: DrawCommand, started: bool) -> bool {
    match cmd {
        DrawCommand::MoveTo { x, y } => {
            if started {
                builder.close();
            }
            builder.move_to(x, y);
            false
        }
        DrawCommand::MoveToNoDraw { x, y } => {
            if !started {
                builder.move_to(x, y);
            }
            started
        }
        DrawCommand::LineTo { x, y } => {
            builder.line_to(x, y);
            true
        }
        DrawCommand::BezierTo {
            x1,
            y1,
            x2,
            y2,
            x3,
            y3,
        } => {
            builder.cubic_to(x1, y1, x2, y2, x3, y3);
            true
        }
        DrawCommand::Spline { ref points } | DrawCommand::ExtendSpline { ref points } => {
            let extended = matches!(cmd, DrawCommand::ExtendSpline { .. });
            if points.len() < 3 {
                return started;
            }
            for (c1, c2, end) in spline_to_bezier(points, extended) {
                builder.cubic_to(c1.0, c1.1, c2.0, c2.1, end.0, end.1);
            }
            true
        }
        DrawCommand::ClosePath => {
            builder.close();
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn closes(commands: &str) -> usize {
        process_drawing_commands(commands)
            .expect("ok")
            .expect("some path")
            .segments()
            .filter(|segment| matches!(segment, tiny_skia::PathSegment::Close))
            .count()
    }

    #[test]
    fn every_contour_is_closed_as_in_libass() {
        assert_eq!(closes("m 0 0 l 100 0 100 100 0 100"), 1);
        assert_eq!(closes("m 0 0 l 10 0 10 10 m 20 20 l 30 20 30 30"), 2);
        assert_eq!(closes("m 0 0 l 10 0 n 50 50 l 10 10"), 1);
    }

    #[test]
    fn plain_drawing_parses() {
        let path = process_drawing_commands("m 0 0 l 100 0 l 100 100 l 0 100")
            .expect("ok")
            .expect("some path");
        let b = path.bounds();
        assert!(b.width() > 50.0 && b.height() > 50.0);
    }

    #[test]
    fn trailing_tag_does_not_discard_the_shape() {
        // Real scripts append the drawing's closing tag to the `\p` text, e.g.
        // `...l 0 100\p0}`. The backslash must end the drawing, not poison the
        // last coordinate and throw the whole shape away (which rendered nothing
        // for every elaborate sign — the gradient boxes, brushstrokes, etc.).
        let path = process_drawing_commands("m 0 0 l 100 0 l 100 100 l 0 100\\p0}")
            .expect("ok")
            .expect("some path");
        let b = path.bounds();
        assert!(
            b.width() > 50.0 && b.height() > 50.0,
            "shape with a trailing \\p0 tag was discarded: bounds {b:?}"
        );

        // The same shape with and without the trailing tag must be identical.
        let clean = process_drawing_commands("m 0 0 l 100 0 l 100 100 l 0 100")
            .expect("ok")
            .expect("some");
        assert_eq!(path.len(), clean.len());
    }
}
