//! Pixel scoring and side-by-side images for the `bale_compare` harness.
//!
//! Both engines' output, as straight-alpha RGBA (ass-rs frames are converted
//! from premultiplied first), is composited over the same flat grey, so white fills and black borders both stay visible. "Ink" is a
//! pixel's largest channel distance from that grey.

use image::{Rgb, RgbImage};

/// Straight-alpha RGBA frame.
pub struct Rgba {
    /// Width in pixels.
    pub w: u32,
    /// Height in pixels.
    pub h: u32,
    /// `w * h * 4` bytes.
    pub px: Vec<u8>,
}

/// Scores of one engine pair at one frame time.
pub struct Score {
    /// `100 * (1 - sum|a-b| / sum max(ink_a, ink_b))`; 100 means identical.
    pub matched: f64,
    /// Like `matched`, but each pixel is compared with the closest pixel of the
    /// other frame within one pixel (both directions, averaged), so sub-pixel
    /// placement and anti-aliasing differences do not count.
    pub matched_1px: f64,
    /// Percentage of frame pixels whose difference exceeds the tolerance.
    pub pct_over_tol: f64,
    /// Total ink of `a` divided by total ink of `b`.
    pub ink_ratio: f64,
    /// Ink bounding box of `a` as `[x0, y0, x1, y1]`.
    pub bbox_a: Option<[u32; 4]>,
    /// Ink bounding box of `b`.
    pub bbox_b: Option<[u32; 4]>,
}

/// Box-filter a supersampled frame down by `(sx, sy)`.
pub fn downsample(frame: &Rgba, sx: u32, sy: u32) -> Rgba {
    if sx == 1 && sy == 1 {
        return Rgba {
            w: frame.w,
            h: frame.h,
            px: frame.px.clone(),
        };
    }
    let (w, h) = (frame.w / sx, frame.h / sy);
    let mut px = vec![0u8; (w * h * 4) as usize];
    let area = sx * sy;
    for y in 0..h {
        for x in 0..w {
            let mut acc = [0u32; 4];
            for dy in 0..sy {
                for dx in 0..sx {
                    let i = (((y * sy + dy) * frame.w + x * sx + dx) * 4) as usize;
                    let a = u32::from(frame.px[i + 3]);
                    for c in 0..3 {
                        acc[c] += u32::from(frame.px[i + c]) * a;
                    }
                    acc[3] += a;
                }
            }
            let o = ((y * w + x) * 4) as usize;
            for c in 0..3 {
                if let Some(v) = acc[c].checked_div(acc[3]) {
                    px[o + c] = v as u8;
                }
            }
            px[o + 3] = ((acc[3] + area / 2) / area) as u8;
        }
    }
    Rgba { w, h, px }
}

/// Convert premultiplied RGBA (ass-rs frames) to straight RGBA (libass frames
/// and reference PNGs), so both engines are composited the same way.
pub fn unpremultiply(px: &[u8]) -> Vec<u8> {
    px.chunks_exact(4)
        .flat_map(|p| {
            let a = u16::from(p[3]);
            let c = |v: u8| {
                (u16::from(v) * 255 + a / 2)
                    .checked_div(a)
                    .map_or(0, |x| x.min(255) as u8)
            };
            [c(p[0]), c(p[1]), c(p[2]), p[3]]
        })
        .collect()
}

/// Composite straight RGBA over a flat grey `bg`, returning packed RGB.
pub fn over_grey(frame: &Rgba, bg: u8) -> Vec<u8> {
    let n = (frame.w * frame.h) as usize;
    let mut out = vec![0u8; n * 3];
    let bg = u32::from(bg);
    for i in 0..n {
        let a = u32::from(frame.px[i * 4 + 3]);
        for c in 0..3 {
            let s = u32::from(frame.px[i * 4 + c]);
            out[i * 3 + c] = ((s * a + bg * (255 - a) + 127) / 255) as u8;
        }
    }
    out
}

fn ink(rgb: &[u8], i: usize, bg: u8) -> u8 {
    (0..3)
        .map(|c| rgb[i * 3 + c].abs_diff(bg))
        .max()
        .unwrap_or(0)
}

fn grow(bbox: &mut Option<[u32; 4]>, x: u32, y: u32) {
    *bbox = Some(match *bbox {
        None => [x, y, x, y],
        Some([x0, y0, x1, y1]) => [x0.min(x), y0.min(y), x1.max(x), y1.max(y)],
    });
}

/// Compare two packed-RGB frames of size `w`x`h` composited over `bg`.
pub fn score(a: &[u8], b: &[u8], w: u32, h: u32, bg: u8, tol: u8) -> Score {
    let n = (w * h) as usize;
    let (mut diff_sum, mut union_sum, mut over) = (0u64, 0u64, 0usize);
    let (mut ink_a, mut ink_b) = (0u64, 0u64);
    let (mut bbox_a, mut bbox_b) = (None, None);
    for i in 0..n {
        let d = (0..3)
            .map(|c| a[i * 3 + c].abs_diff(b[i * 3 + c]))
            .max()
            .unwrap_or(0);
        let (ia, ib) = (ink(a, i, bg), ink(b, i, bg));
        diff_sum += u64::from(d);
        union_sum += u64::from(ia.max(ib));
        ink_a += u64::from(ia);
        ink_b += u64::from(ib);
        if d > tol {
            over += 1;
        }
        let (x, y) = (i as u32 % w, i as u32 / w);
        if ia > 8 {
            grow(&mut bbox_a, x, y);
        }
        if ib > 8 {
            grow(&mut bbox_b, x, y);
        }
    }
    let matched = if union_sum == 0 {
        100.0
    } else {
        (100.0 * (1.0 - diff_sum as f64 / union_sum as f64)).max(0.0)
    };
    let near = (near_diff(a, b, w, h) + near_diff(b, a, w, h)) / 2;
    let matched_1px = if union_sum == 0 {
        100.0
    } else {
        (100.0 * (1.0 - near as f64 / union_sum as f64)).max(0.0)
    };
    Score {
        matched,
        matched_1px,
        pct_over_tol: over as f64 * 100.0 / n as f64,
        ink_ratio: if ink_b == 0 {
            if ink_a == 0 {
                1.0
            } else {
                f64::INFINITY
            }
        } else {
            ink_a as f64 / ink_b as f64
        },
        bbox_a,
        bbox_b,
    }
}

/// Sum over `a`'s pixels of the smallest difference to any pixel of `b` in
/// the 3x3 neighbourhood.
fn near_diff(a: &[u8], b: &[u8], w: u32, h: u32) -> u64 {
    let mut sum = 0u64;
    for y in 0..h {
        for x in 0..w {
            let i = ((y * w + x) * 3) as usize;
            let mut best = u8::MAX;
            for ny in y.saturating_sub(1)..=(y + 1).min(h - 1) {
                for nx in x.saturating_sub(1)..=(x + 1).min(w - 1) {
                    let j = ((ny * w + nx) * 3) as usize;
                    let d = (0..3)
                        .map(|c| a[i + c].abs_diff(b[j + c]))
                        .max()
                        .unwrap_or(0);
                    best = best.min(d);
                }
            }
            sum += u64::from(best);
        }
    }
    sum
}

/// Signed difference panel: red where `a` has more ink, cyan where `b` has
/// more, white where both have ink but the colours differ.
fn diff_panel(a: &[u8], b: &[u8], n: usize, bg: u8) -> Vec<u8> {
    let mut out = vec![0u8; n * 3];
    for i in 0..n {
        let (ia, ib) = (i32::from(ink(a, i, bg)), i32::from(ink(b, i, bg)));
        let d = (0..3)
            .map(|c| i32::from(a[i * 3 + c].abs_diff(b[i * 3 + c])))
            .max()
            .unwrap_or(0);
        let colour_only = (d - (ia - ib).abs()).max(0);
        let r = (ia - ib).max(0) * 3 + colour_only * 2;
        let gb = (ib - ia).max(0) * 3 + colour_only * 2;
        out[i * 3] = r.min(255) as u8;
        out[i * 3 + 1] = gb.min(255) as u8;
        out[i * 3 + 2] = gb.min(255) as u8;
    }
    out
}

/// Write `[ass-rs | libass | diff]` side by side, cropped to the union of both
/// ink boxes plus a margin (the full frame when there is no ink).
pub fn write_panel(
    path: &std::path::Path,
    a: &[u8],
    b: &[u8],
    (w, h): (u32, u32),
    s: &Score,
    bg: u8,
) -> Result<(), String> {
    const MARGIN: u32 = 24;
    const GAP: u32 = 6;
    let union = match (s.bbox_a, s.bbox_b) {
        (Some(p), Some(q)) => Some([
            p[0].min(q[0]),
            p[1].min(q[1]),
            p[2].max(q[2]),
            p[3].max(q[3]),
        ]),
        (p, q) => p.or(q),
    };
    let [x0, y0, x1, y1] = union.map_or([0, 0, w - 1, h - 1], |[x0, y0, x1, y1]| {
        [
            x0.saturating_sub(MARGIN),
            y0.saturating_sub(MARGIN),
            (x1 + MARGIN).min(w - 1),
            (y1 + MARGIN).min(h - 1),
        ]
    });
    let (cw, ch) = (x1 - x0 + 1, y1 - y0 + 1);
    let diff = diff_panel(a, b, (w * h) as usize, bg);
    let mut img = RgbImage::from_pixel(cw * 3 + GAP * 2, ch, Rgb([255, 0, 255]));
    for (k, src) in [a, b, diff.as_slice()].into_iter().enumerate() {
        let ox = k as u32 * (cw + GAP);
        for y in 0..ch {
            for x in 0..cw {
                let i = (((y0 + y) * w + x0 + x) * 3) as usize;
                img.put_pixel(ox + x, y, Rgb([src[i], src[i + 1], src[i + 2]]));
            }
        }
    }
    img.save(path)
        .map_err(|e| format!("save {}: {e}", path.display()))
}
