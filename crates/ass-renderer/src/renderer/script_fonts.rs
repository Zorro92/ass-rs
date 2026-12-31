//! The fonts embedded in the script being rendered.

use core::hash::{BuildHasher, Hash, Hasher};

use ahash::RandomState;
use ass_core::parser::ast::Font;
use ass_core::parser::{Script, Section};

use crate::pipeline::font_set::FontSet;

/// Data lines at the start of a font that tell it from others. They hold its
/// table directory, which has a checksum of every table.
const DIRECTORY_LINES: usize = 16;

/// Keeps the fonts of the last script, so that they are decoded once and not
/// for every frame.
#[derive(Default)]
pub(super) struct ScriptFonts {
    hasher: RandomState,
    last: Option<(u64, FontSet)>,
}

impl ScriptFonts {
    /// The fonts to draw `script` with: its own and then `fonts`.
    pub(super) fn with_embedded(&mut self, script: &Script, fonts: &FontSet) -> FontSet {
        let Some(key) = self.key(script, fonts) else {
            self.last = None;
            return fonts.clone();
        };
        match &self.last {
            Some((last_key, last)) if *last_key == key => last.clone(),
            _ => {
                let files = embedded(script).filter_map(|font| font.decode_data().ok());
                let set = fonts.with_files_first(files);
                self.last = Some((key, set.clone()));
                set
            }
        }
    }

    /// The fonts to draw the last script with, if it has some of its own.
    pub(super) fn last(&self) -> Option<&FontSet> {
        self.last.as_ref().map(|(_, fonts)| fonts)
    }

    /// A key of the script's fonts and `fonts`, or `None` for a script
    /// without fonts.
    fn key(&self, script: &Script, fonts: &FontSet) -> Option<u64> {
        let mut fonts_in_script = embedded(script).peekable();
        fonts_in_script.peek()?;
        let mut hasher = self.hasher.build_hasher();
        fonts.id().hash(&mut hasher);
        for font in fonts_in_script {
            let directory = font.data_lines.iter().take(DIRECTORY_LINES);
            (font.filename, font.data_lines.len()).hash(&mut hasher);
            directory.for_each(|line| line.hash(&mut hasher));
        }
        Some(hasher.finish())
    }
}

/// The fonts in the script's `[Fonts]` sections.
fn embedded<'a>(script: &'a Script) -> impl Iterator<Item = &'a Font<'a>> {
    script
        .sections()
        .iter()
        .filter_map(|section| match section {
            Section::Fonts(fonts) => Some(fonts),
            _ => None,
        })
        .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(kept: &mut ScriptFonts, source: &str, fonts: &FontSet) -> u64 {
        let script = Script::parse(source).expect("parse");
        kept.with_embedded(&script, fonts).id()
    }

    /// A set is made again when the script's fonts or the others change. The
    /// file here is an empty font, so a stored set is told by its key.
    #[test]
    fn a_set_is_kept_while_its_fonts_are_the_same() {
        let fonts = FontSet::system();
        let mut kept = ScriptFonts::default();
        let mut key = |source: &str, fonts: &FontSet| {
            id(&mut kept, source, fonts);
            kept.last.as_ref().map(|(key, _)| *key)
        };
        let one = "[Fonts]\nfontname: a.ttf\n1W&U\n";
        let first = key(one, &fonts);
        assert!(first.is_some());
        assert_eq!(key(&format!("{one}\n[Events]\n"), &fonts), first);
        assert_ne!(key("[Fonts]\nfontname: a.ttf\n1W&V\n", &fonts), first);
        assert_ne!(key("[Fonts]\nfontname: b.ttf\n1W&U\n", &fonts), first);
        assert_ne!(key(one, &FontSet::new(fontdb::Database::new())), first);
        assert_eq!(key("[Events]\n", &fonts), None);
    }
}
