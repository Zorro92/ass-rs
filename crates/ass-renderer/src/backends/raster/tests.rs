use super::{Rasterizer, Segment, SMALL_SHAPE};
use crate::backends::whole_path::WholePath;
use tiny_skia::{FillRule, Mask, PathBuilder, Transform};

/// Fill `build` into an A8 mask with our rasterizer.
fn ours(width: usize, height: usize, build: impl Fn(&mut Rasterizer)) -> Vec<u8> {
    let mut r = Rasterizer::new(width, height);
    build(&mut r);
    r.finish()
}

/// Fill the same path into an A8 mask with tiny-skia (the reference).
fn skia(width: u32, height: u32, path: &tiny_skia::Path) -> Vec<u8> {
    let mut mask = Mask::new(width, height).unwrap();
    mask.fill_path(path, FillRule::Winding, true, Transform::identity());
    mask.data().to_vec()
}

/// Mean and max absolute per-pixel difference between two A8 buffers.
fn diff(a: &[u8], b: &[u8]) -> (f64, u8) {
    let mut sum = 0u64;
    let mut max = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        let d = x.abs_diff(*y);
        sum += u64::from(d);
        max = max.max(d);
    }
    (sum as f64 / a.len() as f64, max)
}

#[test]
fn solid_rect_is_fully_covered() {
    // A rectangle aligned to pixel centres should be ~255 inside.
    let cov = ours(10, 10, |r| {
        r.line(2.0, 2.0, 8.0, 2.0);
        r.line(8.0, 2.0, 8.0, 8.0);
        r.line(8.0, 8.0, 2.0, 8.0);
        r.line(2.0, 8.0, 2.0, 2.0);
    });
    assert_eq!(cov[5 * 10 + 5], 255, "centre of rect must be solid");
    assert_eq!(cov[0], 0, "outside the rect must be empty");
}

#[test]
fn matches_tiny_skia_on_rect() {
    let mut pb = PathBuilder::new();
    pb.move_to(2.3, 2.7);
    pb.line_to(8.6, 2.7);
    pb.line_to(8.6, 8.1);
    pb.line_to(2.3, 8.1);
    pb.close();
    let path = pb.finish().unwrap();
    let s = skia(12, 12, &path);
    let o = ours(12, 12, |r| {
        r.line(2.3, 2.7, 8.6, 2.7);
        r.line(8.6, 2.7, 8.6, 8.1);
        r.line(8.6, 8.1, 2.3, 8.1);
        r.line(2.3, 8.1, 2.3, 2.7);
    });
    // Cross-engine AA conventions differ at edges; bound the discrepancy
    // well below a structural error (a wrong rasterizer means mean >> 10).
    let (mean, max) = diff(&o, &s);
    assert!(mean < 4.0, "mean A8 diff vs tiny-skia too high: {mean}");
    assert!(max < 40, "max A8 diff vs tiny-skia too high: {max}");
}

#[test]
fn matches_tiny_skia_on_triangle() {
    let mut pb = PathBuilder::new();
    pb.move_to(4.0, 1.5);
    pb.line_to(14.2, 12.8);
    pb.line_to(1.7, 13.3);
    pb.close();
    let path = pb.finish().unwrap();
    let s = skia(16, 16, &path);
    let o = ours(16, 16, |r| {
        r.line(4.0, 1.5, 14.2, 12.8);
        r.line(14.2, 12.8, 1.7, 13.3);
        r.line(1.7, 13.3, 4.0, 1.5);
    });
    let (mean, max) = diff(&o, &s);
    assert!(mean < 4.0, "mean A8 diff vs tiny-skia too high: {mean}");
    assert!(max < 40, "max A8 diff vs tiny-skia too high: {max}");
}

#[test]
fn matches_tiny_skia_with_curves() {
    // A rounded blob built from quadratics, in both engines.
    let mut pb = PathBuilder::new();
    pb.move_to(6.0, 2.0);
    pb.quad_to(14.0, 3.0, 13.0, 10.0);
    pb.quad_to(12.0, 17.0, 5.0, 16.0);
    pb.quad_to(2.0, 15.0, 3.0, 8.0);
    pb.quad_to(3.5, 3.0, 6.0, 2.0);
    pb.close();
    let path = pb.finish().unwrap();
    let s = skia(18, 18, &path);
    let o = ours(18, 18, |r| {
        r.quad(6.0, 2.0, 14.0, 3.0, 13.0, 10.0);
        r.quad(13.0, 10.0, 12.0, 17.0, 5.0, 16.0);
        r.quad(5.0, 16.0, 2.0, 15.0, 3.0, 8.0);
        r.quad(3.0, 8.0, 3.5, 3.0, 6.0, 2.0);
    });
    let (mean, max) = diff(&o, &s);
    assert!(mean < 3.0, "mean A8 diff vs tiny-skia too high: {mean}");
    assert!(max < 40, "max A8 diff vs tiny-skia too high: {max}");
}

/// The areas that lines are sorted into are cut at multiples of 16 pixels.
#[test]
fn corners_and_edges_between_tiles_are_drawn_once() {
    for corners in [
        [(1, 12), (16, 20), (16, 4)],
        [(8, 20), (4, 16), (1, 1)],
        [(1, 48), (48, 24), (8, 1)],
    ] {
        let [a, b, c] = corners.map(|(x, y): (u8, u8)| (f32::from(x), f32::from(y)));
        let coverage = ours(64, 64, |r| {
            for (from, to) in [(a, b), (b, c), (c, a)] {
                r.line(from.0, from.1, to.0, to.1);
            }
        });
        let mut path = PathBuilder::new();
        path.move_to(a.0, a.1);
        path.line_to(b.0, b.1);
        path.line_to(c.0, c.1);
        path.close();
        let (_, max) = diff(&coverage, &skia(64, 64, &path.finish().unwrap()));
        assert!(max < 40, "{corners:?}: {max}");
    }
}

/// Four by four samples from the C rasterizer in libass 0.17.5.
#[test]
fn libass_triangle() {
    let cov = ours(4, 4, |r| {
        let [a, b, c] = [(12., 17.), (226., 48.), (63., 207.)].map(|(x, y)| (x / 64., y / 64.));
        for (from, to) in [(a, b), (b, c), (c, a)] {
            r.line(from.0, from.1, to.0, to.1);
        }
    });
    assert_eq!(
        cov,
        [122, 139, 103, 31, 123, 255, 193, 3, 55, 187, 0, 0, 1, 6, 0, 0]
    );
}

#[test]
fn libass_quadratic() {
    let cov = ours(4, 4, |r| {
        r.quad(
            12. / 64.,
            17. / 64.,
            145. / 64.,
            325. / 64.,
            248. / 64.,
            19. / 64.,
        );
        r.line(248. / 64., 19. / 64., 12. / 64., 17. / 64.);
    });
    assert_eq!(
        cov,
        [113, 185, 183, 130, 35, 252, 255, 84, 0, 84, 132, 0, 0, 0, 0, 0]
    );
}

#[test]
fn libass_cubic() {
    let cov = ours(4, 4, |r| {
        r.cubic(
            0.,
            0.,
            12. / 64.,
            300. / 64.,
            226. / 64.,
            300. / 64.,
            255. / 64.,
            12. / 64.,
        );
        r.line(255. / 64., 12. / 64., 0., 0.);
    });
    assert_eq!(
        cov,
        [218, 239, 227, 185, 163, 255, 255, 146, 90, 255, 255, 60, 0, 94, 72, 0]
    );
}

#[test]
fn an_empty_window_has_no_coverage() {
    for (w, h) in [(0, 8), (8, 0)] {
        let mask = ours(w, h, |r| {
            r.line(-1., -1., 4., 1.);
            r.line(4., 1., 2., 4.);
            r.line(2., 4., -1., -1.);
        });
        assert!(mask.is_empty());
    }
}

/// The coverage of the first 40 by 40 pixels of what `raster` has the edges of.
fn drawn(raster: &mut Rasterizer) -> Option<Vec<u8>> {
    let grid = raster.grid()?;
    Some(raster.render((0, 0, 40, 40), grid))
}

#[test]
fn a_rasterizer_draws_one_shape_after_the_other() {
    let shape = |right, bottom| WholePath::polygon(&[(64, 90), (right, 0), (400, bottom)]);
    let (wide, high) = (shape(2000, 800), shape(700, 2400));
    let mut raster = Rasterizer::default();
    for sides in [
        &[&wide, &high][..],
        &[&high],
        &[],
        &[&high, &wide],
        &[&wide],
    ] {
        raster.set(sides.iter().copied(), Some);
        let mut fresh = Rasterizer::default();
        fresh.set(sides.iter().copied(), Some);
        let expected = drawn(&mut fresh);
        assert_eq!(expected.is_some(), !sides.is_empty());
        assert!(drawn(&mut raster) == expected, "{} sides", sides.len());
    }
    assert!(raster.kept_bytes() > 0);
}

#[test]
fn all_lists_count_as_memory() {
    let mut raster = Rasterizer {
        lines: Vec::with_capacity(3),
        list: Vec::with_capacity(50),
        waiting: Vec::with_capacity(700),
        ..Rasterizer::default()
    };
    let expected = 3 * size_of::<Segment>() + 750 * size_of::<u32>();
    assert_eq!(raster.kept_bytes(), expected);
    let path = stepped_contour();
    raster.set([&path].into_iter(), Some);
    let _ = drawn(&mut raster);
    let bins = raster.bins.kept_bytes();
    assert!(bins > 0);
    let lines = raster.lines.capacity() * size_of::<Segment>();
    let others = lines + 750 * size_of::<u32>() + bins;
    assert_eq!(raster.kept_bytes(), others);
    raster.pixels = Vec::with_capacity(70);
    assert_eq!(raster.kept_bytes(), others + 70);
}

#[test]
fn only_small_shapes_are_drawn_in_the_memory_of_the_last_one() {
    let mut raster = Rasterizer::default();
    for (drawn, is_small) in [(600, true), (SMALL_SHAPE + 1, false), (900, true)] {
        let mut pixels = raster.empty_pixels(drawn);
        assert!(pixels.len() == drawn && pixels.iter().all(|&pixel| pixel == 0));
        pixels.fill(9);
        pixels.truncate(500);
        let memory = pixels.as_ptr();
        let mask = raster.mask(pixels);
        assert!(mask == [9; 500] && mask.capacity() < 600);
        let is_kept = raster.pixels.as_ptr() == memory && raster.pixels.capacity() >= drawn;
        assert_eq!(is_kept, is_small, "{drawn}");
    }
}

/// Both sides are turned the same way, so what is in both of them would stay
/// empty if they were one shape with the winding of the other side.
#[test]
fn a_side_with_a_point_that_is_nowhere_is_left_out() {
    let (left, right) = (WholePath::rect(640, 640), WholePath::rect(1280, 320));
    let coverage = |sides: [&WholePath; 2], nowhere: i32| {
        let mut raster = Rasterizer::default();
        let place = |(x, y)| (x != nowhere).then_some((x, y));
        raster.set(sides.into_iter(), place);
        drawn(&mut raster).map(|pixels| [5, 7 * 40 + 5, 15].map(|at| pixels[at]))
    };
    for sides in [[&left, &right], [&right, &left]] {
        assert_eq!(coverage(sides, -1), Some([255; 3]));
        assert_eq!(coverage(sides, 1280), Some([255, 255, 0]));
        assert_eq!(coverage(sides, 640), Some([255, 0, 255]));
        assert_eq!(coverage(sides, 0), None);
    }
}

/// The long lines are cut at every tile that they cross.
#[test]
fn parts_of_lines_are_only_kept_until_they_are_drawn() {
    let points: Vec<_> = (0..200)
        .map(|n| (64 * 1600 * (n % 2), 64 * 4 * n + 31))
        .collect();
    let zigzag = WholePath::polygon(&points);
    let mut raster = Rasterizer::default();
    raster.set([&zigzag].into_iter(), Some);
    let grid = raster.grid().expect("grid");
    let _ = raster.render((0, 0, 1600, 800), grid);
    assert!(raster.lines.capacity() <= 8 * points.len());
}

/// Sixteen lines on a four by four grid. The top and left of the grid
/// are zero, so the straight edges lie on cuts.
fn stepped_contour() -> WholePath {
    WholePath::polygon(&[
        (1, 1),
        (1024, 1024),
        (2048, 1024),
        (3072, 1024),
        (3072, 2048),
        (3840, 2048),
        (3840, 3072),
        (3072, 3072),
        (3072, 3840),
        (2048, 3840),
        (2048, 3072),
        (1024, 3072),
        (1024, 2048),
        (512, 2048),
        (512, 1024),
        (1, 1024),
    ])
}

/// Splitting in a different order must preserve both sides' windings,
/// including crossings in the part of the grid left of the window.
#[test]
fn bins_agree_with_the_tree_at_the_threshold() {
    let path = stepped_contour();
    let other = WholePath::polygon(&[(1024, 1), (3072, 2049), (1, 3072)]);
    for sides in [&[&path][..], &[&path, &other]] {
        for offset in [[0, 0], [19, 17], [-7, -2], [80, 1], [1, 80]] {
            let mut raster = Rasterizer::default();
            let mut draw = |closed| {
                raster.set(sides.iter().copied(), Some);
                let grid = raster.grid().expect("grid");
                raster.draw(grid, offset, [53, 45], closed)
            };
            assert_eq!(draw(false), draw(true));
            assert!(raster.bins.kept_bytes() > 0);
        }
    }
    let mut raster = Rasterizer::default();
    let shorter = WholePath::polygon(&path.points()[1..]);
    raster.set([&shorter].into_iter(), Some);
    let _ = drawn(&mut raster);
    assert_eq!(raster.bins.kept_bytes(), 0);
}

/// Even on a small grid, storing every piece of long edges costs too much.
#[test]
fn long_edges_keep_using_the_tree() {
    let points: Vec<_> = (0..200)
        .map(|n| (64 * 400 * (n % 2), 64 * n + 31))
        .collect();
    let path = WholePath::polygon(&points);
    let mut raster = Rasterizer::default();
    raster.set([&path].into_iter(), Some);
    let _ = drawn(&mut raster);
    assert_eq!(raster.bins.kept_bytes(), 0);
    assert!(raster.lines.capacity() <= 8 * points.len());
}

/// One open edge selects a half plane. Two copies use just the part of
/// the row between the endpoints, even though the line extends further.
#[test]
fn open_edges_inside_one_row() {
    let mut raster = Rasterizer::new(6, 2);
    raster.line(0.25, 0.125, 5.75, 0.875);
    assert_eq!(
        raster.finish(),
        [214, 180, 145, 110, 75, 41, 255, 255, 255, 255, 255, 255]
    );
    raster.line(0.25, 0.125, 5.75, 0.875);
    assert_eq!(
        raster.finish(),
        [20, 88, 156, 228, 255, 255, 0, 0, 0, 0, 0, 0]
    );
}

/// Starting partway along either axis must keep the distance from the
/// original line, even when the first and last tiles are clipped.
#[test]
fn cropped_half_planes_keep_their_distance() {
    for (a, b) in [((1, 5), (9200, 7100)), ((9200, 5), (1, 7100))] {
        let path = WholePath::polygon(&[a, b, (9400, 7300)]);
        let mut raster = Rasterizer::default();
        let mut draw = |area| {
            raster.set([&path].into_iter(), Some);
            let grid = raster.grid().unwrap();
            raster.render(area, grid)
        };
        let full = draw((0, 0, 160, 128));
        let cropped = draw((35, 19, 119, 97));
        for (actual, row) in cropped
            .chunks_exact(84)
            .zip(full.chunks_exact(160).skip(19))
        {
            assert_eq!(actual, &row[35..119]);
        }
    }
}

/// A failed placement can happen after some outlying edges were added.
#[test]
fn discarded_side_does_not_expand_the_grid() {
    let kept = WholePath::rect(640, 640);
    let discarded = WholePath::polygon(&[(-4096, 0), (8192, 0), (0, 99)]);
    let mut raster = Rasterizer::default();
    for sides in [[&kept, &discarded], [&discarded, &kept]] {
        raster.set(sides.into_iter(), |(x, y)| (y != 99).then_some((x, y)));
        assert_eq!(raster.grid().unwrap().area(), (-1, -1, 11, 11));
    }
    raster.set([&discarded].into_iter(), |(x, y)| {
        (y != 99).then_some((x, y))
    });
    assert!(raster.grid().is_none());
}
