//! The cascade blur against libass 0.17.5's own `ass_gaussian_blur` (C
//! engine): the expected sizes, offsets and FNV-1a hashes below come from
//! running libass's `ass_blur.c` and `c/c_blur.c` on the same images.

use super::{can_blur, gaussian_blur, gaussian_blur_in_place, BlurMemory, Blurred, PixelMemory};

/// The test images: xorshift32 noise with about a third of the pixels empty.
fn image(width: usize, height: usize, mut seed: u32) -> Vec<u8> {
    (0..width * height)
        .map(|_| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            if seed % 3 == 0 {
                0
            } else {
                seed.to_le_bytes()[1]
            }
        })
        .collect()
}

fn fnv1a(data: &[u8]) -> u64 {
    data.iter().fold(0xcbf2_9ce4_8422_2325, |hash, &byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

#[test]
fn a_dot_spreads_exactly_like_libass() {
    let blurred = gaussian_blur(&[255], 1, 1, 1.0, 1.0);
    #[rustfmt::skip]
    let expected = vec![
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
    assert_eq!(
        blurred,
        Blurred {
            width: 9,
            height: 9,
            left: -4,
            top: -4,
            data: expected,
        }
    );
}

#[test]
fn noise_blurs_exactly_like_libass_at_every_level() {
    type Case = (usize, usize, u32, f64, f64, (i32, i32, usize, usize), u64);
    #[rustfmt::skip]
    let cases: [Case; 22] = [
        (13, 9, 0x2545_f491, 0.2, 0.2, (-4, -4, 21, 17), 0x119c_bfe8_33fd_8af6),
        (13, 9, 0x2545_f491, 0.7, 0.7, (-4, -4, 21, 17), 0x45f9_9294_9c87_3ffd),
        (13, 9, 0x2545_f491, 2.0, 2.0, (-5, -5, 23, 19), 0x301b_056c_ee0b_a522),
        (13, 9, 0x2545_f491, 4.7, 4.7, (-7, -7, 27, 23), 0x3709_088a_fc6b_b6e3),
        (13, 9, 0x2545_f491, 5.5, 5.5, (-8, -8, 29, 25), 0x5c62_3198_5688_0cdc),
        (13, 9, 0x2545_f491, 9.0, 9.0, (-12, -12, 38, 34), 0x3875_c7f6_78cb_0bdd),
        (13, 9, 0x2545_f491, 40.0, 40.0, (-28, -28, 72, 68), 0x9379_6ad8_c80d_dfd8),
        (13, 9, 0x2545_f491, 300.0, 300.0, (-76, -76, 172, 164), 0x6c03_cd7e_4e7f_1020),
        (13, 9, 0x2545_f491, 3.0, 50.0, (-6, -32, 25, 76), 0xbac6_9d56_8175_452e),
        (13, 9, 0x2545_f491, 5.5, 100.0, (-8, -40, 29, 92), 0x4878_a3a2_3601_dc2a),
        (13, 9, 0x2545_f491, 100.0, 4.7, (-40, -7, 96, 23), 0x2ee0_f893_8992_b203),
        (40, 23, 0x0123_4567, 0.2, 0.2, (-4, -4, 48, 31), 0x3d14_15c0_c9b1_2790),
        (40, 23, 0x0123_4567, 0.7, 0.7, (-4, -4, 48, 31), 0xf472_c934_3d2e_9bab),
        (40, 23, 0x0123_4567, 2.0, 2.0, (-5, -5, 50, 33), 0xefe6_26a8_8915_db82),
        (40, 23, 0x0123_4567, 4.7, 4.7, (-7, -7, 54, 37), 0x3ab5_b729_5e4c_3cb0),
        (40, 23, 0x0123_4567, 5.5, 5.5, (-8, -8, 56, 39), 0xe773_9a59_b2b0_2e64),
        (40, 23, 0x0123_4567, 9.0, 9.0, (-12, -12, 64, 48), 0xf98f_73da_d172_c8b1),
        (40, 23, 0x0123_4567, 40.0, 40.0, (-28, -28, 96, 80), 0x96eb_5719_9dba_e445),
        (40, 23, 0x0123_4567, 300.0, 300.0, (-76, -76, 196, 180), 0xbc5c_dd8e_bd7e_1034),
        (40, 23, 0x0123_4567, 3.0, 50.0, (-6, -32, 52, 88), 0x4e9a_4003_1c24_842c),
        (40, 23, 0x0123_4567, 5.5, 100.0, (-8, -40, 56, 104), 0xfa8c_1446_3302_e032),
        (40, 23, 0x0123_4567, 100.0, 4.7, (-40, -7, 120, 37), 0x5d2b_280f_533f_37ff),
    ];
    for (width, height, seed, r2x, r2y, (left, top, w, h), hash) in cases {
        let blurred = gaussian_blur(&image(width, height, seed), width, height, r2x, r2y);
        assert_eq!(
            (blurred.left, blurred.top, blurred.width, blurred.height),
            (left, top, w, h),
            "{width}x{height} r2 {r2x}/{r2y}"
        );
        assert_eq!(
            fnv1a(&blurred.data),
            hash,
            "{width}x{height} r2 {r2x}/{r2y}"
        );
    }
}

#[test]
fn tiny_or_empty_blurs_leave_the_bitmap_alone() {
    let source = image(5, 4, 7);
    let unchanged = gaussian_blur(&source, 5, 4, 0.001, 0.0);
    assert_eq!((unchanged.left, unchanged.top, unchanged.width), (0, 0, 5));
    assert_eq!(unchanged.data, source);
    assert_eq!(gaussian_blur(&[], 0, 0, 4.0, 4.0).data, Vec::<u8>::new());
}

#[test]
fn malformed_bitmaps_come_back_unchanged() {
    for (width, height, len) in [(0, 3, 0), (3, 0, 0), (4, 4, 8)] {
        let source = vec![255; len];
        let blurred = gaussian_blur(&source, width, height, 4.0, 4.0);
        assert_eq!((blurred.width, blurred.height), (width, height));
        assert_eq!((blurred.left, blurred.top), (0, 0));
        assert_eq!(blurred.data, source);
    }
}

#[test]
fn a_blur_in_one_direction_still_runs() {
    let mut dot = vec![0u8; 9];
    dot[4] = 255;
    let blurred = gaussian_blur(&dot, 3, 3, 0.0, 4.0);
    assert!(blurred.height > 3);
    assert!(blurred.data.iter().filter(|&&v| v > 0).count() > 1);
}

#[test]
fn in_place_blur_keeps_the_source_window() {
    let mut mask = vec![0u8; 21 * 21];
    mask[10 * 21 + 10] = 255;
    let full = gaussian_blur(&mask, 21, 21, 1.0, 1.0);
    gaussian_blur_in_place(&mut mask, 21, 21, 1.0);
    for y in 0..21 {
        let start = (y + 4) * full.width + 4;
        assert_eq!(mask[y * 21..(y + 1) * 21], full.data[start..start + 21]);
    }
    assert_eq!(mask[10 * 21 + 10], 40);
}

#[test]
fn memory_that_was_used_before_changes_no_blur() {
    let (mut memory, mut pixels) = (BlurMemory::default(), PixelMemory::default());
    for (width, height, r2x, r2y) in [
        (70, 50, 40.0, 40.0),
        (3, 2, 1.0, 1.0),
        (31, 60, 0.3, 300.0),
        (9, 1, 5.5, 2.0),
        (90, 7, 20.0, 0.0),
        (1, 1, 11.0, 11.0),
    ] {
        let source = image(width, height, 0x2545_f491);
        let blurred = memory.blur(&source, (width, height), r2x, r2y, &mut pixels);
        let expected = gaussian_blur(&source, width, height, r2x, r2y);
        assert!(blurred == expected, "{width}x{height} r2 {r2x}/{r2y}");
    }
}

#[test]
fn memory_is_given_back_once_nothing_is_blurred() {
    let (mut memory, mut pixels) = (BlurMemory::default(), PixelMemory::default());
    let mut kept_after_blurs = |blurs: usize| {
        for _ in 0..blurs {
            let _ = memory.blur(&[255; 400], (20, 20), 4.0, 4.0, &mut pixels);
        }
        memory.drop_unused();
        memory.kept_bytes()
    };
    let first = kept_after_blurs(1);
    let whole_rows = 2 * 2 * 20 * 16;
    assert!(first > whole_rows);
    assert!(kept_after_blurs(3) >= first);
    assert_eq!(kept_after_blurs(0), 0);
}

/// This blur makes a picture 8 pixels wider and higher, and rows end at a
/// multiple of 16.
#[test]
fn only_pictures_up_to_a_size_are_blurred() {
    let is_blurred = |width, height| can_blur((width, height), 1.0, 1.0);
    assert_eq!(i32::MAX / 4 / 16_016, 33_520);
    assert!(is_blurred(16_000, 33_512) && !is_blurred(16_000, 33_513));
    assert!(is_blurred(16_008, 33_512) && !is_blurred(16_009, 33_512));
}
