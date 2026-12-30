//! Finding the installed fonts

#[cfg(not(feature = "nostd"))]
use std::path::Path;

#[cfg(not(feature = "nostd"))]
use fontdb::{Database as FontDatabase, Source};

/// Lazily-loaded, process-wide system font database, shared via `Arc`.
///
/// `load_system_fonts` scans every installed font and is expensive (tens of ms),
/// so it is run once and the result shared. Read-only callers — notably the
/// software backend, which builds a fresh instance every frame — clone the `Arc`
/// instead of re-scanning, which was previously the dominant per-frame cost.
#[cfg(not(feature = "nostd"))]
pub fn shared_system_fonts() -> std::sync::Arc<FontDatabase> {
    use std::sync::{Arc, OnceLock};
    static CACHE: OnceLock<Arc<FontDatabase>> = OnceLock::new();
    CACHE
        .get_or_init(|| {
            let mut db = FontDatabase::new();
            db.load_system_fonts();
            // Best-effort fallback dirs for broader (e.g. CJK) coverage on Unix;
            // Windows fonts are already covered by load_system_fonts.
            let dirs = [
                "/usr/share/fonts",
                "/usr/local/share/fonts",
                "/System/Library/Fonts",
                "/System/Library/Fonts/Supplemental",
                "/Library/Fonts",
            ];
            for dir in dirs {
                add_folder(&mut db, Path::new(dir));
            }
            if let Ok(home) = std::env::var("HOME") {
                add_folder(&mut db, &Path::new(&home).join(".fonts"));
            }
            super::shaping::instances::add_instances(&mut db);
            Arc::new(db)
        })
        .clone()
}

/// List the fonts in `folder` and the folders in it, unless some of them are
/// listed already: fontdb lists a folder of the system as a whole.
#[cfg(not(feature = "nostd"))]
fn add_folder(database: &mut FontDatabase, folder: &Path) {
    let is_listed = database.faces().any(|face| match &face.source {
        Source::File(path) | Source::SharedFile(path, _) => path.starts_with(folder),
        Source::Binary(_) => false,
    });
    if !is_listed {
        database.load_fonts_dir(folder);
    }
}

#[cfg(test)]
mod tests {
    use super::shared_system_fonts;
    use std::collections::HashSet;

    #[test]
    fn a_font_is_listed_once() {
        let fonts = shared_system_fonts();
        let mut listed = HashSet::new();
        for face in fonts.faces() {
            assert!(
                listed.insert((format!("{:?}", face.source), face.index)),
                "{} is listed twice",
                face.post_script_name
            );
        }
    }
}
