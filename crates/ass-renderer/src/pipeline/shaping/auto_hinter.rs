//! The advances of glyphs in TrueType fonts without hinting code.
//!
//! `FreeType` hints those with its auto-hinter: it moves the edges of a
//! glyph's stems to whole pixels, and its advance with them, so that some
//! advances come out a pixel wider or narrower than they are when just
//! rounded. `skrifa` has a port of the auto-hinter.
//!
//! It takes the size of the em in whole 64ths of a pixel, while libass has
//! FreeType scale fonts by a factor that can lie between two of them. Every few
//! hundredth advance comes out differently for that. So the port gets a copy
//! of the font with an em of a few units more or less, for which a whole number
//! of 64ths is the same factor.

#[cfg(feature = "auto-hinting")]
use {
    ahash::AHashMap,
    fontdb::ID as FontId,
    skrifa::instance::{LocationRef, NormalizedCoord, Size},
    skrifa::outline::{
        pen::NullPen, DrawSettings, Engine, HintingInstance, HintingOptions,
        OutlineGlyphCollection, SmoothMode, Target,
    },
    skrifa::raw::types::Tag,
    skrifa::{FontRef, MetadataProvider},
    std::sync::{Mutex, PoisonError},
};

use ttf_parser::{Face, GlyphId};

use super::faces::LoadedFace;

/// How many units more or less than the font's an em may have. With more, what
/// the auto-hinter takes for a short or a thick stroke changes too much.
#[cfg(feature = "auto-hinting")]
const EM_RANGE: i64 = 20;

/// The auto-hinters of the faces in a font set that were used so far. A face
/// that can't be hinted has none.
#[derive(Default)]
pub(crate) struct AutoHinters(
    #[cfg(feature = "auto-hinting")] Mutex<AHashMap<FontId, Option<AutoHinter>>>,
);

impl AutoHinters {
    /// The advance in 64ths of a pixel that `glyph` of `face`, which is parsed as
    /// `ttf`, gets from the auto-hinter when a font unit is `factor` 65536ths of
    /// a 64th. The `factor` of a face has to be the same every time.
    #[cfg(feature = "auto-hinting")]
    pub(super) fn advance(
        &self,
        face: &LoadedFace,
        ttf: &Face<'_>,
        factor: i64,
        glyph: GlyphId,
    ) -> Option<i64> {
        let mut hinters = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        hinters
            .entry(face.id)
            .or_insert_with(|| AutoHinter::new(face, ttf, factor))
            .as_mut()?
            .advance(glyph)
    }

    /// Nothing, without the feature `auto-hinting`.
    #[cfg(not(feature = "auto-hinting"))]
    pub(super) fn advance(&self, _: &LoadedFace, _: &Face<'_>, _: i64, _: GlyphId) -> Option<i64> {
        None
    }
}

/// The auto-hinter for a face at one size.
#[cfg(feature = "auto-hinting")]
struct AutoHinter {
    /// The file of the face with the em that the auto-hinter goes by.
    file: Vec<u8>,
    index: u32,
    instance: HintingInstance,
    /// The advances found so far.
    advances: AHashMap<GlyphId, Option<i64>>,
}

#[cfg(feature = "auto-hinting")]
impl AutoHinter {
    /// The auto-hinter for `face`, which is parsed as `ttf`, when a font unit is
    /// `factor` 65536ths of a 64th of a pixel.
    fn new(face: &LoadedFace, ttf: &Face<'_>, factor: i64) -> Option<Self> {
        let em = SizedEm::closest(ttf.units_per_em().into(), factor);
        let (data, index) = face.file();
        let index = index & 0xFFFF;
        let file = with_em(data, index, u16::try_from(em.units).ok()?)?;
        let place = ttf.variation_coordinates().iter();
        let place: Vec<_> = place
            .map(|coordinate| NormalizedCoord::from_bits(coordinate.get()))
            .collect();
        let options = HintingOptions {
            engine: Engine::Auto(None),
            target: Target::Smooth {
                mode: SmoothMode::Normal,
                symmetric_rendering: true,
                preserve_linear_metrics: false,
            },
        };
        let size = Size::new(em.height as f32 / 64.0);
        let outlines = outlines(&file, index)?;
        let instance = HintingInstance::new(&outlines, size, LocationRef::new(&place), options);
        Some(Self {
            instance: instance.ok()?,
            file,
            index,
            advances: AHashMap::new(),
        })
    }

    /// The advance of `glyph` in 64ths of a pixel, if the auto-hinter can deal
    /// with it.
    fn advance(&mut self, glyph: GlyphId) -> Option<i64> {
        let (file, index, instance) = (&self.file, self.index, &self.instance);
        *self.advances.entry(glyph).or_insert_with(|| {
            let outline = outlines(file, index)?.get(skrifa::GlyphId::from(glyph.0))?;
            let settings = DrawSettings::hinted(instance, false);
            let advance = outline.draw(settings, &mut NullPen).ok()?.advance_width?;
            Some((advance * 64.0) as i64)
        })
    }
}

/// An em of some font `units` that is `height` 64ths of a pixel high.
#[cfg(feature = "auto-hinting")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SizedEm {
    units: i64,
    height: i64,
}

#[cfg(feature = "auto-hinting")]
impl SizedEm {
    /// The em of about `units` whose units come closest to `factor` 65536ths of a
    /// 64th of a pixel. Among those as close it is the nearest one.
    fn closest(units: i64, factor: i64) -> Self {
        let around = (0..=EM_RANGE).flat_map(|way| [units + way, units - way]);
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

/// The font file `data` where the em of the face `index` has `units`.
#[cfg(feature = "auto-hinting")]
fn with_em(data: &[u8], index: u32, units: u16) -> Option<Vec<u8>> {
    let font = FontRef::from_index(data, index).ok()?;
    let mut tables = font.table_directory().table_records().iter();
    let head = tables.find(|table| table.tag() == Tag::new(b"head"))?;
    let at = head.offset() as usize + 18;
    let mut file = data.to_vec();
    file.get_mut(at..at + 2)?
        .copy_from_slice(&units.to_be_bytes());
    Some(file)
}

/// The outlines of the face `index` of the font file `data`.
#[cfg(feature = "auto-hinting")]
fn outlines(data: &[u8], index: u32) -> Option<OutlineGlyphCollection<'_>> {
    Some(FontRef::from_index(data, index).ok()?.outline_glyphs())
}

#[cfg(all(test, feature = "auto-hinting"))]
mod tests {
    use super::SizedEm;

    /// The factor for a font whose lines are 2169 units high.
    const FACTOR: i64 = ((16_384 << 16) + 2169 / 2) / 2169;

    #[test]
    fn an_em_makes_the_factor_exact() {
        let em = SizedEm::closest(1000, FACTOR);
        assert!((em.factor() - FACTOR).abs() <= 1, "{em:?}");
        let own = SizedEm {
            units: 1000,
            height: 7554,
        };
        assert_eq!(own.factor() - FACTOR, 19);
    }

    #[test]
    fn a_font_that_fits_keeps_its_em() {
        let em = SizedEm::closest(1000, 16 << 16);
        let own = SizedEm {
            units: 1000,
            height: 16_000,
        };
        assert_eq!(em, own);
    }
}
