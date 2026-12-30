//! Samples from libass 0.17.5 with its 16-pixel C tiles.

use super::CoverageTile;
use tiny_skia::{Path, PathBuilder};

fn triangle(points: [(i32, i32); 3]) -> Path {
    let [a, b, c] = points.map(|(x, y)| (x as f32 / 64., y as f32 / 64.));
    let mut path = PathBuilder::new();
    path.move_to(a.0, a.1);
    path.line_to(b.0, b.1);
    path.line_to(c.0, c.1);
    path.close();
    path.finish().unwrap()
}

#[test]
fn libass_cut_out() {
    let path = triangle([(-375, 18), (2800, 1701), (222, 1800)]);
    let (tile, ..) = CoverageTile::rasterize_pair(&path, None, Some((13, 9, 17, 13))).unwrap();
    assert_eq!(
        tile.data.as_slice(),
        [0, 0, 0, 0, 117, 8, 0, 0, 255, 229, 102, 1, 255, 255, 255, 220]
    );
}

#[test]
fn libass_border() {
    let a = triangle([(-375, 18), (-100, 1701), (-222, 1800)]);
    let b = triangle([(12, 17), (2800, 1701), (222, 1800)]);
    let (tile, ..) = CoverageTile::rasterize_pair(&a, Some(&b), Some((13, 9, 17, 13))).unwrap();
    assert_eq!(
        tile.data.as_slice(),
        [255, 247, 123, 3, 255, 255, 255, 220, 255, 255, 255, 255, 255, 255, 255, 255]
    );
}

/// Opposite windings would cancel in the overlap if combined before filling.
#[test]
fn libass_border_overlap() {
    let rect = |x, y, right, bottom, reverse| {
        let mut path = PathBuilder::new();
        let [x, y, right, bottom] = [x, y, right, bottom].map(|v: i32| v as f32 / 64.);
        path.move_to(x, y);
        if reverse {
            path.line_to(x, bottom);
            path.line_to(right, bottom);
            path.line_to(right, y);
        } else {
            path.line_to(right, y);
            path.line_to(right, bottom);
            path.line_to(x, bottom);
        }
        path.close();
        path.finish().unwrap()
    };
    let a = rect(12, 17, 200, 200, false);
    let b = rect(48, 48, 232, 230, true);
    let (tile, ..) = CoverageTile::rasterize_pair(&a, Some(&b), Some((0, 0, 4, 4))).unwrap();
    assert_eq!(
        tile.data.as_slice(),
        [152, 188, 188, 42, 207, 255, 255, 160, 207, 255, 255, 160, 38, 152, 152, 96]
    );
}

#[test]
fn libass_half_plane_across_tile_boundaries() {
    let path = triangle([(0, 0), (6201, 6333), (0, 6400)]);
    let (tile, ..) = CoverageTile::rasterize_pair(&path, None, Some((62, 62, 66, 66))).unwrap();
    assert_eq!(
        tile.data.as_slice(),
        [0, 0, 0, 0, 54, 0, 0, 0, 243, 51, 0, 0, 255, 241, 48, 0]
    );
}
