//! Splitting text by writing system. As in libass, each run that is shaped is
//! in one script, so nothing is kerned or joined across two of them.

#[cfg(feature = "nostd")]
use alloc::vec::Vec;

use core::ops::Range;

use harfrust::{Script as ShapedScript, Tag};
use unicode_script::{Script, UnicodeScript};

/// A byte range of the text that is shaped as one script.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ScriptRun {
    /// Byte range in the shaped text.
    pub(super) range: Range<usize>,
    /// Its script, `None` for text that no script lays claim to.
    pub(super) script: Option<ShapedScript>,
}

/// Split `text` into runs of one script. Characters that many scripts use,
/// such as spaces, digits and marks, belong to the script before them, or at
/// the start of the text to the one after them, as libass's
/// `ass_shaper_determine_script` has it.
pub(super) fn script_runs(text: &str) -> Vec<ScriptRun> {
    runs_of(text, scripts_of(text))
}

/// Split `text`, a part of a longer one in which its first character belongs
/// to the script `first` if many scripts use it, as [`script_runs`] does.
pub(super) fn script_runs_from(text: &str, first: Script) -> Vec<ScriptRun> {
    runs_of(text, scripts_from(text, first))
}

/// Like [`scripts_of`], of a `text` for [`script_runs_from`].
fn scripts_from(text: &str, first: Script) -> Vec<(usize, Script)> {
    let mut chars = own_scripts(text);
    if let Some((_, script)) = chars.first_mut().filter(|(_, script)| is_shared(*script)) {
        *script = first;
    }
    inherit(chars.iter_mut().map(|(_, script)| script));
    chars
}

/// The script of what follows `text` if many scripts use it, where `text`
/// belongs to the script `first` at its start.
pub(super) fn script_after(text: &str, first: Script) -> Script {
    let last = scripts_from(text, first).pop();
    last.map_or(first, |(_, script)| script)
}

/// Where the characters of `text` start and the scripts they belong to.
pub(super) fn scripts_of(text: &str) -> Vec<(usize, Script)> {
    let mut chars = own_scripts(text);
    inherit(chars.iter_mut().map(|(_, script)| script));
    inherit(chars.iter_mut().rev().map(|(_, script)| script));
    chars
}

/// Where the characters of `text` start and the scripts Unicode gives them.
fn own_scripts(text: &str) -> Vec<(usize, Script)> {
    let chars = text.char_indices();
    chars.map(|(start, ch)| (start, ch.script())).collect()
}

/// The runs of `text`, whose characters start and belong as `chars` says.
fn runs_of(text: &str, chars: Vec<(usize, Script)>) -> Vec<ScriptRun> {
    let mut end = text.len();
    let mut runs: Vec<ScriptRun> = chars
        .chunk_by(|a, b| a.1 == b.1)
        .rev()
        .map(|run| {
            let (start, script) = run[0];
            let range = start..core::mem::replace(&mut end, start);
            let script = shaped_script(script);
            ScriptRun { range, script }
        })
        .collect();
    runs.reverse();
    runs
}

/// Whether characters of `script` are used with others.
fn is_shared(script: Script) -> bool {
    matches!(script, Script::Common | Script::Inherited)
}

/// Give the shared ones of `scripts` the last script before them.
fn inherit<'a>(scripts: impl Iterator<Item = &'a mut Script>) {
    let mut last = Script::Unknown;
    for script in scripts {
        if !is_shared(*script) {
            last = *script;
        } else if last != Script::Unknown {
            *script = last;
        }
    }
}

/// The shaper's name for `script`, `None` when it is not a certain one.
fn shaped_script(script: Script) -> Option<ShapedScript> {
    if is_shared(script) || script == Script::Unknown {
        return None;
    }
    let name = script.short_name().as_bytes().first_chunk()?;
    ShapedScript::from_iso15924_tag(Tag::new(name))
}

#[cfg(test)]
mod tests {
    use super::script_runs;

    /// The runs of `text` with the ISO 15924 names of their scripts, or "-".
    fn runs(text: &str) -> Vec<(&str, String)> {
        script_runs(text)
            .into_iter()
            .map(|run| {
                let script = run.script.map(|script| script.tag().to_string());
                (&text[run.range], script.unwrap_or_else(|| "-".to_string()))
            })
            .collect()
    }

    fn named<'a>(runs: &[(&'a str, &str)]) -> Vec<(&'a str, String)> {
        runs.iter()
            .map(|&(text, script)| (text, script.to_string()))
            .collect()
    }

    #[test]
    fn shared_characters_belong_to_the_script_before_them() {
        assert_eq!(
            runs("Жук, 12 Ab\u{301}- 仮名かな"),
            named(&[
                ("Жук, 12 ", "Cyrl"),
                ("Ab\u{301}- ", "Latn"),
                ("仮名", "Hani"),
                ("かな", "Hira"),
            ])
        );
    }

    #[test]
    fn shared_characters_at_the_start_belong_to_the_script_after_them() {
        assert_eq!(runs("12: ab 3"), named(&[("12: ab 3", "Latn")]));
    }

    #[test]
    fn text_without_a_script_has_none() {
        assert_eq!(runs("12:30 …"), named(&[("12:30 …", "-")]));
        assert_eq!(runs(""), []);
    }

    /// U+E000 is for private use, so no script is known for it, and none is
    /// taken from it.
    #[test]
    fn an_unknown_script_is_not_passed_on() {
        assert_eq!(
            runs("a \u{E000} 1 b"),
            named(&[("a ", "Latn"), ("\u{E000}", "-"), (" 1 b", "Latn")])
        );
    }
}
