//! Software-raster Gaussian blur used by the CPU backend.
//!
//! The sigma/`blur_scale` mapping is backend-agnostic (it mirrors libass's
//! `blur_radius_scale`); only the separable-kernel rasterization here is
//! specific to the software backend.

use tiny_skia::Pixmap;

/// Apply a separable Gaussian blur of standard deviation `sigma` (screen pixels)
/// to a pixmap.
///
/// Callers map their source blur amount to `sigma`: a `\blur` of `b` at a
/// frame/PlayRes ratio `s` becomes `sigma = b * s * 2/sqrt(ln 256)` (libass
/// `blur_radius_scale`, ass_render.c:2539, where `restore_blur` returns the
/// variance), so `\blur4` at a 1:1 render is sigma ~= 3.4px; `\be` edge
/// softening uses a gentler factor. A flat box blur would lower the peak and
/// wash the glyph centre out at larger radii; the Gaussian keeps a bright
/// centre with a soft falloff. Applied to glyph-sized temp pixmaps, so the
/// per-tap cost stays small.
pub(crate) fn apply_gaussian_blur(pixmap: &mut Pixmap, sigma: f32) {
    if sigma <= 0.0 {
        return;
    }
    let (width, height) = (pixmap.width() as usize, pixmap.height() as usize);
    let data = pixmap.data_mut();

    // Blur in premultiplied space. Blurring straight-alpha RGBA mixes each colour
    // channel independently of coverage, so a white-on-transparent edge averages
    // toward black as alpha falls — narrowing and dimming the glow (a `\blur20`
    // box kept only ~65% of libass's mass). libass blurs coverage, so premultiply
    // (colour *= alpha) before the passes and un-premultiply after.
    for px in data.chunks_exact_mut(4) {
        let a = u32::from(px[3]);
        px[0] = ((u32::from(px[0]) * a + 127) / 255) as u8;
        px[1] = ((u32::from(px[1]) * a + 127) / 255) as u8;
        px[2] = ((u32::from(px[2]) * a + 127) / 255) as u8;
    }

    gaussian_blur_channels(data, width, height, 4, sigma);

    // Un-premultiply (colour /= alpha) back to straight-alpha RGBA; a fully
    // transparent pixel (alpha 0) has no colour to restore.
    for px in data.chunks_exact_mut(4) {
        let a = u32::from(px[3]);
        for c in &mut px[0..3] {
            *c = (u32::from(*c) * 255).checked_div(a).unwrap_or(0).min(255) as u8;
        }
    }
}

/// Apply a separable Gaussian blur of standard deviation `sigma` to a
/// `width * height` buffer of interleaved `channels`-byte pixels (1 to 4: 1 for
/// an A8 coverage mask, 4 for RGBA), each channel blurred on its own. Edge pixels are repeated
/// past the buffer's border.
pub(crate) fn gaussian_blur_channels(
    data: &mut [u8],
    width: usize,
    height: usize,
    channels: usize,
    sigma: f32,
) {
    if sigma <= 0.0 {
        return;
    }
    let radius = (sigma * 3.0).ceil() as i32;
    let (width, height) = (width as i32, height as i32);
    if radius < 1 || width == 0 || height == 0 {
        return;
    }

    // Normalised 1D Gaussian kernel.
    let inv_two_sigma_sq = 1.0 / (2.0 * sigma * sigma);
    let mut kernel = vec![0f32; (2 * radius + 1) as usize];
    let mut sum = 0f32;
    for (i, k) in kernel.iter_mut().enumerate() {
        let x = i as i32 - radius;
        let v = (-((x * x) as f32) * inv_two_sigma_sq).exp();
        *k = v;
        sum += v;
    }
    for k in &mut kernel {
        *k /= sum;
    }

    let stride = width as usize * channels;
    let mut temp = vec![0u8; data.len()];
    let mut acc_buf = [0f32; 4];
    let acc = &mut acc_buf[..channels];

    // Horizontal pass (data -> temp).
    for y in 0..height {
        let row = y as usize * stride;
        for x in 0..width {
            acc.fill(0.0);
            for (ki, &kw) in kernel.iter().enumerate() {
                let sx = (x + ki as i32 - radius).clamp(0, width - 1) as usize;
                let i = row + sx * channels;
                for (a, &v) in acc.iter_mut().zip(&data[i..i + channels]) {
                    *a += kw * f32::from(v);
                }
            }
            let o = row + x as usize * channels;
            for (dst, &a) in temp[o..o + channels].iter_mut().zip(acc.iter()) {
                *dst = a.round().clamp(0.0, 255.0) as u8;
            }
        }
    }

    // Vertical pass (temp -> data).
    for x in 0..width {
        let col = x as usize * channels;
        for y in 0..height {
            acc.fill(0.0);
            for (ki, &kw) in kernel.iter().enumerate() {
                let sy = (y + ki as i32 - radius).clamp(0, height - 1) as usize;
                let i = sy * stride + col;
                for (a, &v) in acc.iter_mut().zip(&temp[i..i + channels]) {
                    *a += kw * f32::from(v);
                }
            }
            let o = y as usize * stride + col;
            for (dst, &a) in data[o..o + channels].iter_mut().zip(acc.iter()) {
                *dst = a.round().clamp(0.0, 255.0) as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use tiny_skia::Pixmap;

    use super::{apply_gaussian_blur, gaussian_blur_channels};

    #[test]
    fn coverage_blur_matches_the_alpha_of_an_rgba_blur() {
        let mut pixmap = Pixmap::new(9, 9).expect("pixmap");
        let mut mask = vec![0u8; 81];
        for i in [30, 31, 40, 49] {
            pixmap.data_mut()[4 * i..4 * i + 4].copy_from_slice(&[255, 255, 255, 255]);
            mask[i] = 255;
        }
        apply_gaussian_blur(&mut pixmap, 1.2);
        gaussian_blur_channels(&mut mask, 9, 9, 1, 1.2);
        let alpha: Vec<u8> = pixmap.data().chunks_exact(4).map(|px| px[3]).collect();
        assert_eq!(alpha, mask);
        assert!(mask[40] < 255 && mask[39] > 0, "blur spreads the dot");
    }

    #[test]
    fn coverage_blur_uses_a_normalised_gaussian_kernel() {
        let mut row = vec![0, 0, 0, 255, 0, 0, 0];
        gaussian_blur_channels(&mut row, 7, 1, 1, 1.0);
        assert_eq!(row, [1, 14, 62, 102, 62, 14, 1]);
    }

    #[test]
    fn rgba_blur_keeps_the_colour_of_a_translucent_area() {
        let mut pixmap = Pixmap::new(5, 5).expect("pixmap");
        for px in pixmap.data_mut().chunks_exact_mut(4) {
            px.copy_from_slice(&[200, 100, 50, 128]);
        }
        apply_gaussian_blur(&mut pixmap, 1.0);
        for px in pixmap.data().chunks_exact(4) {
            for (got, want) in px.iter().zip([200u8, 100, 50, 128]) {
                assert!(got.abs_diff(want) <= 1, "{px:?}");
            }
        }
    }

    #[test]
    fn non_positive_sigma_leaves_the_buffer_alone() {
        let mut mask = vec![0, 255, 0, 0];
        gaussian_blur_channels(&mut mask, 2, 2, 1, 0.0);
        assert_eq!(mask, [0, 255, 0, 0]);
        let mut pixmap = Pixmap::new(1, 1).expect("pixmap");
        pixmap.data_mut().copy_from_slice(&[200, 100, 50, 3]);
        apply_gaussian_blur(&mut pixmap, 0.0);
        assert_eq!(pixmap.data(), [200, 100, 50, 3]);
    }
}
