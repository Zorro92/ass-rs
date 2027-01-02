//! What the operations on masks make of small and of wide tiles.

use super::{covers, cut_fill, has_room, pad, shift, Arc, CoverageTile, Positioned};
use crate::backends::coverage::Drawn;
use crate::backends::pixel_memory::PixelMemory;

fn sum(tiles: &[Positioned]) -> Option<Positioned> {
    super::sum(tiles, &mut PixelMemory::default())
}

fn tile(width: u32, height: u32, data: &[u8]) -> CoverageTile {
    CoverageTile {
        width,
        height,
        data: Arc::new(data.to_vec()),
    }
}

#[test]
fn a_sum_adds_up_to_full_coverage() {
    let a = (tile(2, 1, &[10, 200]), 0, 0);
    let b = (tile(2, 2, &[50, 60, 70, 80]), 1, 0);
    let (sum, x, y) = sum(&[a, b]).expect("tile");
    assert_eq!((sum.width, sum.height, x, y), (3, 2, 0, 0));
    assert_eq!(sum.data.as_slice(), &[10, 250, 60, 0, 70, 80]);
    let full = (tile(1, 1, &[200]), 4, -3);
    let (twice, x, y) = self::sum(&[full.clone(), full]).expect("tile");
    assert_eq!((twice.data.as_slice(), x, y), ([255].as_slice(), 4, -3));
    assert!(self::sum(&[]).is_none());
}

#[test]
fn a_full_tile_covers_what_it_is_around() {
    let full = (tile(3, 2, &[255; 6]), -1, 4);
    assert!(covers(&full, (-1, 4, 2, 6)));
    assert!(covers(&full, (0, 5, 1, 6)));
    for area in [(-2, 4, 2, 6), (-1, 3, 2, 6), (-1, 4, 3, 6), (-1, 4, 2, 7)] {
        assert!(!covers(&full, area), "{area:?}");
    }
    let holed = (tile(3, 2, &[255, 255, 255, 255, 254, 255]), -1, 4);
    assert!(!covers(&holed, (-1, 4, 2, 6)));
}

#[test]
fn cut_fill_aligns_offset_tiles() {
    let border = (tile(2, 2, &[200, 200, 200, 200]), 5, 7);
    let fill = (tile(1, 1, &[255]), 6, 8);
    let (t, x, y) = cut_fill(&border, &fill);
    assert_eq!((x, y), (5, 7));
    assert_eq!(t.data.as_slice(), &[200, 200, 200, 0]);
}

#[test]
fn cut_fill_clears_border_under_solid_fill() {
    let border = (tile(3, 1, &[255, 255, 255]), 0, 0);
    let fill = (tile(1, 1, &[255]), 1, 0);
    let (t, x, y) = cut_fill(&border, &fill);
    assert_eq!((x, y), (0, 0));
    assert_eq!(t.data.as_slice(), &[255, 0, 255]);
}

#[test]
fn pad_adds_empty_pixels_around_the_tile() {
    let (t, x, y) = pad(&(tile(2, 1, &[7, 9]), 5, -3), 1);
    assert_eq!((t.width, t.height, x, y), (4, 3, 4, -4));
    assert_eq!(t.data.as_slice(), &[0, 0, 0, 0, 0, 7, 9, 0, 0, 0, 0, 0]);
    let (same, x, y) = pad(&(tile(2, 1, &[7, 9]), 5, -3), 0);
    assert_eq!((same.data.as_slice(), x, y), (&[7, 9][..], 5, -3));
}

#[test]
fn shift_hands_part_of_each_pixel_to_the_next() {
    let source = (tile(2, 1, &[255, 100]), 3, 4);
    let (t, x, y) = shift(&source, (16, 0), (true, true));
    assert_eq!((t.width, t.height, x, y), (3, 2, 3, 4));
    assert_eq!(t.data.as_slice(), &[192, 138, 25, 0, 0, 0]);
    let (t, _, _) = shift(&source, (0, 32), (true, true));
    assert_eq!(t.data.as_slice(), &[128, 50, 0, 127, 50, 0]);
}

#[test]
fn shift_leaves_the_last_pixels_what_they_have_without_room() {
    let source = (tile(2, 2, &[255, 100, 8, 4]), 3, 4);
    let (t, x, y) = shift(&source, (32, 32), (false, false));
    assert_eq!((t.width, t.height, x, y), (2, 2, 3, 4));
    assert_eq!(t.data.as_slice(), &[64, 114, 68, 121]);
    let (t, _, _) = shift(&source, (32, 0), (false, true));
    assert_eq!((t.width, t.height), (2, 3));
    assert_eq!(t.data.as_slice(), &[128, 227, 4, 8, 0, 0]);
}

#[test]
fn there_is_room_beside_a_tile_whose_size_is_rounded_up() {
    let empty = |width: u32, height: u32| tile(width, height, &vec![0; (width * height) as usize]);
    assert_eq!(has_room(&[]), (false, false));
    assert_eq!(has_room(&[(empty(16, 15), 0, 0)]), (false, true));
    let tiles = [(empty(16, 32), 0, 0), (empty(4, 16), 2, 16)];
    assert_eq!(has_room(&tiles), (true, false));
}

#[test]
fn cut_fill_halves_partial_fill_at_edges() {
    let border = (tile(2, 1, &[200, 100]), 0, 0);
    let fill = (tile(2, 1, &[100, 100]), 0, 0);
    let (t, _, _) = cut_fill(&border, &fill);
    assert_eq!(t.data.as_slice(), &[150, 0]);
}

#[test]
fn only_empty_sides_are_trimmed() {
    let trimmed = |data: [u8; 9], size| {
        let pixels = data.to_vec();
        let drawn = Drawn {
            size: super::trimmed(&pixels, (3, 3), size),
            stride: 3,
            pixels,
            corner: (0, 0),
        };
        let (width, height) = drawn.size;
        (width, height, drawn.packed())
    };
    let corner = [1, 2, 0, 3, 4, 0, 0, 0, 0];
    assert_eq!(trimmed(corner, (2, 2)), (2, 2, vec![1, 2, 3, 4]));
    assert_eq!(trimmed(corner, (3, 9)), (3, 3, corner.to_vec()));
    assert_eq!(trimmed(corner, (1, 2)), (3, 3, corner.to_vec()));
    assert_eq!(trimmed(corner, (2, 1)), (3, 3, corner.to_vec()));
}

/// A single covered pixel counts, and so do two whose bits are the same.
#[test]
fn a_wide_tile_is_trimmed_if_all_of_its_sides_are_empty() {
    let trimmed = |covered: &[usize]| {
        let mut data = vec![0; 3 * 40];
        covered.iter().for_each(|&at| data[at] = 7);
        super::trimmed(&data, (40, 3), (4, 2))
    };
    assert_eq!(trimmed(&[0, 43]), (4, 2));
    for at in (4..40).chain(44..119) {
        assert_eq!(trimmed(&[at]), (40, 3), "{at}");
        assert_eq!(trimmed(&[at, at + 1]), (40, 3), "{at} and the next");
    }
}

/// Pixels that are empty or full more often than others.
fn pixels(count: usize, state: &mut u32) -> Vec<u8> {
    let pixel = |_| {
        *state ^= *state << 13;
        *state ^= *state >> 17;
        *state ^= *state << 5;
        match *state % 4 {
            0 => 0,
            1 => 255,
            _ => (*state >> 8) as u8,
        }
    };
    (0..count).map(pixel).collect()
}

#[test]
fn masks_of_any_width_are_added_and_cut_pixel_by_pixel() {
    let mut state = 0x2545_f491;
    for width in 1..100 {
        for skipped in [0, 1, 5] {
            let (below, above) = (pixels(3 * 110, &mut state), pixels(2 * width, &mut state));
            let border = (tile(110, 3, &below), 0, 0);
            let over = (tile(width as u32, 2, &above), skipped, 1);
            let made = |change: fn(u8, u8) -> u8| {
                let mut made = below.clone();
                for (at, &other) in above.iter().enumerate() {
                    let pixel = &mut made[110 * (1 + at / width) + skipped as usize + at % width];
                    *pixel = change(*pixel, other);
                }
                made
            };
            let (cut, ..) = cut_fill(&border, &over);
            let expected = made(|a, b| if a > b { a - b / 2 } else { 0 });
            assert_eq!(*cut.data, expected, "{width} from {skipped}");
            let (sum, ..) = sum(&[border, over]).expect("tiles");
            assert_eq!(
                *sum.data,
                made(u8::saturating_add),
                "{width} from {skipped}"
            );
        }
    }
}

#[test]
fn masks_of_any_width_are_shifted_pixel_by_pixel() {
    let mut state = 0x2545_f491;
    for width in 1..70 {
        let source = (tile(width as u32, 3, &pixels(3 * width, &mut state)), 0, 0);
        for (part, room) in [((19, 41), (true, true)), ((63, 1), (false, false))] {
            let (to_right, down) = part;
            let size = (width + usize::from(room.0), 3 + usize::from(room.1));
            let share = |coverage: u8, part: u8| u16::from(coverage) * u16::from(part) / 64;
            let moved = |line: &[u8], count: usize, part: u8| {
                let mut moved: Vec<u16> =
                    line.iter().chain(&[0]).map(|&pixel| pixel.into()).collect();
                for (at, &pixel) in line.iter().enumerate() {
                    moved[at] -= share(pixel, part);
                    let next = if at + 1 < count { at + 1 } else { at };
                    moved[next] += share(pixel, part);
                }
                moved.truncate(count);
                moved
                    .into_iter()
                    .map(|pixel| pixel.min(255) as u8)
                    .collect::<Vec<_>>()
            };
            let rows = source.0.data.chunks_exact(width);
            let rows: Vec<_> = rows.map(|row| moved(row, size.0, to_right)).collect();
            let columns = (0..size.0).map(|x| {
                let column: Vec<u8> = rows.iter().map(|row| row[x]).collect();
                moved(&column, size.1, down)
            });
            let columns: Vec<_> = columns.collect();
            let (shifted, ..) = shift(&source, part, room);
            let expected = (0..size.0 * size.1).map(|at| columns[at % size.0][at / size.0]);
            assert_eq!(
                *shifted.data,
                expected.collect::<Vec<_>>(),
                "{width} {part:?}"
            );
        }
    }
}
