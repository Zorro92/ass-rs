//! Samples from libass 0.17.5 with its 16-pixel C tiles.

use super::CoverageTile;
use crate::backends::whole_path::WholePath;

#[test]
fn libass_cut_out() {
    let path = WholePath::polygon(&[(-375, 18), (2800, 1701), (222, 1800)]);
    let (tile, ..) = CoverageTile::rasterize_pair(&path, None, Some((13, 9, 17, 13))).unwrap();
    assert_eq!(
        tile.data.as_slice(),
        [0, 0, 0, 0, 117, 8, 0, 0, 255, 229, 102, 1, 255, 255, 255, 220]
    );
}

#[test]
fn libass_border() {
    let a = WholePath::polygon(&[(-375, 18), (-100, 1701), (-222, 1800)]);
    let b = WholePath::polygon(&[(12, 17), (2800, 1701), (222, 1800)]);
    let (tile, ..) = CoverageTile::rasterize_pair(&a, Some(&b), Some((13, 9, 17, 13))).unwrap();
    assert_eq!(
        tile.data.as_slice(),
        [255, 247, 123, 3, 255, 255, 255, 220, 255, 255, 255, 255, 255, 255, 255, 255]
    );
}

/// Opposite windings would cancel in the overlap if combined before filling.
#[test]
fn libass_border_overlap() {
    let a = WholePath::polygon(&[(12, 17), (200, 17), (200, 200), (12, 200)]);
    let b = WholePath::polygon(&[(48, 48), (48, 230), (232, 230), (232, 48)]);
    let (tile, ..) = CoverageTile::rasterize_pair(&a, Some(&b), Some((0, 0, 4, 4))).unwrap();
    assert_eq!(
        tile.data.as_slice(),
        [152, 188, 188, 42, 207, 255, 255, 160, 207, 255, 255, 160, 38, 152, 152, 96]
    );
}

#[test]
fn libass_half_plane_across_tile_boundaries() {
    let path = WholePath::polygon(&[(0, 0), (6201, 6333), (0, 6400)]);
    let (tile, ..) = CoverageTile::rasterize_pair(&path, None, Some((62, 62, 66, 66))).unwrap();
    assert_eq!(
        tile.data.as_slice(),
        [0, 0, 0, 0, 54, 0, 0, 0, 243, 51, 0, 0, 255, 241, 48, 0]
    );
}
