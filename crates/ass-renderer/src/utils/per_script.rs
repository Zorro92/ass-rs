//! Keeping what is made of a script until the script changes.

use ass_core::parser::script::Revision;
use ass_core::parser::Script;

/// Something made of the last script.
#[derive(Debug, Clone)]
pub(crate) struct PerScript<T>(Option<(Revision, T)>);

impl<T> PerScript<T> {
    /// What was made of `script`. If that was another one, or an earlier version
    /// of this one, it is made now.
    pub(crate) fn of(&mut self, script: &Script, make: impl FnOnce() -> T) -> &T {
        let revision = script.revision();
        let kept = self.0.take().filter(|(kept, _)| *kept == revision);
        let (_, value) = self.0.insert(kept.unwrap_or_else(|| (revision, make())));
        value
    }

    /// Make it again the next time.
    pub(crate) fn clear(&mut self) {
        self.0 = None;
    }
}

impl<T> Default for PerScript<T> {
    fn default() -> Self {
        Self(None)
    }
}

#[cfg(test)]
mod tests {
    use super::{PerScript, Script};

    #[test]
    fn it_is_made_again_for_a_changed_script() {
        let mut script = Script::parse("[Script Info]\nTitle: Test\n").expect("parse");
        let other = script.clone();
        let mut kept = PerScript::default();
        assert_eq!(*kept.of(&script, || 1), 1);
        assert_eq!(*kept.of(&other, || 2), 1);
        script.set_events_format(vec!["Text"]);
        assert_eq!(*kept.of(&script, || 3), 3);
        assert_eq!(*kept.of(&other, || 4), 4);
        kept.clear();
        assert_eq!(*kept.of(&other, || 5), 5);
    }
}
