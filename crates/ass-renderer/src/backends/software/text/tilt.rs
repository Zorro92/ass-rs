//! A turn out of the picture's plane by `\frx` and `\fry`, seen through a
//! pinhole camera as in libass (`calc_transform_matrix`): about X, then Y,
//! then the division by the distance from the camera. `\frz` comes before it.
//! What the camera sees is stretched sideways to the frame's pixels.

use tiny_skia::{Path, PathBuilder, PathSegment, Point};

/// The least distance from the camera that a point is drawn at.
const NEAREST: f32 = 0.1;

#[derive(Clone, Copy)]
pub(super) struct Tilt {
    /// `\frx` and `\fry` in degrees.
    angles: (f32, f32),
    /// The point it turns about, from the anchor.
    centre: (f32, f32),
    /// Sine and cosine of the turn about X, which libass takes the other way.
    about_x: (f32, f32),
    about_y: (f32, f32),
    /// How far the camera is from the text.
    camera: f32,
    /// The width of a pixel of the frame over its height.
    aspect: f32,
}

impl Tilt {
    /// The turn by `x` and `y` degrees about `centre`, or `None` without one,
    /// seen from the distance `camera` in a frame whose pixels are `aspect`
    /// times as wide as high.
    pub(super) fn new(
        (x, y): (f32, f32),
        centre: (f32, f32),
        camera: f32,
        aspect: f32,
    ) -> Option<Self> {
        let (sin_x, cos_x) = x.to_radians().sin_cos();
        (x != 0.0 || y != 0.0).then(|| Self {
            angles: (x, y),
            centre,
            about_x: (-sin_x, cos_x),
            about_y: y.to_radians().sin_cos(),
            camera,
            aspect,
        })
    }

    /// Where the camera sees `point`, unless it is behind the camera.
    pub(super) fn in_view(&self, point: Point) -> Option<Point> {
        (self.seen(point).1 > 0.0).then(|| self.point(point))
    }

    /// Where the camera sees `point`, or something close to the camera if
    /// `point` is behind it.
    pub(super) fn point(&self, point: Point) -> Point {
        self.seen(point).0
    }

    /// Where the camera sees `point`, and how far away.
    fn seen(&self, point: Point) -> (Point, f32) {
        let (cx, cy) = self.centre;
        let (dx, dy) = (point.x - cx, point.y - cy);
        let ((sin_x, cos_x), (sin_y, cos_y)) = (self.about_x, self.about_y);
        let depth = dy * sin_x;
        let (x, y) = (dx * cos_y - depth * sin_y, dy * cos_x);
        let distance = dx * sin_y + depth * cos_y + self.camera;
        let scale = self.camera / distance.max(NEAREST);
        let seen = Point::from_xy((cx + x * scale) * self.aspect, cy + y * scale);
        (seen, distance)
    }

    /// `path` as the camera sees it, or `None` when nothing is left of it.
    pub(super) fn path(&self, path: &Path) -> Option<Path> {
        let mut seen = PathBuilder::new();
        for segment in path.segments() {
            match segment {
                PathSegment::MoveTo(to) => {
                    let to = self.point(to);
                    seen.move_to(to.x, to.y);
                }
                PathSegment::LineTo(to) => {
                    let to = self.point(to);
                    seen.line_to(to.x, to.y);
                }
                PathSegment::QuadTo(c, to) => {
                    let (c, to) = (self.point(c), self.point(to));
                    seen.quad_to(c.x, c.y, to.x, to.y);
                }
                PathSegment::CubicTo(c1, c2, to) => {
                    let (c1, c2, to) = (self.point(c1), self.point(c2), self.point(to));
                    seen.cubic_to(c1.x, c1.y, c2.x, c2.y, to.x, to.y);
                }
                PathSegment::Close => seen.close(),
            }
        }
        seen.finish()
    }

    /// The bits of everything the turn depends on, for a cache key.
    pub(super) fn key(&self) -> [u32; 6] {
        let ((x, y), (cx, cy)) = (self.angles, self.centre);
        [x, y, cx, cy, self.camera, self.aspect].map(f32::to_bits)
    }
}
