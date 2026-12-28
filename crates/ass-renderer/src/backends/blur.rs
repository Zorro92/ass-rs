//! Software-raster Gaussian blur used by the CPU backend: libass's cascade
//! approximation (see [`super::cascade_blur`]), applied per channel.
//!
//! The sigma/`blur_scale` mapping is backend-agnostic (it mirrors libass's
//! `blur_radius_scale`).

use tiny_skia::Pixmap;

use super::cascade_blur::gaussian_blur_in_place;

/// Apply a Gaussian blur of standard deviation `sigma` (screen pixels) to a
/// pixmap, keeping its size.
///
/// Callers map their source blur amount to `sigma`: a `\blur` of `b` at a
/// frame/PlayRes ratio `s` becomes `sigma = b * s * 2/sqrt(ln 256)` (libass
/// `blur_radius_scale`, ass_render.c:2539, where `restore_blur` returns the
/// variance), so `\blur4` at a 1:1 render is sigma ~= 3.4px; `\be` edge
/// softening uses a gentler factor. A flat box blur would lower the peak and
/// wash the glyph centre out at larger radii; the Gaussian keeps a bright
/// centre with a soft falloff. Callers leave an empty margin for the spread.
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

/// Apply a Gaussian blur of standard deviation `sigma` to a `width * height`
/// buffer of interleaved `channels`-byte pixels (1 for an A8 coverage mask, 4
/// for RGBA), each channel blurred on its own with libass's cascade blur.
/// What spreads past the buffer's edges is dropped, and nothing outside it is
/// read in.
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
    let r2 = f64::from(sigma) * f64::from(sigma);
    if channels == 1 {
        gaussian_blur_in_place(data, width, height, r2);
        return;
    }
    let mut plane = vec![0; width * height];
    for channel in 0..channels {
        for (value, pixel) in plane.iter_mut().zip(data.chunks_exact(channels)) {
            *value = pixel[channel];
        }
        gaussian_blur_in_place(&mut plane, width, height, r2);
        for (value, pixel) in plane.iter().zip(data.chunks_exact_mut(channels)) {
            pixel[channel] = *value;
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
    fn coverage_blur_spreads_a_dot_like_libass() {
        let mut mask = vec![0; 81];
        mask[40] = 255;
        gaussian_blur_channels(&mut mask, 9, 9, 1, 1.0);
        #[rustfmt::skip]
        let libass = [
            0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 1, 0, 0, 0, 0,
            0, 0, 0, 3, 5, 3, 0, 0, 0,
            0, 0, 4, 15, 25, 15, 4, 0, 0,
            0, 1, 5, 25, 40, 25, 5, 1, 0,
            0, 0, 4, 15, 25, 15, 4, 0, 0,
            0, 0, 0, 3, 5, 3, 0, 0, 0,
            0, 0, 0, 0, 1, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0,
        ];
        assert_eq!(mask, libass);
    }

    #[test]
    fn rgba_blur_keeps_the_colour_of_a_translucent_area() {
        let mut pixmap = Pixmap::new(5, 5).expect("pixmap");
        for px in pixmap.data_mut().chunks_exact_mut(4) {
            px.copy_from_slice(&[200, 100, 50, 128]);
        }
        apply_gaussian_blur(&mut pixmap, 1.0);
        let center = &pixmap.data()[48..52];
        assert!(
            center[3] > 64 && center[3] < 128,
            "edges fade in: {center:?}"
        );
        for px in pixmap.data().chunks_exact(4).filter(|px| px[3] >= 32) {
            for (got, want) in px[..3].iter().zip([200u8, 100, 50]) {
                assert!(got.abs_diff(want) <= 4, "{px:?}");
            }
        }
    }

    #[test]
    fn non_positive_sigma_leaves_the_buffer_alone() {
        let mut mask = vec![0, 255, 0, 0];
        gaussian_blur_channels(&mut mask, 2, 2, 1, 0.0);
        assert_eq!(mask, [0, 255, 0, 0]);
        gaussian_blur_channels(&mut mask, 2, 2, 1, -2.0);
        assert_eq!(mask, [0, 255, 0, 0]);
        let mut pixmap = Pixmap::new(1, 1).expect("pixmap");
        pixmap.data_mut().copy_from_slice(&[200, 100, 50, 3]);
        apply_gaussian_blur(&mut pixmap, 0.0);
        assert_eq!(pixmap.data(), [200, 100, 50, 3]);
    }
}
