//! Where a named style of a variable font is, as exactly as `FreeType` knows
//! it. Fonts say how far each point of a glyph moves at some places, and a
//! style gets a part of that. The places that text is shaped at are rounded,
//! which is enough to put a point elsewhere.

#[cfg(feature = "nostd")]
use alloc::vec::Vec;

use harfrust::Font;
use read_fonts::tables::variations::{ItemVariationStore, Tuple, TupleVariationHeader};
use read_fonts::types::Fixed;
use read_fonts::TableProvider;

/// The place on every axis of a font: 0 where its glyphs are drawn as they
/// are, and -1 or 1 at the ends.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct StylePlace(Vec<Fixed>);

impl StylePlace {
    /// The place of the named style `number` of `font`, or `None` when only
    /// the rounded one can be read.
    pub(super) fn of(font: &Font, number: u32) -> Option<Self> {
        let tables = font.tables();
        let axes = tables.fvar().ok()?.axis_instance_arrays().ok()?;
        let style = axes.instances().get(number as usize).ok()?;
        let places = axes.axes().iter().zip(style.coordinates);
        let mut places: Vec<_> = places
            .map(|(axis, value)| axis.normalize(value.get()))
            .collect();
        if let Ok(avar) = tables.avar() {
            if avar.version().major != 1 {
                return None;
            }
            for (place, map) in places.iter_mut().zip(avar.axis_segment_maps().iter()) {
                *place = map.ok()?.apply(*place);
            }
        }
        Some(Self(places))
    }

    /// The place on each axis.
    pub(super) fn axes(&self) -> &[Fixed] {
        &self.0
    }

    /// How much of the changes with this `header` apply here. All of them do at
    /// `peak`.
    pub(super) fn weight(&self, header: &TupleVariationHeader<'_>, peak: &Tuple<'_>) -> Fixed {
        let region = header.intermediate_tuples();
        let reaches = peak.values().iter().enumerate().map(|(axis, peak)| {
            let peak = peak.get().to_fixed();
            let edge = |edge: &Tuple<'_>| edge.get(axis).unwrap_or_default().to_fixed();
            let (start, end) = match &region {
                Some((start, end)) => (edge(start), edge(end)),
                None => (peak.min(Fixed::ZERO), peak.max(Fixed::ZERO)),
            };
            Reach { start, peak, end }
        });
        self.weight_within(reaches)
    }

    /// How much the changes of each region of `store` apply here.
    pub(super) fn weights(&self, store: &ItemVariationStore<'_>) -> Vec<Fixed> {
        let Ok(regions) = store.variation_region_list() else {
            return Vec::new();
        };
        let regions = regions.variation_regions();
        let weights = regions.iter().map_while(|region| {
            let axes = region.ok()?.region_axes();
            let reaches = axes.iter().map(|axis| Reach {
                start: axis.start_coord().to_fixed(),
                peak: axis.peak_coord().to_fixed(),
                end: axis.end_coord().to_fixed(),
            });
            Some(self.weight_within(reaches))
        });
        weights.collect()
    }

    /// The weight here of changes that reach so far along each axis.
    fn weight_within(&self, reaches: impl Iterator<Item = Reach>) -> Fixed {
        let axes = self.0.iter().zip(reaches);
        axes.fold(Fixed::ONE, |weight, (&at, reach)| reach.weigh(weight, at))
    }
}

/// How far changes reach along an axis. They apply in full at `peak`, less and
/// less away from it, and not at all from `start` or `end` on.
struct Reach {
    start: Fixed,
    peak: Fixed,
    end: Fixed,
}

impl Reach {
    /// `weight` times how much the changes apply at the place `at`.
    fn weigh(&self, weight: Fixed, at: Fixed) -> Fixed {
        let Self { start, peak, end } = *self;
        let is_around_peak = start <= peak && peak <= end;
        if peak == Fixed::ZERO || peak == at {
            weight
        } else if at == Fixed::ZERO {
            Fixed::ZERO
        } else if !is_around_peak || (start < Fixed::ZERO && end > Fixed::ZERO) {
            weight
        } else if at <= start || at >= end {
            Fixed::ZERO
        } else if at < peak {
            weight.mul_div(at - start, peak - start)
        } else {
            weight.mul_div(end - at, end - peak)
        }
    }
}

#[cfg(test)]
mod tests {
    use harfrust::Font;
    use read_fonts::types::Fixed;

    use super::super::test_font::{build_variable, with_tables};
    use super::super::test_variations::avar;
    use super::{Reach, StylePlace};

    const WEIGHTS: ([u8; 4], [i16; 3]) = (*b"wght", [100, 400, 900]);

    /// 550 is at 0.3, which is no whole number of 16384ths.
    #[test]
    fn places_are_not_rounded_to_16384ths() {
        let font = build_variable(&[], WEIGHTS, &[(256, 550), (257, 100)]);
        let font = Font::new(font, 0).expect("font");
        let place = |number| StylePlace::of(&font, number).map(|place| place.axes().to_vec());
        assert_eq!(place(0), Some([Fixed::from_f64(0.3)].into()));
        assert_eq!(place(1), Some([Fixed::NEG_ONE].into()));
        assert_eq!(place(2), None);
    }

    #[test]
    fn places_are_moved_by_the_map_of_the_axis() {
        let font = build_variable(&[], WEIGHTS, &[(256, 550)]);
        let map = avar(&[(-1.0, -1.0), (0.0, 0.0), (0.5, 0.25), (1.0, 1.0)]);
        let font = Font::new(with_tables(&font, &[map]), 0).expect("font");
        let place = StylePlace::of(&font, 0).expect("place");
        assert_eq!(place.axes(), [Fixed::from_f64(0.150_009)]);
    }

    #[test]
    fn changes_fade_away_from_their_peak() {
        let fixed = Fixed::from_f64;
        let weight = |[start, peak, end]: [f64; 3], at| {
            let (start, peak, end) = (fixed(start), fixed(peak), fixed(end));
            let reach = Reach { start, peak, end };
            reach.weigh(fixed(0.5), fixed(at)).to_f64()
        };
        let region = [0.25, 0.5, 1.0];
        let places = [0.0, 0.25, 0.375, 0.5, 0.75, 1.0];
        let weights = places.map(|at| weight(region, at));
        assert_eq!(weights, [0.0, 0.0, 0.25, 0.5, 0.25, 0.0]);
        assert_eq!(weight([-1.0, -0.5, 0.0], -0.25), 0.25);
        assert_eq!(weight([0.0; 3], 0.7), 0.5, "another axis");
        assert_eq!(weight([0.6, 0.5, 1.0], 0.75), 0.5, "no such region");
        assert_eq!(weight([-0.5, 0.5, 1.0], 0.75), 0.5, "no such region");
    }
}
