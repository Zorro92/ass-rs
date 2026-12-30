//! Raw raster layers and `\p` vector drawings of the software backend.

use std::sync::Arc;

use tiny_skia::{FillRule, Paint, Path, Pixmap, Stroke, Transform};

use crate::backends::blur::{apply_gaussian_blur, blur_sigma};
use crate::backends::coverage::clip::{clip_bitmap, ClipRect};
use crate::backends::coverage::RenderBitmap;
use crate::pipeline::{RasterData, StrokeInfo, VectorData};
use crate::utils::RenderError;

use super::drawing_cache::{cached_drawing, DrawingMasks};

/// A raster layer as a bitmap.
pub(super) fn raster_bitmap(data: &RasterData) -> Result<RenderBitmap, RenderError> {
    let expected = data.width as usize * data.height as usize * 4;
    if data.pixels.len() != expected {
        return Err(RenderError::InvalidBufferSize {
            expected,
            actual: data.pixels.len(),
        });
    }
    Ok(RenderBitmap::Rgba {
        width: data.width,
        height: data.height,
        pixels: Arc::new(data.pixels.clone()),
        x: i32::try_from(data.x).unwrap_or(i32::MAX),
        y: i32::try_from(data.y).unwrap_or(i32::MAX),
    })
}

/// The bitmaps of a drawing: one, or what its clip leaves of it in a
/// `frame`-sized picture. libass clips the blurred drawing, so the strips of a
/// gradient that is made of clipped copies join without a seam.
pub(super) fn vector_bitmaps(
    data: &VectorData,
    frame: (u32, u32),
    kept: &mut DrawingMasks,
) -> Vec<RenderBitmap> {
    let bitmap = data.path.as_ref().and_then(|path| match &data.stroke {
        Some(border) => bordered_drawing(path, data, border),
        None => cached_drawing(path, data, kept),
    });
    let Some(bitmap) = bitmap else {
        return Vec::new();
    };
    match data.clip {
        Some((x1, y1, x2, y2, inverse)) => {
            let clip = ClipRect::from_corners(x1, y1, x2, y2, inverse);
            clip_bitmap(bitmap, &clip, frame)
        }
        None => vec![bitmap],
    }
}

/// The drawing's fill and its border over it, blurred together.
fn bordered_drawing(path: &Path, data: &VectorData, border: &StrokeInfo) -> Option<RenderBitmap> {
    let bounds = path.bounds();
    let margin = 2.0 + border.width + data.blur * 3.0;
    let (x, y) = (
        (bounds.left() - margin).floor(),
        (bounds.top() - margin).floor(),
    );
    let mut pixmap = Pixmap::new(
        (bounds.right() + margin - x).ceil() as u32,
        (bounds.bottom() + margin - y).ceil() as u32,
    )?;
    let place = Transform::from_translate(-x, -y);
    let mut paint = Paint::default();
    let [r, g, b, a] = data.color;
    paint.set_color_rgba8(r, g, b, a);
    pixmap.fill_path(path, &paint, FillRule::Winding, place, None);
    let [r, g, b, a] = border.color;
    paint.set_color_rgba8(r, g, b, a);
    let stroke = Stroke {
        width: border.width,
        ..Stroke::default()
    };
    pixmap.stroke_path(path, &paint, &stroke, place, None);
    apply_gaussian_blur(&mut pixmap, blur_sigma(data.blur));
    Some(RenderBitmap::Rgba {
        width: pixmap.width(),
        height: pixmap.height(),
        pixels: Arc::new(pixmap.take()),
        x: x as i32,
        y: y as i32,
    })
}
