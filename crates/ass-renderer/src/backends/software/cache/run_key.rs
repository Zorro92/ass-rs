//! The coverage cache's key for a text layer, and the per-frame values read
//! from the layer's effects alongside it.

use std::sync::Arc;

use tiny_skia::Transform;

use crate::backends::coverage::clip::ClipRect;
use crate::pipeline::{drawing::ClipShape, shaping::TextLines};

/// Cache key for a text layer's coverage tiles: everything that determines the
/// rasterized *geometry* (glyph shapes + the position-independent transform +
/// outline width + shadow offset), but NOT colour, alpha or screen position —
/// those are applied when the cached tiles are composited, so a layer whose
/// geometry is unchanged between frames (e.g. `\move`, `\fad`, colour `\t`,
/// karaoke colour) reuses its tiles instead of re-rasterizing.
#[cfg(not(feature = "nostd"))]
#[derive(Clone, PartialEq, Eq, Hash)]
pub(super) struct RunCoverageKey {
    /// The font set that `font` is a family of.
    pub(super) fonts: u64,
    pub(super) text: String,
    pub(super) font: String,
    pub(super) size: u32,
    pub(super) spacing: u32,
    pub(super) kerning: bool,
    pub(super) bold: bool,
    pub(super) italic: bool,
    pub(super) lines: TextLines,
    pub(super) outline: Option<(u32, u32)>,
    pub(super) shadow: Option<(u32, u32)>,
    pub(super) edge_blur: u32,
    pub(super) transform: [u32; 6],
    /// The outline of a `\p` drawing, which replaces the shaped text.
    pub(super) drawing: Option<Arc<[u32]>>,
}

/// A text layer's coverage-cache key, plus what is applied when its cached
/// tiles are composited.
#[cfg(not(feature = "nostd"))]
pub(super) struct CoverageRun {
    pub(super) key: RunCoverageKey,
    /// Outline colour and per-axis width.
    pub(super) outline: Option<([u8; 4], f32, f32)>,
    /// Shadow colour and offset.
    pub(super) shadow: Option<([u8; 4], f32, f32)>,
    /// The position-independent transform the tiles are rasterized with.
    pub(super) local: Transform,
    /// Fill colour after binary `\k` karaoke.
    pub(super) fill_color: [u8; 4],
    /// Swept karaoke `(progress, secondary colour)`.
    pub(super) karaoke_sweep: Option<(f32, [u8; 4])>,
    /// Rectangular `\clip`/`\iclip`, applied to the composited tiles.
    pub(super) clip: Option<ClipRect>,
    /// Drawing `\clip`/`\iclip`, applied to them too.
    pub(super) clip_shape: Option<Arc<ClipShape>>,
}

/// Build the coverage cache key (and extract the outline/shadow paints and the
/// position-independent transform) for a text layer, or `None` if the layer uses
/// an effect the coverage path does not handle (blur)
/// and must take the full vector path.
#[cfg(not(feature = "nostd"))]
pub(super) fn coverage_key(
    fonts: u64,
    data: &crate::pipeline::TextData,
    base_transform: Transform,
    baseline_y: f32,
) -> Option<CoverageRun> {
    use crate::pipeline::TextEffect;

    let mut outline: Option<([u8; 4], f32, f32)> = None;
    let mut shadow: Option<([u8; 4], f32, f32)> = None;
    let mut bold = false;
    let mut italic = false;
    // The fill colour is normally the primary colour. Karaoke leaves the glyph
    // GEOMETRY unchanged, so it stays cacheable: binary `\k` just flips the whole
    // syllable's fill colour (primary once sung, else secondary), and swept
    // `\K`/`\kf` is `karaoke_sweep = (progress, secondary)` — applied at composite
    // as a secondary base plus a primary fill cropped to the sweep boundary.
    let mut fill_color = data.color;
    let mut karaoke_sweep: Option<(f32, [u8; 4])> = None;
    let mut edge_blur = 0;
    let mut clip = None;
    let mut clip_shape = None;
    for effect in &data.effects {
        match effect {
            TextEffect::Outline {
                color,
                width_x,
                width_y,
            } => outline = Some((*color, *width_x, *width_y)),
            TextEffect::Shadow {
                color,
                x_offset,
                y_offset,
            } => shadow = Some((*color, *x_offset, *y_offset)),
            TextEffect::Bold => bold = true,
            TextEffect::Italic => italic = true,
            TextEffect::Underline | TextEffect::Strikethrough => {}
            TextEffect::EdgeBlur { radius } => {
                edge_blur = crate::pipeline::edge_blur::passes(*radius);
            }
            TextEffect::Rotation { .. } | TextEffect::Scale { .. } | TextEffect::Shear { .. } => {}
            TextEffect::Karaoke {
                progress,
                style,
                secondary,
            } => {
                if *style == 0 {
                    fill_color = if *progress > 0.0 {
                        data.color
                    } else {
                        *secondary
                    };
                } else {
                    karaoke_sweep = Some((*progress, *secondary));
                }
            }
            TextEffect::Clip {
                x1,
                y1,
                x2,
                y2,
                inverse,
            } => {
                clip = clip.or(Some(ClipRect::from_corners(*x1, *y1, *x2, *y2, *inverse)));
            }
            TextEffect::ClipDrawing(shape) => clip_shape = Some(Arc::clone(shape)),
            TextEffect::Blur { .. } => return None,
        }
    }

    // Strip the screen translation so the coverage depends only on geometry and
    // can be reused at any screen position / colour.
    let local = base_transform.post_translate(-data.x, -baseline_y);
    let key = RunCoverageKey {
        fonts,
        text: data.text.clone(),
        font: data.font_family.clone(),
        size: data.font_size.to_bits(),
        spacing: data.spacing.to_bits(),
        kerning: data.kerning,
        bold,
        italic,
        lines: data.lines(),
        outline: outline.map(|(_, wx, wy)| (wx.to_bits(), wy.to_bits())),
        shadow: shadow.map(|(_, x, y)| (x.to_bits(), y.to_bits())),
        edge_blur,
        drawing: data.drawing.as_ref().map(|shape| Arc::clone(&shape.key)),
        transform: [
            local.sx.to_bits(),
            local.kx.to_bits(),
            local.ky.to_bits(),
            local.sy.to_bits(),
            local.tx.to_bits(),
            local.ty.to_bits(),
        ],
    };
    Some(CoverageRun {
        key,
        outline,
        shadow,
        local,
        fill_color,
        karaoke_sweep,
        clip,
        clip_shape,
    })
}
