//! How the points of a glyph move in a style of a font with a `gvar` table,
//! with the exact weight of every change. Fonts are read with rounded places,
//! but the weights of the changes that many glyphs share can be given. So the
//! changes of one glyph are put into a table of their own, where all of them
//! are of that kind.

#[cfg(feature = "nostd")]
use alloc::vec::Vec;

use harfrust::Font;
use read_fonts::tables::glyf::outline::OutlineContext;
use read_fonts::tables::glyf::Glyph;
use read_fonts::tables::gvar::{GlyphVariationData, Gvar};
use read_fonts::tables::loca::LocaGlyph;
use read_fonts::tables::variations::TupleVariationHeader;
use read_fonts::types::{F2Dot14, Fixed, GlyphId, Point};
use read_fonts::{FontData, FontRead, TableProvider};

use super::style_place::StylePlace;

/// The most changes that glyphs can share.
const MOST_SHARED: usize = 0x1000;
/// What tells how many changes a glyph has.
const COUNT: u16 = 0x0FFF;
/// Set for changes that have a peak of their own, the start and the end of
/// their region, and their own list of points.
const HAS_PEAK: u16 = 0x8000;
const HAS_REGION: u16 = 0x4000;
const HAS_POINTS: u16 = 0x2000;

/// The changes of a glyph and of the glyphs it consists of.
pub(super) struct GlyphVariations {
    glyphs: Vec<GlyphId>,
    /// A `gvar` table with the changes of these glyphs, in their order.
    table: Vec<u8>,
    /// The weight of each change.
    weights: Vec<Fixed>,
    /// The rounded place of the style.
    coordinates: Vec<F2Dot14>,
}

impl GlyphVariations {
    /// Those of `glyph` of `font` at `place`, or `None` when the font has no
    /// changes that can be read.
    pub(super) fn of(font: &Font, glyph: GlyphId, place: &StylePlace) -> Option<Self> {
        let gvar = font.tables().gvar().ok()?;
        let glyphs = with_parts(font, glyph)?;
        let mut changes = Changes::default();
        let mut ends = Vec::from([0]);
        for &glyph in &glyphs {
            if let Some(old) = gvar.data_for_gid(glyph).ok()? {
                changes.add(old.as_bytes(), &gvar, place)?;
            }
            ends.push(u32::try_from(changes.data.len()).ok()?);
        }
        let axes = place.axes().iter();
        Some(Self {
            table: table(gvar.axis_count(), &ends, &changes.data)?,
            glyphs,
            weights: changes.weights,
            coordinates: axes.map(|place| place.to_f2dot14()).collect(),
        })
    }

    /// `font` with these changes.
    pub(super) fn applied_to<'a>(&'a self, font: &'a Font) -> Option<VariedGlyph<'a>> {
        let gvar = Gvar::read(FontData::new(&self.table)).ok()?;
        let changes = self;
        Some(VariedGlyph {
            font,
            changes,
            gvar,
        })
    }
}

/// `glyph` and the glyphs that it consists of.
fn with_parts(font: &Font, glyph: GlyphId) -> Option<Vec<GlyphId>> {
    let tables = font.tables();
    let (loca, glyf) = (tables.loca(None).ok()?, tables.glyf().ok()?);
    let mut glyphs = Vec::from([glyph]);
    let mut next = 0;
    while let Some(&glyph) = glyphs.get(next) {
        if let Some(LocaGlyph::Glyph(Glyph::Composite(glyph))) = loca.get(glyph, &glyf) {
            for part in glyph.components() {
                if !glyphs.contains(&part.glyph) {
                    glyphs.push(part.glyph);
                }
            }
        }
        next += 1;
    }
    Some(glyphs)
}

/// A `gvar` table for a font with this number of `axes`. The `data` of a glyph
/// goes from one of the `ends` to the next.
fn table(axes: u16, ends: &[u32], data: &[u8]) -> Option<Vec<u8>> {
    let glyphs = u16::try_from(ends.len() - 1).ok()?;
    let start = 20 + 4 * ends.len() as u32;
    let mut table = Vec::with_capacity(start as usize + data.len());
    for word in [1, 0, axes, 0, 0, 0, glyphs, 1] {
        table.extend(word.to_be_bytes());
    }
    for offset in [&[start], ends].concat() {
        table.extend(offset.to_be_bytes());
    }
    table.extend(data);
    Some(table)
}

/// Changes of glyphs, each of which refers to its weight.
#[derive(Default)]
struct Changes {
    data: Vec<u8>,
    weights: Vec<Fixed>,
}

impl Changes {
    /// Add those that a glyph has in `gvar`, which are `old`.
    fn add(&mut self, old: &[u8], gvar: &Gvar<'_>, place: &StylePlace) -> Option<()> {
        let word = |at: usize| Some(u16::from_be_bytes([*old.get(at)?, *old.get(at + 1)?]));
        let shared = gvar.shared_tuples().ok()?.tuples();
        let (count, points) = (word(0)?, word(2)?);
        self.data.extend(count.to_be_bytes());
        self.data.extend((4 + 4 * (count & COUNT)).to_be_bytes());
        let mut at = 4;
        for _ in 0..count & COUNT {
            let header = FontData::new(old.get(at..)?);
            let header = TupleVariationHeader::read(header, gvar.axis_count()).ok()?;
            let kind = word(at + 2)?;
            let peak = match header.peak_tuple() {
                Some(peak) => peak,
                None => shared.get(usize::from(kind & COUNT)).ok()?,
            };
            let number = Some(self.weights.len()).filter(|&number| number < MOST_SHARED)?;
            self.weights.push(place.weight(&header, &peak));
            let kind = kind & HAS_POINTS | number as u16;
            self.data.extend(header.variation_data_size().to_be_bytes());
            self.data.extend(kind.to_be_bytes());
            at += header_length(word(at + 2)?, gvar.axis_count());
        }
        self.data.extend(old.get(usize::from(points)..)?);
        Some(())
    }
}

/// How many bytes the header of changes of this `kind` has.
fn header_length(kind: u16, axes: u16) -> usize {
    let has = |flag| usize::from(kind & flag != 0);
    4 + 2 * usize::from(axes) * (has(HAS_PEAK) + 2 * has(HAS_REGION))
}

/// A font to read the outline of one glyph from, in a style.
pub(super) struct VariedGlyph<'a> {
    font: &'a Font,
    changes: &'a GlyphVariations,
    gvar: Gvar<'a>,
}

impl<'a> OutlineContext<'a> for VariedGlyph<'a> {
    fn glyph(&self, glyph: GlyphId) -> Option<LocaGlyph<'a>> {
        OutlineContext::glyph(&self.font, glyph)
    }

    fn glyph_variation_data(&self, glyph: GlyphId) -> Option<GlyphVariationData<'a>> {
        let mut glyphs = self.changes.glyphs.iter();
        let place = glyphs.position(|&other| other == glyph)?;
        let place = GlyphId::new(place as u32);
        self.gvar.glyph_variation_data(place).ok()?
    }

    fn has_gvar(&self) -> bool {
        true
    }

    /// The changes of the measures of an empty glyph.
    fn phantom_point_deltas(&self, glyph: GlyphId) -> Option<[Point<Fixed>; 4]> {
        let changes = self.glyph_variation_data(glyph)?;
        let changes = changes.active_tuples_at_with_scalars(self.coords(), self.gvar_scalars());
        let mut ways = [Point::default(); 4];
        for (change, weight) in changes {
            for way in change.deltas() {
                if let Some(point) = ways.get_mut(usize::from(way.position)) {
                    *point += way.apply_scalar(weight);
                }
            }
        }
        Some(ways)
    }

    fn coords(&self) -> &[F2Dot14] {
        &self.changes.coordinates
    }

    fn gvar_scalars(&self) -> &[Fixed] {
        &self.changes.weights
    }

    fn units_per_em(&self) -> u16 {
        OutlineContext::units_per_em(&self.font)
    }

    fn h_metrics(&self, glyph: GlyphId) -> (i32, i32) {
        OutlineContext::h_metrics(&self.font, glyph)
    }

    fn v_metrics(&self, glyph: GlyphId) -> Option<(i32, i32)> {
        OutlineContext::v_metrics(&self.font, glyph)
    }

    fn h_line_metrics(&self) -> (i32, i32) {
        OutlineContext::h_line_metrics(&self.font)
    }

    /// Whether changes of widths are rounded to whole units. `FreeType` did that
    /// up to version 2.13.
    fn has_hvar(&self) -> bool {
        false
    }
}
