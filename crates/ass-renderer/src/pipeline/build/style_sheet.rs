//! The styles of a script, and how its events and tags find them, as in libass
//! (`ass_lookup_style` and `lookup_style_strict`).

#[cfg(feature = "nostd")]
use alloc::string::String;
#[cfg(not(feature = "nostd"))]
use std::string::String;

use ahash::AHashMap;
use ass_core::parser::{Script, Section};

use super::OwnedStyle;
use crate::pipeline::script_res::is_ssa_script;

/// The name of the style that stands in for unknown ones.
const DEFAULT: &str = "Default";

/// The styles of a script by their names. Of styles with the same name the last
/// one counts.
pub(super) struct StyleSheet {
    /// The script's style `Default`, or else the one libass has built in.
    default: OwnedStyle,
    others: AHashMap<String, OwnedStyle>,
}

impl Default for StyleSheet {
    fn default() -> Self {
        Self {
            default: OwnedStyle::built_in(),
            others: AHashMap::new(),
        }
    }
}

impl StyleSheet {
    pub(super) fn of_script(script: &Script) -> Self {
        let (format, ssa) = (script.styles_format(), is_ssa_script(script));
        let mut sheet = Self::default();
        for section in script.sections() {
            let Section::Styles(styles) = section else {
                continue;
            };
            for style in styles {
                let mut style = OwnedStyle::from_style(style, format, ssa);
                style.name = match style.name.trim_start_matches('*') {
                    "" => DEFAULT.into(),
                    name => name.into(),
                };
                sheet.add(style);
            }
        }
        sheet
    }

    fn add(&mut self, style: OwnedStyle) {
        if style.name == DEFAULT {
            self.default = style;
        } else {
            self.others.insert(style.name.clone(), style);
        }
    }

    /// The style of exactly this `name`, which is how `\r` looks for one.
    pub(super) fn named(&self, name: &str) -> Option<&OwnedStyle> {
        if name == DEFAULT {
            Some(&self.default)
        } else {
            self.others.get(name)
        }
    }

    /// The style of an event that asks for `name`. Stars before it mean
    /// nothing, `Default` can be written in any case, and an unknown name stands
    /// for `Default` too.
    pub(super) fn of_event(&self, name: &str) -> &OwnedStyle {
        self.others
            .get(name.trim_start_matches('*'))
            .filter(|style| !style.name.eq_ignore_ascii_case(DEFAULT))
            .unwrap_or(&self.default)
    }
}
