//! Font metrics handling for libass/VSFilter compatibility

use ttf_parser::Face;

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
    /// Get font metrics with VSFilter compatibility.
    ///
    /// Follows the GDI-style selection libass uses: the OS/2 Windows metrics
    /// (`usWinAscent`/`usWinDescent`) when their sum is non-zero, otherwise the
    /// default ascender/descender, then the OS/2 typographic metrics, and finally
    /// the font's bounding box.
    pub fn from_face(face: &Face) -> Self {
        let os2 = face.tables().os2;
        let windows = os2.map(|os2| (os2.windows_ascender(), os2.windows_descender()));
        let typographic = os2.map(|os2| (os2.typographic_ascender(), os2.typographic_descender()));
        let own = (face.ascender(), face.descender());
        Self::choose(face, windows, own, typographic)
    }

    /// The same for `font`, which is parsed as `face`, in its style.
    pub(super) fn of(face: &Face<'_>, font: &StyledFont) -> Self {
        let windows = font.windows_extent(face);
        let typographic = font.typographic_extent(face);
        Self::choose(face, windows, font.extent(face), typographic)
    }

    fn choose(
        face: &Face<'_>,
        windows: Option<Extent>,
        own: Extent,
        typographic: Option<Extent>,
    ) -> Self {
        let units_per_em = f32::from(face.units_per_em());
        let bbox = face.global_bounding_box();
        let units = |(up, down): Extent| (f32::from(up), f32::from(down));
        let has_height = |extent: &(f32, f32)| extent.0 - extent.1 != 0.0;
        if let Some((ascender, descender)) = windows.map(units).filter(has_height) {
            return Self {
                ascender,
                descender,
                line_gap: 0.0,
                units_per_em,
                uses_os2: true,
            };
        }
        let others = [Some(own), typographic, Some((bbox.y_max, bbox.y_min))];
        let mut others = others.into_iter().flatten().map(units);
        let (ascender, descender) = others.find(has_height).unwrap_or((units_per_em, 0.0));
        Self {
            ascender,
            descender,
            line_gap: f32::from(face.line_gap()),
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

    #[cfg(not(feature = "nostd"))]
    #[test]
    fn from_face_uses_windows_metrics() {
        let mut db = fontdb::Database::new();
        db.load_system_fonts();
        let checked = db
            .faces()
            .filter_map(|info| {
                db.with_face_data(info.id, |data, index| {
                    let face = ttf_parser::Face::parse(data, index).ok()?;
                    let os2 = face.tables().os2?;
                    let (ascender, descender) = (os2.windows_ascender(), os2.windows_descender());
                    if ascender == 0 || descender == 0 {
                        return None;
                    }
                    let m = FontMetrics::from_face(&face);
                    assert!(m.uses_os2);
                    assert!((m.ascender - f32::from(ascender)).abs() < f32::EPSILON);
                    assert!((m.descender - f32::from(descender)).abs() < f32::EPSILON);
                    Some(())
                })?
            })
            .take(5)
            .count();
        assert!(checked > 0, "no system font with Windows metrics found");
    }

    #[test]
    fn baseline_is_scaled_ascender() {
        let m = metrics(800.0, -200.0, 1000.0);
        assert!((m.baseline(50.0) - 40.0).abs() < 1e-3);
    }
}
