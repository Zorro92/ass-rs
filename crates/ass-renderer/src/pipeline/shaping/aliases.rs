//! Metric-compatible family substitutes, standing in for the aliases
//! fontconfig gives libass.

#[cfg(feature = "nostd")]
use alloc::vec::Vec;

/// Metric-compatible substitutes, in the order fontconfig's metric aliases
/// list them.
const ALIASES: &[(&str, &[&str])] = &[
    (
        "Arial",
        &[
            "Arimo",
            "Liberation Sans",
            "Albany",
            "Albany AMT",
            "Helvetica",
            "Nimbus Sans",
        ],
    ),
    (
        "Helvetica",
        &[
            "Nimbus Sans",
            "TeX Gyre Heros",
            "Arial",
            "Arimo",
            "Liberation Sans",
        ],
    ),
    (
        "Arial Narrow",
        &[
            "Liberation Sans Narrow",
            "Helvetica Narrow",
            "Nimbus Sans Narrow",
        ],
    ),
    (
        "Times New Roman",
        &[
            "Tinos",
            "Liberation Serif",
            "Thorndale",
            "Thorndale AMT",
            "Times",
            "Nimbus Roman",
        ],
    ),
    (
        "Times",
        &[
            "Nimbus Roman",
            "TeX Gyre Termes",
            "Times New Roman",
            "Tinos",
            "Liberation Serif",
        ],
    ),
    (
        "Courier New",
        &[
            "Cousine",
            "Liberation Mono",
            "Cumberland",
            "Cumberland AMT",
            "Courier",
            "Nimbus Mono PS",
        ],
    ),
    (
        "Courier",
        &[
            "Nimbus Mono PS",
            "TeX Gyre Cursor",
            "Courier New",
            "Cousine",
            "Liberation Mono",
        ],
    ),
    ("Georgia", &["Gelasio"]),
    ("Cambria", &["Caladea"]),
    ("Calibri", &["Carlito"]),
];

/// `family` followed by its metric-compatible substitutes.
pub(super) fn with_aliases(family: &str) -> Vec<&str> {
    let aliases = ALIASES
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(family))
        .map_or(&[][..], |(_, aliases)| aliases);
    core::iter::once(family)
        .chain(aliases.iter().copied())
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
        assert_eq!(with_aliases("No Such Font"), ["No Such Font"]);
    }
}
