//! Font metrics handling for libass/VSFilter compatibility

use read_fonts::TableProvider;

use super::font_measures::Extent;
use super::shaping_fonts::StyledFont;

/// Font metrics with VSFilter compatibility
#[derive(Debug, Clone)]
pub struct FontMetrics {
    /// Ascender value
    pub ascender: f32,
    /// Descender value (negative)
    pub descender: f32,
    /// Line gap
    pub line_gap: f32,
    /// Units per em
    pub units_per_em: f32,
    /// Whether metrics are from OS/2 table
    pub uses_os2: bool,
}

impl FontMetrics {
    /// The metrics of `font` in its style.
    ///
    /// Follows the GDI-style selection libass uses: the OS/2 Windows metrics
    /// (`usWinAscent`/`usWinDescent`) when their sum is non-zero, otherwise the
    /// default ascender/descender, then the OS/2 typographic metrics, and finally
    /// the font's bounding box.
    pub(super) fn of(font: &StyledFont) -> Self {
        let units_per_em = f32::from(font.rules.units_per_em());
        let head = font.rules.tables().head();
        let bounds = head.map(|head| (head.y_max(), head.y_min())).ok();
        let units = |(up, down): Extent| (f32::from(up), f32::from(down));
        let has_height = |extent: &(f32, f32)| extent.0 - extent.1 != 0.0;
        if let Some((ascender, descender)) = font.windows_extent().map(units).filter(has_height) {
            return Self {
                ascender,
                descender,
                line_gap: 0.0,
                units_per_em,
                uses_os2: true,
            };
        }
        let others = [Some(font.extent()), font.typographic_extent(), bounds];
        let mut others = others.into_iter().flatten().map(units);
        let (ascender, descender) = others.find(has_height).unwrap_or((units_per_em, 0.0));
        Self {
            ascender,
            descender,
            line_gap: f32::from(font.line_gap()),
            units_per_em,
            uses_os2: false,
        }
    }

    /// Ascender minus descender, in font units.
    pub fn real_height(&self) -> f32 {
        self.ascender - self.descender
    }

    /// What a font size is the height of, in font units: the ascender minus the
    /// descender, or the em if that is nothing.
    pub(super) fn sized_height(&self) -> f32 {
        let height = self.real_height();
        if height > 0.0 {
            height
        } else {
            self.units_per_em
        }
    }

    /// Em size in pixels for an ASS font size.
    ///
    /// ASS font sizes, as in VSFilter and libass, give the height of the
    /// ascender-to-descender box rather than the em, so fonts whose
    /// ascent plus descent differs from their em are scaled to fit.
    pub fn em_size(&self, font_size: f32) -> f32 {
        font_size * self.units_per_em / self.sized_height()
    }

    /// Calculate line height at given font size.
    ///
    /// The ascender-to-descender box equals the ASS font size, so the line
    /// height is the font size itself.
    pub fn line_height(&self, font_size: f32) -> f32 {
        font_size
    }

    /// Baseline offset from the top of the line box for an ASS font size.
    pub fn baseline(&self, font_size: f32) -> f32 {
        self.ascender * self.em_size(font_size) / self.units_per_em
    }

    /// Apply font spacing (letter spacing) to advance width
    pub fn apply_spacing(advance: f32, spacing: f32, _font_size: f32) -> f32 {
        advance + spacing
    }
}

#[cfg(test)]
mod tests {
    use super::super::shaping_fonts::StyledFont;
    use super::super::test_font::{build, with_tables};
    use super::FontMetrics;

    fn metrics(ascender: f32, descender: f32, units_per_em: f32) -> FontMetrics {
        FontMetrics {
            ascender,
            descender,
            line_gap: 0.0,
            units_per_em,
            uses_os2: true,
        }
    }

    #[test]
    fn em_size_fits_ascent_and_descent_to_font_size() {
        let latin = metrics(1854.0, -434.0, 2048.0);
        let em = latin.em_size(64.0);
        assert!((em - 64.0 * 2048.0 / 2288.0).abs() < 1e-3);
        assert!((latin.real_height() * em / latin.units_per_em - 64.0).abs() < 1e-3);
    }

    #[test]
    fn em_size_shrinks_tall_fonts_more() {
        let latin = metrics(1854.0, -434.0, 2048.0);
        let cjk = metrics(1160.0, -288.0, 1000.0);
        assert!(cjk.em_size(48.0) < latin.em_size(48.0));
        assert!((cjk.em_size(48.0) - 48.0 * 1000.0 / 1448.0).abs() < 1e-3);
    }

    #[test]
    fn em_size_falls_back_to_font_size_without_height() {
        assert!((metrics(0.0, 0.0, 1000.0).em_size(30.0) - 30.0).abs() < f32::EPSILON);
    }

    /// Of a font with this ascent and descent for Windows, and 800 and -200 for
    /// others.
    fn of_font(up: u16, down: u16) -> FontMetrics {
        let mut os2 = vec![0; 78];
        os2[74..76].copy_from_slice(&up.to_be_bytes());
        os2[76..78].copy_from_slice(&down.to_be_bytes());
        let font = with_tables(&build(1, &[], &[]), &[(*b"OS/2", os2)]);
        FontMetrics::of(&StyledFont::read(font, 0).expect("font"))
    }

    #[test]
    fn windows_metrics_count_unless_they_are_nothing() {
        let windows = of_font(900, 250);
        assert!(windows.uses_os2);
        assert_eq!((windows.ascender, windows.descender), (900.0, -250.0));
        let header = of_font(0, 0);
        assert!(!header.uses_os2);
        assert_eq!((header.ascender, header.descender), (800.0, -200.0));
        assert_eq!(header.units_per_em, 1000.0);
    }

    #[test]
    fn baseline_is_scaled_ascender() {
        let m = metrics(800.0, -200.0, 1000.0);
        assert!((m.baseline(50.0) - 40.0).abs() < 1e-3);
    }
}
