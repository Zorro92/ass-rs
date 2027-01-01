//! The fonts text is laid out and drawn with.

use core::sync::atomic::{AtomicU64, Ordering};

#[cfg(feature = "nostd")]
use alloc::{string::String, sync::Arc, vec::Vec};
#[cfg(not(feature = "nostd"))]
use std::sync::Arc;
use std::sync::OnceLock;

use fontdb::Database as FontDatabase;

use super::platform_fonts::PlatformFonts;
use super::shaping::{
    added_faces::AddedFaces, face_names::NameIndex, faces::FontFiles, fallback::system_family,
    font_file::add_font_file, font_select::FoundFaces, hinter::Hinters, shaped_texts::ShapedTexts,
    shaping_fonts::ShapingFonts, turned_glyphs::TurnedGlyphs, with_aliases,
};

/// Id of the installed fonts, which every renderer shares.
const SYSTEM_ID: u64 = 0;

/// A font database that caches can tell from others.
///
/// Neither a family name nor a [`fontdb::ID`] stands for one font: two
/// databases can have different fonts for both. So what is cached for a font
/// also depends on the [`id`](Self::id) of its set.
#[derive(Clone)]
pub struct FontSet {
    database: Arc<FontDatabase>,
    names: Arc<OnceLock<NameIndex>>,
    found: Arc<FoundFaces>,
    added: Arc<AddedFaces>,
    files: Arc<FontFiles>,
    hinters: Arc<Hinters>,
    shaping_fonts: Arc<ShapingFonts>,
    shaped: Arc<ShapedTexts>,
    turned: Arc<TurnedGlyphs>,
    /// The set this one is made of. Its fonts are the last ones here.
    base: Option<Arc<FontSet>>,
    /// What picks fonts for those that a script asks for in vain.
    platform: Option<Arc<dyn PlatformFonts>>,
    id: u64,
}

impl FontSet {
    /// A set of the fonts in `database`.
    pub fn new(database: FontDatabase) -> Self {
        Self {
            database: Arc::new(database),
            names: Arc::default(),
            found: Arc::default(),
            added: Arc::default(),
            files: Arc::default(),
            hinters: Arc::default(),
            shaping_fonts: Arc::default(),
            shaped: Arc::default(),
            turned: Arc::default(),
            base: None,
            platform: None,
            id: new_id(),
        }
    }

    /// The installed fonts, which are looked up once per process. What is drawn
    /// with them is only kept as long as this set and its copies.
    pub fn system() -> Self {
        static SYSTEM: OnceLock<FontSet> = OnceLock::new();
        let fonts = || Self {
            #[cfg(not(feature = "nostd"))]
            database: super::font_loader::shared_system_fonts(),
            #[cfg(feature = "nostd")]
            database: Arc::default(),
            names: Arc::default(),
            found: Arc::default(),
            added: Arc::default(),
            files: Arc::default(),
            hinters: Arc::default(),
            shaping_fonts: Arc::default(),
            shaped: Arc::default(),
            turned: Arc::default(),
            base: None,
            platform: None,
            id: SYSTEM_ID,
        };
        Self {
            added: Arc::default(),
            files: Arc::default(),
            hinters: Arc::default(),
            shaping_fonts: Arc::default(),
            shaped: Arc::default(),
            turned: Arc::default(),
            ..SYSTEM.get_or_init(fonts).clone()
        }
    }

    /// These fonts, after those in `files`: of two fonts with the same name,
    /// the first is used. Files that are not fonts are left out.
    #[must_use]
    pub fn with_files_first(&self, files: impl IntoIterator<Item = Vec<u8>>) -> Self {
        let mut database = FontDatabase::new();
        for file in files {
            add_font_file(&mut database, file);
        }
        if database.is_empty() {
            return self.clone();
        }
        for face in self.database.faces() {
            database.push_face_info(face.clone());
        }
        Self {
            files: Arc::clone(&self.files),
            base: Some(Arc::new(self.clone())),
            platform: self.platform.clone(),
            ..Self::new(database)
        }
    }

    /// These fonts, of which `platform` picks those that a script asks for in
    /// vain.
    #[must_use]
    pub fn with_platform(&self, platform: impl PlatformFonts + 'static) -> Self {
        Self {
            found: Arc::default(),
            added: Arc::default(),
            shaped: Arc::default(),
            turned: Arc::default(),
            platform: Some(Arc::new(platform)),
            id: new_id(),
            ..self.clone()
        }
    }

    /// The families to look for when a script asks for `family`.
    pub(crate) fn substitutes(&self, family: &str) -> Vec<String> {
        let platform = self.platform.as_deref();
        platform.map_or_else(|| with_aliases(family), |fonts| fonts.substitutes(family))
    }

    /// The family to draw `ch` in, or any text without one, when `family` can't.
    pub(crate) fn fallback(&self, family: &str, ch: Option<char>) -> Option<String> {
        match &self.platform {
            Some(platform) => platform.fallback(family, ch),
            None => system_family(&self.database, ch),
        }
    }

    /// The fonts.
    pub fn database(&self) -> &FontDatabase {
        &self.database
    }

    /// The fonts, to change them. The set gets a new id, and other copies of
    /// it keep the fonts they have.
    pub fn database_mut(&mut self) -> &mut FontDatabase {
        self.id = new_id();
        self.names = Arc::default();
        self.found = Arc::default();
        self.added = Arc::default();
        self.hinters = Arc::default();
        self.shaping_fonts = Arc::default();
        self.shaped = Arc::default();
        self.turned = Arc::default();
        self.base = None;
        Arc::make_mut(&mut self.database)
    }

    /// The names of the fonts, which are read the first time they are needed.
    pub(crate) fn names(&self) -> &NameIndex {
        self.names.get_or_init(|| match &self.base {
            Some(base) => NameIndex::ending_with(&self.database, &base.database, base.names()),
            None => NameIndex::of(&self.database),
        })
    }

    /// The fonts that were looked up in this set so far.
    pub(crate) fn found(&self) -> &FoundFaces {
        &self.found
    }

    /// The fonts that draw what others of them lack, as far as text needed them.
    pub(crate) fn added(&self) -> &AddedFaces {
        &self.added
    }

    /// The files of these fonts that were read last.
    pub(crate) fn files(&self) -> &FontFiles {
        &self.files
    }

    /// What hints the glyphs of these fonts.
    pub(crate) fn hinters(&self) -> &Hinters {
        &self.hinters
    }

    /// Those of these fonts that text was shaped with last.
    pub(crate) fn shaping_fonts(&self) -> &ShapingFonts {
        &self.shaping_fonts
    }

    /// The texts that were shaped with these fonts last.
    pub(crate) fn shaped(&self) -> &ShapedTexts {
        &self.shaped
    }

    /// The bytes that files, fonts and texts take which are kept for this set
    /// and those it is made of. They all share the files.
    pub(crate) fn kept_bytes(&self) -> usize {
        let others = match &self.base {
            Some(base) => base.kept_bytes(),
            None => self.files.kept_bytes(),
        };
        self.shaping_fonts.kept_bytes() + self.shaped.kept_bytes() + others
    }

    /// Drop those of them that were used longest ago, so that this `share` of
    /// their memory is left.
    pub(crate) fn drop_oldest(&self, share: f64) {
        self.shaping_fonts.drop_oldest(share);
        self.shaped.drop_oldest(share);
        match &self.base {
            Some(base) => base.drop_oldest(share),
            None => self.files.drop_oldest(share),
        }
    }

    /// The glyphs of `@` fonts that text needed so far.
    pub(crate) fn turned(&self) -> &TurnedGlyphs {
        &self.turned
    }

    /// A number that sets with different fonts never share.
    pub const fn id(&self) -> u64 {
        self.id
    }
}

fn new_id() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(SYSTEM_ID + 1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct NoFonts;

    impl PlatformFonts for NoFonts {
        fn substitutes(&self, _: &str) -> Vec<String> {
            Vec::new()
        }

        fn fallback(&self, _: &str, _: Option<char>) -> Option<String> {
            None
        }
    }

    #[test]
    fn files_that_are_not_fonts_are_left_out() {
        let fonts = FontSet::system();
        let same = fonts.with_files_first([Vec::new(), b"not a font".to_vec()]);
        assert_eq!(same.id(), fonts.id());
    }

    #[test]
    fn copies_share_the_names() {
        let fonts = FontSet::new(FontDatabase::new());
        let copy = fonts.with_platform(NoFonts);
        fonts.names();
        assert!(copy.names.get().is_some());
        let changed = &mut fonts.clone();
        changed.database_mut();
        assert!(changed.names.get().is_none());
    }

    #[test]
    fn a_changed_copy_leaves_the_original_alone() {
        let original = FontSet::system();
        let mut copy = original.clone();
        let count = original.database().len();
        copy.database_mut().load_font_data(Vec::new());
        copy.database_mut().set_serif_family("Other");
        assert_ne!(copy.id(), original.id());
        assert_eq!(copy.database().len(), count);
        assert_ne!(
            original.database().family_name(&fontdb::Family::Serif),
            "Other"
        );
    }
}
