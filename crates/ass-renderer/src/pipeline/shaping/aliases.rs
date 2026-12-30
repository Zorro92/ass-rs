//! Family substitutes, standing in for the aliases fontconfig gives libass.

#[cfg(feature = "nostd")]
use alloc::{string::String, vec::Vec};

/// Families and what stands in for them, mostly copies of the same design, in
/// fontconfig's order. The generic families are those libass maps itself where
/// there is no fontconfig.
const ALIASES: &[(&[&str], &[&str])] = &[
    (
        &["Arial", "ArialMT", "sans-serif"],
        &[
            "Arial",
            "Arimo",
            "Liberation Sans",
            "Albany",
            "Albany AMT",
            "Helvetica",
            "Nimbus Sans",
        ],
    ),
    (
        &["Helvetica"],
        &[
            "Nimbus Sans",
            "TeX Gyre Heros",
            "Arial",
            "Arimo",
            "Liberation Sans",
        ],
    ),
    (
        &["Arial Narrow"],
        &[
            "Liberation Sans Narrow",
            "Helvetica Narrow",
            "Nimbus Sans Narrow",
        ],
    ),
    (
        &["Helvetica Narrow"],
        &[
            "Nimbus Sans Narrow",
            "TeX Gyre Heros Cn",
            "Arial Narrow",
            "Liberation Sans Narrow",
        ],
    ),
    (
        &["Times New Roman", "serif"],
        &[
            "Times New Roman",
            "Tinos",
            "Liberation Serif",
            "Thorndale",
            "Thorndale AMT",
            "Times",
            "Nimbus Roman",
        ],
    ),
    (
        &["Times"],
        &[
            "Nimbus Roman",
            "TeX Gyre Termes",
            "Times New Roman",
            "Tinos",
            "Liberation Serif",
        ],
    ),
    (
        &["Courier New", "monospace"],
        &[
            "Courier New",
            "Cousine",
            "Liberation Mono",
            "Cumberland",
            "Cumberland AMT",
            "Courier",
            "Nimbus Mono PS",
        ],
    ),
    (
        &["Courier"],
        &[
            "Nimbus Mono PS",
            "TeX Gyre Cursor",
            "Courier New",
            "Cousine",
            "Liberation Mono",
        ],
    ),
    (&["Georgia"], &["Gelasio"]),
    (&["Cambria"], &["Caladea"]),
    (&["Calibri"], &["Carlito"]),
    (
        &["Palatino", "Palatino Linotype"],
        &["P052", "Palatino Linotype", "TeX Gyre Pagella"],
    ),
    (
        &["ITC Bookman", "Bookman Old Style"],
        &["URW Bookman", "Bookman Old Style", "TeX Gyre Bonum"],
    ),
    (
        &["New Century Schoolbook", "Century Schoolbook", "Century"],
        &["C059", "Century Schoolbook", "TeX Gyre Schola"],
    ),
    (
        &["ITC Avant Garde Gothic"],
        &["URW Gothic", "TeX Gyre Adventor"],
    ),
    (&["ITC Zapf Chancery"], &["Z003", "TeX Gyre Chorus"]),
    (
        &["Zapf Dingbats", "ITC Zapf Dingbats", "Dingbats"],
        &["D050000L"],
    ),
    (&["Symbol"], &["Standard Symbols PS", "SymbolNeu"]),
];

/// `family` followed by what stands in for it.
pub(crate) fn with_aliases(family: &str) -> Vec<String> {
    let is_family = |name: &str| name.eq_ignore_ascii_case(family);
    let aliases = ALIASES
        .iter()
        .find(|(names, _)| names.iter().any(|name| is_family(name)))
        .map_or(&[][..], |(_, aliases)| aliases);
    core::iter::once(family)
        .chain(aliases.iter().copied().filter(|name| !is_family(name)))
        .map(String::from)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::with_aliases;

    #[test]
    fn aliases_follow_the_family() {
        assert_eq!(
            with_aliases("arial")[..3],
            ["arial", "Arimo", "Liberation Sans"]
        );
        assert_eq!(
            with_aliases("Bookman Old Style"),
            ["Bookman Old Style", "URW Bookman", "TeX Gyre Bonum"]
        );
        assert_eq!(
            with_aliases("Symbol")[..2],
            ["Symbol", "Standard Symbols PS"]
        );
        assert_eq!(with_aliases("No Such Font"), ["No Such Font"]);
    }
}
