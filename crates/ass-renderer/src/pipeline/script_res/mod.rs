//! Script resolution settings, resolved the way libass resolves them.
//!
//! - `PlayResX`/`PlayResY`: a missing (or non-positive) value is derived
//!   from the other one, and with neither the script plays at 384×288.
//! - `LayoutResX`/`LayoutResY`: used only when both are positive. They set
//!   the resolution `\blur` (and, without `ScaledBorderAndShadow`, the border
//!   and shadow) are measured in; they do not rescale styles or positions.
//! - `ScaledBorderAndShadow`: "no" unless set, except for scripts with
//!   non-standard format lines and legacy FFmpeg conversions, which default
//!   to "yes".

use core::hash::{Hash, Hasher};

use ass_core::parser::{Script, Section};

mod header;

pub use header::is_ssa_script;

#[cfg(test)]
mod tests;

/// Resolution-related `[Script Info]` settings of a script.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ScriptResolution {
    /// `PlayResX`/`PlayResY` after libass's defaulting rules.
    pub play_res: (u32, u32),
    /// `LayoutResX`/`LayoutResY`, when both are set to positive values.
    pub layout_res: Option<(u32, u32)>,
    /// Whether border and shadow widths scale with `PlayRes`.
    pub scaled_border_and_shadow: bool,
}

impl ScriptResolution {
    /// Resolve the settings of `script`.
    #[must_use]
    pub fn from_script(script: &Script<'_>) -> Self {
        let int = |key: &str| header_value(script, key).map_or(0, parse_int_header);
        let layout = (int("LayoutResX"), int("LayoutResY"));
        let scaled_border_and_shadow = match header_value(script, "ScaledBorderAndShadow") {
            Some(value) => parse_bool(value),
            None => header::defaults_to_scaled_border(script),
        };
        Self {
            play_res: default_play_res(int("PlayResX"), int("PlayResY")),
            layout_res: (layout.0 > 0 && layout.1 > 0)
                .then(|| (layout.0.unsigned_abs(), layout.1.unsigned_abs())),
            scaled_border_and_shadow,
        }
    }

    /// Resolution that `\blur` is measured in: `LayoutRes` when set, else the
    /// given storage (video) size, as libass does.
    #[must_use]
    pub fn layout_or(&self, storage: (u32, u32)) -> (u32, u32) {
        self.layout_res.unwrap_or(storage)
    }
}

/// The value of the `[Script Info]` header `key`. Of several ones, in the same
/// section or in others, the last counts, as in libass.
pub(crate) fn header_value<'a>(script: &Script<'a>, key: &str) -> Option<&'a str> {
    let sections = script.sections().iter().rev();
    let infos = sections.filter_map(|section| match section {
        Section::ScriptInfo(info) => Some(info),
        _ => None,
    });
    let mut fields = infos.flat_map(|info| info.fields.iter().rev());
    fields
        .find(|(name, _)| *name == key)
        .map(|(_, value)| *value)
}

/// Hash all that `script` says besides its events, fonts and graphics: its
/// header, its styles, and how these are read.
pub(crate) fn hash_settings(script: &Script<'_>, hasher: &mut impl Hasher) {
    ScriptResolution::from_script(script).hash(hasher);
    is_ssa_script(script).hash(hasher);
    script.styles_format().hash(hasher);
    script.events_format().hash(hasher);
    for section in script.sections() {
        match section {
            Section::ScriptInfo(info) => info.hash(hasher),
            Section::Styles(styles) => styles.hash(hasher),
            Section::Events(_) | Section::Fonts(_) | Section::Graphics(_) => {}
        }
    }
}

/// Fill in a missing `PlayResX` or `PlayResY` (zero or negative) the way
/// libass does: 384×288 with neither, 1280×1024 from either half of it,
/// otherwise a 4:3 frame from the one that is set.
#[must_use]
pub fn default_play_res(x: i32, y: i32) -> (u32, u32) {
    match (x > 0, y > 0) {
        (true, true) => (x.unsigned_abs(), y.unsigned_abs()),
        (false, false) => (384, 288),
        (true, false) if x == 1280 => (1280, 1024),
        (true, false) => {
            let x = x.unsigned_abs();
            (x, ((x - 1) - (x - 1) / 4).max(1))
        }
        (false, true) if y == 1024 => (1280, 1024),
        (false, true) => {
            let y = y.unsigned_abs();
            (y.saturating_add(y / 3).min(i32::MAX.unsigned_abs()), y)
        }
    }
}

/// Parse an integer header value like libass: optional `&H`/`0x` for hex,
/// leading spaces and sign allowed, digits read until the first non-digit,
/// wrapping modulo 2³², and 0 when there are no digits.
#[must_use]
pub fn parse_int_header(value: &str) -> i32 {
    let (radix, rest) = match value.get(..2) {
        Some(prefix) if prefix.eq_ignore_ascii_case("&h") || prefix.eq_ignore_ascii_case("0x") => {
            (16, &value[2..])
        }
        _ => (10, value),
    };
    let rest = rest.trim_start();
    let (negative, rest) = match rest.as_bytes().first() {
        Some(b'-') => (true, &rest[1..]),
        Some(b'+') => (false, &rest[1..]),
        _ => (false, rest),
    };
    let rest = if radix == 16 && rest.get(..2).is_some_and(|p| p.eq_ignore_ascii_case("0x")) {
        &rest[2..]
    } else {
        rest
    };
    let magnitude = rest
        .chars()
        .map_while(|c| c.to_digit(radix))
        .fold(0u32, |acc, digit| {
            acc.wrapping_mul(radix).wrapping_add(digit)
        });
    let signed = if negative {
        magnitude.wrapping_neg()
    } else {
        magnitude
    };
    i32::from_ne_bytes(signed.to_ne_bytes())
}

/// Parse a boolean header value like libass: true for a value starting with
/// "yes" (any case) or a positive integer (`strtol` > 0: an optional `+`,
/// then digits that are not all zero).
#[must_use]
pub fn parse_bool(value: &str) -> bool {
    let value = value.trim_start();
    let yes = value
        .get(..3)
        .is_some_and(|p| p.eq_ignore_ascii_case("yes"));
    let digits = value.strip_prefix('+').unwrap_or(value);
    yes || digits
        .chars()
        .take_while(char::is_ascii_digit)
        .any(|c| c != '0')
}
