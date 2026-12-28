//! Karaoke colouring of a blurred fill, as libass does it: the colours are
//! applied to the already blurred fill coverage, so a `\k` syllable is wholly
//! primary once sung and secondary before, and a `\kf`/`\K` sweep splits the
//! blurred coverage at one column (primary left of it, secondary right).

use std::sync::Arc;

use crate::backends::coverage::CoverageTile;

/// Where a sweep runs, in tile columns: from the leftmost ink of the glyphs,
/// across the run's advance width.
#[derive(Clone, Copy)]
pub(super) struct SweepSpan {
    /// Leftmost ink column of the glyphs.
    pub(super) left: f32,
    /// Advance width the sweep covers at full progress.
    pub(super) width: f32,
}

/// The fill's coloured layers for karaoke `(progress, style, secondary)`, or
/// the fill in `primary` without karaoke. Style 0 is the binary `\k`; every
/// other style sweeps.
pub(super) fn karaoke_fill_layers(
    fill: CoverageTile,
    primary: [u8; 4],
    karaoke: Option<(f32, u8, [u8; 4])>,
    span: SweepSpan,
) -> Vec<(CoverageTile, [u8; 4])> {
    let Some((progress, style, secondary)) = karaoke else {
        return vec![(fill, primary)];
    };
    if style == 0 || progress <= 0.0 || progress >= 1.0 {
        let sung = progress > 0.0 && (style == 0 || progress >= 1.0);
        return vec![(fill, if sung { primary } else { secondary })];
    }
    let split = (span.left + progress * span.width).round().max(0.0) as usize;
    let (sung, unsung) = split_columns(&fill, split);
    vec![(sung, primary), (unsung, secondary)]
}

/// The tile's columns left of `split`, and those from `split` on, each as a
/// full-size tile with the other side cleared.
fn split_columns(tile: &CoverageTile, split: usize) -> (CoverageTile, CoverageTile) {
    let width = tile.width as usize;
    let side = |keep_left: bool| {
        let data: Vec<u8> = tile
            .data
            .iter()
            .enumerate()
            .map(|(i, &c)| {
                if (i % width < split) == keep_left {
                    c
                } else {
                    0
                }
            })
            .collect();
        CoverageTile {
            width: tile.width,
            height: tile.height,
            data: Arc::new(data),
        }
    };
    (side(true), side(false))
}

#[cfg(test)]
mod tests {
    use super::{karaoke_fill_layers, Arc, CoverageTile, SweepSpan};

    const PRIMARY: [u8; 4] = [255, 255, 255, 255];
    const SECONDARY: [u8; 4] = [255, 0, 0, 255];
    const SPAN: SweepSpan = SweepSpan {
        left: 1.0,
        width: 4.0,
    };

    fn row() -> CoverageTile {
        CoverageTile {
            width: 6,
            height: 1,
            data: Arc::new(vec![10, 20, 30, 40, 50, 60]),
        }
    }

    fn colours(karaoke: Option<(f32, u8, [u8; 4])>) -> Vec<(Vec<u8>, [u8; 4])> {
        karaoke_fill_layers(row(), PRIMARY, karaoke, SPAN)
            .into_iter()
            .map(|(tile, color)| (tile.data.to_vec(), color))
            .collect()
    }

    #[test]
    fn without_karaoke_the_fill_is_primary() {
        assert_eq!(colours(None), [(row().data.to_vec(), PRIMARY)]);
    }

    #[test]
    fn binary_karaoke_flips_the_whole_fill_once_started() {
        let fill = row().data.to_vec();
        assert_eq!(
            colours(Some((0.0, 0, SECONDARY))),
            [(fill.clone(), SECONDARY)]
        );
        assert_eq!(colours(Some((0.3, 0, SECONDARY))), [(fill, PRIMARY)]);
    }

    #[test]
    fn sweep_is_whole_before_and_after() {
        let fill = row().data.to_vec();
        assert_eq!(
            colours(Some((0.0, 1, SECONDARY))),
            [(fill.clone(), SECONDARY)]
        );
        assert_eq!(colours(Some((1.0, 3, SECONDARY))), [(fill, PRIMARY)]);
    }

    #[test]
    fn sweep_splits_the_fill_at_the_progress_column() {
        assert_eq!(
            colours(Some((0.5, 1, SECONDARY))),
            [
                (vec![10, 20, 30, 0, 0, 0], PRIMARY),
                (vec![0, 0, 0, 40, 50, 60], SECONDARY),
            ]
        );
        assert_eq!(
            colours(Some((0.2, 2, SECONDARY))),
            [
                (vec![10, 20, 0, 0, 0, 0], PRIMARY),
                (vec![0, 0, 30, 40, 50, 60], SECONDARY),
            ]
        );
    }
}
