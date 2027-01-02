//! Software-raster Gaussian blur used by the CPU backend: libass's cascade
//! approximation (see [`super::cascade_blur`]), applied per channel.
//!
//! The sigma/`blur_scale` mapping is backend-agnostic (it mirrors libass's
//! `blur_radius_scale`).

use std::sync::Arc;

use tiny_skia::Pixmap;

use super::be_blur;
use super::cascade_blur::{self, gaussian_blur_in_place, BlurMemory, Blurred, Reach};
use super::coverage::ops::{pad, Positioned};
use super::coverage::CoverageTile;
use super::pixel_memory::PixelMemory;

/// The standard deviation of a `\blur` with `radius` in screen pixels
/// (libass's `blur_radius_scale`, `2 / sqrt(ln 256)`).
pub(crate) fn blur_sigma(radius: f32) -> f32 {
    radius * 2.0 / 256.0_f32.ln().sqrt()
}

/// The precision of a blur, as a part of the full range of a pixel.
const PRECISION: f64 = 1.0 / 256.0;

/// The deviation, in pixels, around which the steps between two blurs start to
/// widen.
const STEP_SCALE: f64 = 32.0;

/// The step that a `\blur` with `radius` in screen pixels is rounded to, as in
/// libass (`quantize_blur`): the steps are an eighth of a pixel apart at first
/// and widen as the difference between two blurs gets harder to see. Slowly
/// animated blurs share their steps.
pub(crate) fn blur_step(radius: f64) -> u32 {
    (relative_sigma(radius).ln_1p() / PRECISION).round_ties_even() as u32
}

/// The standard deviation of a `\blur` with `radius` over [`STEP_SCALE`].
fn relative_sigma(radius: f64) -> f64 {
    radius.max(0.0) * 2.0 / 256.0_f64.ln().sqrt() / STEP_SCALE
}

/// The place `offset` in pixels of a shadow with this blur `radius`, in 64ths of a
/// pixel. As in libass (`quantize_blur`), it is a whole number of eighths, and
/// of twice as much each time that the steps between two blurs have become
/// twice as wide: nobody sees a strongly blurred shadow move by less.
pub(crate) fn shadow_place(offset: f64, radius: f64) -> i32 {
    let widened = 1.0 + relative_sigma(radius);
    let doublings = (widened.to_bits() >> (f64::MANTISSA_DIGITS - 1)) - 1023;
    let step = 8_i32 << doublings.min(20);
    let place = (offset * 64.0).round_ties_even() as i32;
    place.saturating_add(step / 2 - 1) & -step
}

/// The variance of the blur at `step`.
fn step_variance(step: u32) -> f64 {
    let sigma = (PRECISION * f64::from(step)).exp_m1() * STEP_SCALE;
    sigma * sigma
}

/// The reach of a `\blur` with the `radius` in screen pixels across and down, or
/// `None` when it changes nothing.
pub(crate) fn blur_reach(radius: (f64, f64)) -> Option<(Reach, Reach)> {
    let (x, y) = (blur_step(radius.0), blur_step(radius.1));
    ((x, y) != (0, 0)).then(|| (Reach::of(step_variance(x)), Reach::of(step_variance(y))))
}

/// Whether libass gives a mask of this width and height such a `\blur` at all.
pub(crate) fn can_blur(size: (i64, i64), radius: (f64, f64)) -> bool {
    let variance = |radius| step_variance(blur_step(radius));
    cascade_blur::can_blur(size, variance(radius.0), variance(radius.1))
}

/// `tile` softened by a `\blur` with the `radius` in screen pixels across and
/// down and by a `\be` with these `passes`, and grown by as much as they
/// spread. libass makes room for the `\be` first (`ass_composite_construct`).
pub(crate) fn blur_tile(
    tile: Positioned,
    radius: (f64, f64),
    passes: u32,
    blurs: &mut BlurMemory,
    memory: &mut PixelMemory,
) -> Positioned {
    let steps = (blur_step(radius.0), blur_step(radius.1));
    if steps == (0, 0) && passes == 0 {
        return tile;
    }
    let (tile, x, y) = match be_blur::padding(passes) {
        0 => tile,
        padding => pad(&tile, padding),
    };
    let (width, height) = (tile.width as usize, tile.height as usize);
    let mut blurred = if steps == (0, 0) {
        Blurred {
            width,
            height,
            left: 0,
            top: 0,
            data: Arc::unwrap_or_clone(tile.data),
        }
    } else {
        let (r2x, r2y) = (step_variance(steps.0), step_variance(steps.1));
        blurs.blur(&tile.data, (width, height), r2x, r2y, memory)
    };
    let (width, height) = (blurred.width, blurred.height);
    if passes > 0 {
        be_blur::blur(&mut blurred.data, width, height, 1, passes);
    }
    let tile = CoverageTile {
        width: width as u32,
        height: height as u32,
        data: memory.share(blurred.data),
    };
    (tile, x + blurred.left, y + blurred.top)
}

/// Apply a Gaussian blur of standard deviation `sigma` (screen pixels) to a
/// pixmap, keeping its size.
///
/// [`blur_sigma`] gives the deviation of a `\blur`. Callers leave an empty
/// margin for the spread.
///
/// The pixmap holds premultiplied colour, so each channel is blurred as it
/// is: a one-colour shape comes out as that colour times its blurred
/// coverage, as libass colours its blurred bitmap.
pub(crate) fn apply_gaussian_blur(pixmap: &mut Pixmap, sigma: f32) {
    let (width, height) = (pixmap.width() as usize, pixmap.height() as usize);
    gaussian_blur_channels(pixmap.data_mut(), width, height, 4, sigma);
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

    use super::{
        apply_gaussian_blur, blur_step, gaussian_blur_channels, shadow_place, step_variance,
    };

    #[test]
    fn blurs_are_rounded_to_the_steps_of_libass() {
        for (radius, step, sigma) in [
            (-1.0, 0, 0.0),
            (0.0, 0, 0.0),
            (0.05, 0, 0.0),
            (0.08, 1, 0.1252),
            (0.6, 4, 0.5039),
            (1.0, 7, 0.8871),
            (2.5, 16, 2.0638),
            (20.0, 109, 16.9851),
            (100.0, 332, 85.0511),
        ] {
            assert_eq!(blur_step(radius), step, "{radius}");
            let deviation = step_variance(step).sqrt();
            assert!((deviation - sigma).abs() < 1e-4, "{radius}: {deviation}");
        }
    }

    #[test]
    fn a_shadow_is_placed_as_precisely_as_its_blur_shows() {
        for (offset, place) in [
            (0.0, 0),
            (2.5, 160),
            (-0.25, -16),
            (0.0625, 0),
            (0.08, 8),
            (0.96, 64),
            (-3.0, -192),
        ] {
            assert_eq!(shadow_place(offset, 0.0), place, "{offset}");
        }
        let places = [37.6, 37.7, 113.0, 113.1, 264.0].map(|radius| shadow_place(8.83, radius));
        assert_eq!(places, [568, 560, 560, 576, 576]);
        assert_eq!(shadow_place(f64::MAX, f64::MAX), i32::MAX & -(8 << 20));
    }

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
            px.copy_from_slice(&[100, 50, 25, 128]);
        }
        apply_gaussian_blur(&mut pixmap, 1.0);
        let center = &pixmap.data()[48..52];
        assert!(
            center[3] > 64 && center[3] < 128,
            "edges fade in: {center:?}"
        );
        for px in pixmap.data().chunks_exact(4).filter(|px| px[3] >= 64) {
            let alpha = u32::from(px[3]);
            for (&got, want) in px[..3].iter().zip([200u32, 100, 50]) {
                let straight = u32::from(got) * 255 / alpha;
                assert!(straight.abs_diff(want) <= 6, "{px:?}");
            }
        }
    }

    #[test]
    fn blurred_drawing_stays_premultiplied() {
        let mut pixmap = Pixmap::new(20, 20).expect("pixmap");
        let square = tiny_skia::Rect::from_xywh(7.0, 7.0, 6.0, 6.0).expect("rect");
        let mut paint = tiny_skia::Paint::default();
        paint.set_color_rgba8(255, 255, 255, 255);
        pixmap.fill_rect(square, &paint, tiny_skia::Transform::identity(), None);
        apply_gaussian_blur(&mut pixmap, 2.0);
        for px in pixmap.data().chunks_exact(4) {
            assert!(px[..3].iter().all(|&c| c <= px[3]), "{px:?}");
        }
        let edge = &pixmap.data()[4 * (10 * 20 + 3)..4 * (10 * 20 + 4)];
        assert!(edge[3] > 0 && edge[3] < 128, "the glow fades out: {edge:?}");
    }

    #[test]
    fn non_positive_sigma_leaves_the_buffer_alone() {
        let mut mask = vec![0, 255, 0, 0];
        gaussian_blur_channels(&mut mask, 2, 2, 1, 0.0);
        assert_eq!(mask, [0, 255, 0, 0]);
        gaussian_blur_channels(&mut mask, 2, 2, 1, -2.0);
        assert_eq!(mask, [0, 255, 0, 0]);
        let mut pixmap = Pixmap::new(1, 1).expect("pixmap");
        pixmap.data_mut().copy_from_slice(&[2, 1, 0, 3]);
        apply_gaussian_blur(&mut pixmap, 0.0);
        assert_eq!(pixmap.data(), [2, 1, 0, 3]);
    }
}
