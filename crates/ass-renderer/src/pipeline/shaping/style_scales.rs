//! How much larger `FreeType`'s auto-hinter makes glyphs from top to bottom.
//!
//! It moves the tops of the small letters of a writing system to whole pixels,
//! and scales all glyphs of that system by as much. The advances of vertical
//! text are scaled along, before they are rounded.

#[cfg(feature = "nostd")]
use alloc::vec::Vec;

use ahash::AHashMap;
use skrifa::outline::autohint::{GlyphStyles, Scale, UnscaledStyleMetrics};
use skrifa::{FontRef, MetadataProvider, Tag};
use ttf_parser::GlyphId;

use super::resized_font::FontTables;

/// The tables that the auto-hinter reads, in the order of a font file.
const TABLES: [&[u8; 4]; 11] = [
    b"GDEF", b"GSUB", b"OS/2", b"cmap", b"glyf", b"head", b"hhea", b"hmtx", b"loca", b"maxp",
    b"post",
];

/// The bytes before the list of tables in a font file, and those of a table in
/// that list.
const HEADER: usize = 12;
const RECORD: usize = 16;

/// The scale of the glyphs of each writing system that a font has.
pub(super) struct StyleScales {
    styles: GlyphStyles,
    /// The scale of each style, in 65536ths of a 64th of a pixel for a font unit.
    scales: AHashMap<u16, i64>,
}

impl StyleScales {
    /// The scales for the font with these `tables`, whose em has `units` that
    /// are `factor` 65536ths of a 64th of a pixel each before hinting.
    pub(super) fn new(tables: &FontTables, units: u16, factor: i64) -> Option<Self> {
        let file = file(tables)?;
        let font = FontRef::new(&file).ok()?;
        let outlines = font.outline_glyphs();
        let styles = GlyphStyles::new(&outlines);
        let factor = i32::try_from(factor).ok()?;
        let start = Scale {
            x_scale: factor,
            y_scale: factor,
            units_per_em: units.into(),
            ..Scale::default()
        };
        let mut scales = AHashMap::new();
        for (glyph, _) in outlines.iter() {
            let Some(class) = styles.get(glyph).and_then(|style| style.style_class()) else {
                continue;
            };
            scales.entry(class.index as u16).or_insert_with(|| {
                let metrics = UnscaledStyleMetrics::new(&font, &[], class);
                metrics.scale(start).scale.y_scale.into()
            });
        }
        Some(Self { styles, scales })
    }

    /// The scale of `glyph`, or `None` if the auto-hinter does not know it.
    pub(super) fn of(&self, glyph: GlyphId) -> Option<i64> {
        let style = self.styles.get(glyph.0.into())?.style_index()?;
        self.scales.get(&style).copied()
    }
}

/// A font file with those of the `tables` that the auto-hinter reads.
fn file(tables: &FontTables) -> Option<Vec<u8>> {
    let found = TABLES.iter().filter_map(|&tag| {
        let tag = Tag::new(tag);
        Some((tag, tables(tag)?))
    });
    let found: Vec<_> = found.collect();
    let count = u16::try_from(found.len()).ok()?;
    let mut file = Vec::new();
    file.extend(0x0001_0000_u32.to_be_bytes());
    file.extend(count.to_be_bytes());
    file.resize(HEADER, 0);
    let mut start = HEADER + found.len() * RECORD;
    for (tag, table) in &found {
        file.extend(tag.to_be_bytes());
        file.extend([0; 4]);
        file.extend(u32::try_from(start).ok()?.to_be_bytes());
        file.extend(u32::try_from(table.len()).ok()?.to_be_bytes());
        start += table.len().next_multiple_of(4);
    }
    for (_, table) in &found {
        file.extend_from_slice(table);
        file.resize(file.len().next_multiple_of(4), 0);
    }
    Some(file)
}
