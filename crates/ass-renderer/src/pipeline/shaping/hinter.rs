//! What `FreeType` makes of glyphs when it hints them at the shaping size.
//!
//! It hints most fonts with the programs they bring along, and TrueType fonts
//! without any with its auto-hinter. That moves the edges of a glyph's stems to
//! whole pixels, and its advance with them, so that some advances come out a
//! pixel wider or narrower than they are when just rounded. `skrifa` has ports
//! of all that.
//!
//! It takes the size of the em in whole 64ths of a pixel, while libass has
//! FreeType scale fonts by a factor that can lie between two of them. Every few
//! hundredth advance comes out differently for that. So the port sees the font
//! with an em of a few units more or less, for which a whole number of 64ths is
//! the same factor.

#[cfg(feature = "hinting")]
use {
    super::resized_font::{with_em, FontTables},
    super::{still_style::still, style_scales::StyleScales},
    ahash::AHashMap,
    fontdb::ID as FontId,
    skrifa::{font::Font, DrawMemory, HintOptions, PathSink, ScalerFont},
    std::sync::{Arc, Mutex, PoisonError},
};

use read_fonts::types::GlyphId;

use super::faces::LoadedFace;
use super::hinted_advance::HintedAdvances;
#[cfg(feature = "hinting")]
use super::hinted_advance::{asks_for_whole_em, is_hinted_by_code};
use super::shaping_fonts::StyledFont;

/// How many units more or less than the font's an em may have. With more, what
/// the auto-hinter takes for a short or a thick stroke changes too much.
#[cfg(feature = "hinting")]
const EM_RANGE: i64 = 20;

/// A glyph after hinting, in 64ths of a pixel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct HintedGlyph {
    /// How far it advances, if its outline says so.
    pub(super) advance: Option<i64>,
    /// The left, bottom, right and top edge of the whole pixels it lies in.
    pub(super) covered: [i64; 4],
}

/// The hinters of the faces in a font set that were used so far. A face that
/// can't be hinted has none.
#[derive(Default)]
pub(crate) struct Hinters(#[cfg(feature = "hinting")] Mutex<AHashMap<FontId, Option<Hinter>>>);

impl Hinters {
    /// `glyph` of `face`, which is `font`, after hinting it at the shaping size, for which its units are scaled by `scale`. That has to be
    /// the same for a face every time.
    #[cfg(feature = "hinting")]
    pub(super) fn hinted(
        &self,
        face: &LoadedFace,
        font: &StyledFont,
        scale: HintedAdvances,
        glyph: GlyphId,
    ) -> Option<HintedGlyph> {
        self.with(face, font, scale, |hinter| hinter.hinted(glyph))
    }

    /// Ask the hinter of `face`, made now if there is none yet.
    #[cfg(feature = "hinting")]
    fn with<T>(
        &self,
        face: &LoadedFace,
        font: &StyledFont,
        scale: HintedAdvances,
        ask: impl FnOnce(&mut Hinter) -> Option<T>,
    ) -> Option<T> {
        let mut hinters = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let hinter = hinters
            .entry(face.id)
            .or_insert_with(|| Hinter::new(face, font, scale.factor()));
        ask(hinter.as_mut()?)
    }

    /// How many 65536ths of a 64th of a pixel the auto-hinter makes a font unit
    /// of `glyph` high. The rest is as for [`Self::hinted`].
    #[cfg(feature = "hinting")]
    pub(super) fn height_scale(
        &self,
        face: &LoadedFace,
        font: &StyledFont,
        scale: HintedAdvances,
        glyph: GlyphId,
    ) -> Option<i64> {
        self.with(face, font, scale, |hinter| {
            let scales = hinter.scales.get_or_insert_with(|| {
                StyleScales::new(&hinter.tables, font.rules.units_per_em(), scale.factor())
            });
            scales.as_ref()?.of(glyph)
        })
    }

    /// Nothing, without the feature `hinting`.
    #[cfg(not(feature = "hinting"))]
    pub(super) fn hinted(
        &self,
        _: &LoadedFace,
        _: &StyledFont,
        _: HintedAdvances,
        _: GlyphId,
    ) -> Option<HintedGlyph> {
        None
    }

    /// Nothing, without the feature `hinting`.
    #[cfg(not(feature = "hinting"))]
    pub(super) fn height_scale(
        &self,
        _: &LoadedFace,
        _: &StyledFont,
        _: HintedAdvances,
        _: GlyphId,
    ) -> Option<i64> {
        None
    }
}

/// The hinter for a face at one size.
#[cfg(feature = "hinting")]
struct Hinter {
    font: ScalerFont,
    /// The tables of the font.
    tables: FontTables,
    /// The glyphs hinted so far.
    glyphs: AHashMap<GlyphId, Option<HintedGlyph>>,
    /// What the auto-hinter scales glyphs by, once it was needed.
    scales: Option<Option<StyleScales>>,
}

#[cfg(feature = "hinting")]
impl Hinter {
    /// The hinter for `face`, which is `font`, when a font unit is
    /// `factor` 65536ths of a 64th of a pixel. A font that asks for an em of
    /// whole pixels keeps its own, which is rounded.
    fn new(face: &LoadedFace, font: &StyledFont, factor: i64) -> Option<Self> {
        let is_auto_hinted = is_hinted_by_code(font) == Some(false);
        let (options, range) = if is_auto_hinted {
            (HintOptions::auto(), EM_RANGE)
        } else if asks_for_whole_em(font) {
            (HintOptions::interpreter(), 0)
        } else {
            (HintOptions::interpreter(), EM_RANGE)
        };
        let em = SizedEm::closest(font.rules.units_per_em().into(), factor, range);
        let mut tables = with_em(face, u16::try_from(em.units).ok()?)?;
        let (_, index) = face.file();
        let mut font = StyledFont::new(Font::new(Arc::clone(&tables), 0)?, index);
        let still = is_auto_hinted.then(|| still(&font, Arc::clone(&tables)));
        if let Some(still) = still.flatten() {
            font.rules = Font::new(Arc::clone(&still), 0)?;
            tables = still;
        }
        Some(Self {
            font: ScalerFont::hinted(font.rules, em.height as f32 / 64.0, options),
            tables,
            glyphs: AHashMap::new(),
            scales: None,
        })
    }

    /// `glyph` after hinting, if the font has one that can be.
    fn hinted(&mut self, glyph: GlyphId) -> Option<HintedGlyph> {
        let font = &self.font;
        *self.glyphs.entry(glyph).or_insert_with(|| {
            let outline = font.outline(glyph)?;
            let mut edges = Edges::default();
            let metrics = outline.draw(DrawMemory::Scratch, &mut edges).ok()?;
            Some(HintedGlyph {
                advance: metrics.h_advance.map(|pixels| (pixels * 64.0) as i64),
                covered: edges.covered(),
            })
        })
    }
}

/// The edges of a box around all points of an outline, in pixels.
#[cfg(feature = "hinting")]
#[derive(Default)]
struct Edges(Option<[f32; 4]>);

#[cfg(feature = "hinting")]
impl Edges {
    fn add(&mut self, x: f32, y: f32) {
        let [left, bottom, right, top] = self.0.unwrap_or([x, y, x, y]);
        self.0 = Some([left.min(x), bottom.min(y), right.max(x), top.max(y)]);
    }

    /// The edges of the whole pixels around the box, in 64ths of a pixel.
    fn covered(self) -> [i64; 4] {
        let Some([left, bottom, right, top]) = self.0 else {
            return [0; 4];
        };
        [left.floor(), bottom.floor(), right.ceil(), top.ceil()].map(|edge| edge as i64 * 64)
    }
}

#[cfg(feature = "hinting")]
impl PathSink for Edges {
    fn move_to(&mut self, x: f32, y: f32) {
        self.add(x, y);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.add(x, y);
    }

    fn quad_to(&mut self, x0: f32, y0: f32, x: f32, y: f32) {
        self.add(x0, y0);
        self.add(x, y);
    }

    fn curve_to(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, x: f32, y: f32) {
        self.add(x0, y0);
        self.add(x1, y1);
        self.add(x, y);
    }

    fn close(&mut self) {}
}

/// An em of some font `units` that is `height` 64ths of a pixel high.
#[cfg(feature = "hinting")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SizedEm {
    units: i64,
    height: i64,
}

#[cfg(feature = "hinting")]
impl SizedEm {
    /// The em of `units`, or up to `range` more or less, whose units come closest
    /// to `factor` 65536ths of a 64th of a pixel. Among those as close it is the
    /// nearest one.
    fn closest(units: i64, factor: i64, range: i64) -> Self {
        let around = (0..=range).flat_map(|way| [units + way, units - way]);
        let ems = around.filter(|&units| units > 0).map(|units| Self {
            units,
            height: (units * factor + 0x8000) >> 16,
        });
        ems.min_by_key(|em| (em.factor() - factor).abs())
            .unwrap_or(Self { units, height: 0 })
    }

    /// How many 65536ths of a 64th of a pixel a unit is, rounded as `skrifa`
    /// does.
    fn factor(self) -> i64 {
        ((self.height << 16) + self.units / 2) / self.units
    }
}

#[cfg(all(test, feature = "hinting"))]
mod tests {
    use super::{SizedEm, EM_RANGE};

    /// The factor for a font whose lines are 2169 units high.
    const FACTOR: i64 = ((16_384 << 16) + 2169 / 2) / 2169;

    #[test]
    fn an_em_makes_the_factor_exact() {
        let em = SizedEm::closest(1000, FACTOR, EM_RANGE);
        assert!((em.factor() - FACTOR).abs() <= 1, "{em:?}");
        let own = SizedEm {
            units: 1000,
            height: 7554,
        };
        assert_eq!(own.factor() - FACTOR, 19);
        assert_eq!(SizedEm::closest(1000, FACTOR, 0), own);
    }

    #[test]
    fn a_font_that_fits_keeps_its_em() {
        let em = SizedEm::closest(1000, 16 << 16, EM_RANGE);
        let own = SizedEm {
            units: 1000,
            height: 16_000,
        };
        assert_eq!(em, own);
    }
}
