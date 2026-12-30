//! System fallback fonts for characters the requested and default families
//! lack, standing in for the platform fallback list libass asks its font
//! provider for.

#[cfg(feature = "nostd")]
use alloc::{string::String, vec::Vec};

use fontdb::{Database as FontDatabase, ID};

use super::instances::is_instance;

/// Families tried first, in order: general sans fonts, then Arabic, whose
/// digits some symbol fonts have too, then CJK, then symbol and emoji fonts with
/// outlines.
const PREFERRED: &[&str] = &[
    "Noto Sans",
    "Segoe UI",
    "Arial",
    "Liberation Sans",
    "DejaVu Sans",
    "Noto Sans Arabic",
    "Noto Sans CJK JP",
    "Noto Sans JP",
    "Yu Gothic",
    "Meiryo",
    "MS Gothic",
    "Hiragino Sans",
    "Noto Sans CJK SC",
    "Microsoft YaHei",
    "PingFang SC",
    "Noto Sans CJK TC",
    "Microsoft JhengHei",
    "Noto Sans CJK KR",
    "Malgun Gothic",
    "Segoe UI Symbol",
    "Segoe UI Emoji",
    "Noto Sans Symbols",
    "Noto Sans Symbols 2",
    "Noto Emoji",
    "Symbola",
];

/// The first family with an outline glyph for `ch` (any outline font when
/// `ch` is `None`), in [`fallback_order`].
pub(super) fn system_family(db: &FontDatabase, ch: Option<char>) -> Option<String> {
    fallback_order(db)
        .into_iter()
        .find(|(_, id)| super::font_select::has_glyph(db, *id, ch))
        .map(|(family, _)| String::from(family))
}

/// Faces in the order fallback tries them: the preferred families in order,
/// then other sans-serif families, then the rest, each group in name order.
/// The named styles of a variable font have the characters of its default one
/// and are left out.
fn fallback_order(db: &FontDatabase) -> Vec<(&str, ID)> {
    let faces = || db.faces().filter(|face| !is_instance(face.index));
    let mut others: Vec<(bool, &str, ID)> = faces()
        .filter_map(|face| Some((face.families.first()?.0.as_str(), face.id)))
        .filter(|(family, _)| !PREFERRED.iter().any(|p| p.eq_ignore_ascii_case(family)))
        .map(|(family, id)| (!family.contains("Sans"), family, id))
        .collect();
    others.sort_unstable_by(|a, b| (a.0, a.1).cmp(&(b.0, b.1)));
    let preferred = PREFERRED.iter().flat_map(|name| {
        faces()
            .filter(move |face| {
                face.families
                    .iter()
                    .any(|(f, _)| f.eq_ignore_ascii_case(name))
            })
            .map(|face| (face.families[0].0.as_str(), face.id))
    });
    preferred
        .chain(others.into_iter().map(|(_, family, id)| (family, id)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::fallback_order;

    #[test]
    fn preferred_then_sans_then_the_rest() {
        let mut db = fontdb::Database::new();
        for name in [
            "Symbola",
            "Zeta Serif",
            "Noto Sans Arabic",
            "Beta",
            "Alpha Sans",
            "DejaVu Sans",
            "noto sans",
        ] {
            db.push_face_info(fontdb::FaceInfo {
                id: fontdb::ID::dummy(),
                source: fontdb::Source::Binary(std::sync::Arc::new(Vec::<u8>::new())),
                index: 0,
                families: vec![(name.to_string(), fontdb::Language::English_UnitedStates)],
                post_script_name: name.to_string(),
                style: fontdb::Style::Normal,
                weight: fontdb::Weight::NORMAL,
                stretch: fontdb::Stretch::Normal,
                monospaced: false,
            });
        }
        let order: Vec<&str> = fallback_order(&db).into_iter().map(|(f, _)| f).collect();
        assert_eq!(
            order,
            [
                "noto sans",
                "DejaVu Sans",
                "Noto Sans Arabic",
                "Symbola",
                "Alpha Sans",
                "Beta",
                "Zeta Serif"
            ]
        );
    }
}
