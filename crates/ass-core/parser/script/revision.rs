//! Telling whether a script still says the same without comparing it.

use core::sync::atomic::{AtomicUsize, Ordering};

use super::Script;

/// Stands for all that a [`Script`] says.
///
/// Every script that is parsed has a new one, and gets another one with every
/// change. A clone has that of its original until one of them changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Revision(usize);

impl Revision {
    /// One that no script has had in this process.
    pub(super) fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        Self(NEXT.fetch_add(1, Ordering::Relaxed))
    }
}

impl Script<'_> {
    /// The revision of this script, with which something made from it can be
    /// kept until it changes.
    ///
    /// Scripts with the same revision say the same. Others may do so, too: this
    /// is not part of comparing two scripts.
    ///
    /// # Example
    ///
    /// ```
    /// use ass_core::Script;
    ///
    /// let source = "[Script Info]\nTitle: Example";
    /// let mut script = Script::parse(source)?;
    /// let kept = script.clone();
    /// assert_eq!(kept.revision(), script.revision());
    ///
    /// script.set_events_format(vec!["Start", "End", "Text"]);
    /// assert_ne!(kept.revision(), script.revision());
    /// assert_ne!(kept.revision(), Script::parse(source)?.revision());
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    #[must_use]
    pub const fn revision(&self) -> Revision {
        self.revision
    }
}
