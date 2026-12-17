//! System fallback fonts for characters the requested and default families
//! lack, standing in for the platform fallback list libass asks its font
//! provider for.

#[cfg(feature = "nostd")]
use alloc::{string::String, vec::Vec};

use fontdb::Database as FontDatabase;

/// Families tried first, in order: general sans fonts, then CJK, then symbol
/// and emoji fonts with outlines.
const PREFERRED: &[&str] = &[
    "Noto Sans",
    "Segoe UI",
    "Arial",
    "Liberation Sans",
    "DejaVu Sans",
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
/// `ch` is `None`): the preferred families in order, then other sans-serif
/// families, then the rest, each group in name order.
pub(super) fn system_family(db: &FontDatabase, ch: Option<char>) -> Option<String> {
    let mut others: Vec<(bool, &str, fontdb::ID)> = db
        .faces()
        .filter_map(|face| Some((face.families.first()?.0.as_str(), face.id)))
        .filter(|(family, _)| !PREFERRED.iter().any(|p| p.eq_ignore_ascii_case(family)))
        .map(|(family, id)| (!family.contains("Sans"), family, id))
        .collect();
    others.sort_unstable_by(|a, b| (a.0, a.1).cmp(&(b.0, b.1)));
    let preferred = PREFERRED.iter().flat_map(|name| {
        db.faces()
            .filter(move |face| {
                face.families
                    .iter()
                    .any(|(f, _)| f.eq_ignore_ascii_case(name))
            })
            .map(|face| (face.families[0].0.as_str(), face.id))
    });
    preferred
        .chain(others.into_iter().map(|(_, family, id)| (family, id)))
        .find(|(_, id)| super::font_select::has_glyph(db, *id, ch))
        .map(|(family, _)| String::from(family))
}
