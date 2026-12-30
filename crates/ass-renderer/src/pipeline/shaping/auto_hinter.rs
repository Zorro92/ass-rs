//! The advances of glyphs in TrueType fonts without hinting code.
//!
//! `FreeType` hints those with its auto-hinter: it moves the edges of a
//! glyph's stems to whole pixels, and its advance with them, so that some
//! advances come out a pixel wider or narrower than they are when just
//! rounded. `skrifa` has a port of the auto-hinter.

#[cfg(feature = "auto-hinting")]
use {
    ahash::AHashMap,
    fontdb::ID as FontId,
    skrifa::instance::{LocationRef, NormalizedCoord, Size},
    skrifa::outline::{
        pen::NullPen, DrawSettings, Engine, HintingInstance, HintingOptions,
        OutlineGlyphCollection, SmoothMode, Target,
    },
    skrifa::{FontRef, MetadataProvider},
    std::sync::{Mutex, PoisonError},
};

use ttf_parser::{Face, GlyphId};

use super::faces::LoadedFace;

/// The auto-hinters of the faces in a font set that were used so far. A face
/// that can't be hinted has none.
#[derive(Default)]
pub(crate) struct AutoHinters(
    #[cfg(feature = "auto-hinting")] Mutex<AHashMap<FontId, Option<AutoHinter>>>,
);

impl AutoHinters {
    /// The advance that `glyph` of `face`, which is parsed as `ttf`, gets from
    /// the auto-hinter when the em is `em` 64ths of a pixel high. It is in
    /// 64ths of a pixel too. The `em` of a face has to be the same every time.
    #[cfg(feature = "auto-hinting")]
    pub(super) fn advance(
        &self,
        face: &LoadedFace,
        ttf: &Face<'_>,
        em: i64,
        glyph: GlyphId,
    ) -> Option<i64> {
        let mut hinters = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        hinters
            .entry(face.id)
            .or_insert_with(|| AutoHinter::new(&outlines(face)?, ttf, em))
            .as_mut()?
            .advance(face, glyph)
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
    instance: HintingInstance,
    /// The advances found so far.
    advances: AHashMap<GlyphId, Option<i64>>,
}

#[cfg(feature = "auto-hinting")]
impl AutoHinter {
    /// The auto-hinter for `outlines`, those of the face `ttf`, when the em is
    /// `em` 64ths of a pixel high.
    fn new(outlines: &OutlineGlyphCollection<'_>, ttf: &Face<'_>, em: i64) -> Option<Self> {
        let size = Size::new(em as f32 / 64.0);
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
        let instance = HintingInstance::new(outlines, size, LocationRef::new(&place), options);
        Some(Self {
            instance: instance.ok()?,
            advances: AHashMap::new(),
        })
    }

    /// The advance of `glyph` in 64ths of a pixel, if the auto-hinter can deal
    /// with it.
    fn advance(&mut self, face: &LoadedFace, glyph: GlyphId) -> Option<i64> {
        let instance = &self.instance;
        *self.advances.entry(glyph).or_insert_with(|| {
            let outline = outlines(face)?.get(skrifa::GlyphId::from(glyph.0))?;
            let settings = DrawSettings::hinted(instance, false);
            let advance = outline.draw(settings, &mut NullPen).ok()?.advance_width?;
            Some((advance * 64.0) as i64)
        })
    }
}

/// The outlines of `face`.
#[cfg(feature = "auto-hinting")]
fn outlines(face: &LoadedFace) -> Option<OutlineGlyphCollection<'_>> {
    let (data, index) = face.file();
    let font = FontRef::from_index(data, index & 0xFFFF).ok()?;
    Some(font.outline_glyphs())
}
