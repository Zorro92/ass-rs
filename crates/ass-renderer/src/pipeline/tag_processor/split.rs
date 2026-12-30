//! Splitting an override block into its tags, as libass's `ass_parse_tags`
//! does. A tag is a backslash, a name from [`NAMES`] and its arguments: those
//! in parentheses, then the value right after the name.

#[cfg(feature = "nostd")]
use alloc::vec::Vec;

use smallvec::SmallVec;

/// What libass skips around names and arguments.
const BLANKS: [char; 2] = [' ', '\t'];

/// The names of the tags in the order libass tries them. A tag is called what
/// its text starts with, whatever follows: `\fsize` is `\fs` with the value
/// `ize`.
const NAMES: [&str; 54] = [
    "xbord", "ybord", "xshad", "yshad", "fax", "fay", "iclip", "blur", "fscx", "fscy", "fsc",
    "fsp", "fs", "bord", "move", "frx", "fry", "frz", "fr", "fn", "alpha", "an", "a", "pos",
    "fade", "fad", "org", "t", "clip", "c", "1c", "2c", "3c", "4c", "1a", "2a", "3a", "4a", "r",
    "be", "b", "i", "kt", "kf", "K", "ko", "k", "shad", "s", "u", "pbo", "p", "q", "fe",
];

/// The tags that take no value outside of parentheses.
const ONLY_IN_PARENTHESES: [&str; 8] = ["iclip", "move", "pos", "fade", "fad", "org", "t", "clip"];

/// One tag of an override block.
#[derive(Debug, PartialEq)]
pub(super) struct Tag<'a> {
    pub(super) name: &'static str,
    /// The arguments that are not empty.
    pub(super) args: SmallVec<[&'a str; 8]>,
    /// Whether the last argument in parentheses holds tags, as in a `\t`.
    pub(super) holds_tags: bool,
}

impl<'a> Tag<'a> {
    /// The value of a tag that takes one.
    pub(super) fn value(&self) -> Option<&'a str> {
        self.args.first().copied()
    }

    fn push(&mut self, arg: &'a str) {
        let arg = arg.trim_end_matches(BLANKS);
        if !arg.is_empty() {
            self.args.push(arg);
        }
    }

    /// Read the arguments from after the opening parenthesis on, and return
    /// what comes after the closing one, which may be missing. An argument
    /// with a backslash in it is the last one, also when it has commas.
    fn read_args(&mut self, inside: &'a str) -> &'a str {
        let mut rest = inside;
        loop {
            rest = rest.trim_start_matches(BLANKS);
            let mut end = rest.find([',', '\\', ')']).unwrap_or(rest.len());
            let stop = rest[end..].chars().next();
            if stop == Some('\\') {
                self.holds_tags = true;
                end = rest.find(')').unwrap_or(rest.len());
            }
            self.push(&rest[..end]);
            rest = rest.get(end + 1..).unwrap_or_default();
            if stop != Some(',') {
                return rest;
            }
        }
    }
}

/// The tags of an override block. Text that belongs to none and tags with an
/// unknown name are left out.
pub(super) fn split_tags(block: &str) -> impl Iterator<Item = Tag<'_>> {
    let mut rest = block;
    core::iter::from_fn(move || loop {
        let (_, after) = rest.split_once('\\')?;
        let after = after.trim_start_matches(BLANKS);
        let (text, after) = after.split_at(after.find(['(', '\\']).unwrap_or(after.len()));
        rest = after;
        let name = NAMES.iter().copied().find(|name| text.starts_with(name));
        let mut tag = Tag {
            name: name.unwrap_or_default(),
            args: SmallVec::new(),
            holds_tags: false,
        };
        if let Some(inside) = rest.strip_prefix('(').filter(|_| !text.is_empty()) {
            rest = tag.read_args(inside);
        }
        if let Some(name) = name {
            if !ONLY_IN_PARENTHESES.contains(&name) {
                tag.push(&text[name.len()..]);
            }
            return Some(tag);
        }
    })
}

#[cfg(test)]
mod tests {
    use super::split_tags;

    fn split(block: &str) -> Vec<(&'static str, Vec<&str>, bool)> {
        split_tags(block)
            .map(|tag| (tag.name, tag.args.to_vec(), tag.holds_tags))
            .collect()
    }

    #[test]
    fn a_tag_is_the_first_name_its_text_starts_with() {
        assert_eq!(
            split(r"\fscx50\fsize\fnfoo\1c&HFF&\alfa\kf20\K3"),
            [
                ("fscx", vec!["50"], false),
                ("fs", vec!["ize"], false),
                ("fn", vec!["foo"], false),
                ("1c", vec!["&HFF&"], false),
                ("a", vec!["lfa"], false),
                ("kf", vec!["20"], false),
                ("K", vec!["3"], false),
            ]
        );
    }

    #[test]
    fn values_in_parentheses_come_first() {
        assert_eq!(split(r"\fs90( 30 )"), [("fs", vec!["30", "90"], false)]);
        assert_eq!(
            split(r"\pos9 (1, ,2 ,3"),
            [("pos", vec!["1", "2", "3"], false)]
        );
    }

    #[test]
    fn an_argument_with_tags_is_the_last_one() {
        assert_eq!(
            split(r"\t(1,2,\pos(3,4)\fs5)\b1"),
            [
                ("t", vec!["1", "2", r"\pos(3,4"], true),
                ("fs", vec!["5)"], false),
                ("b", vec!["1"], false),
            ]
        );
        assert_eq!(split(r"\t(\fs5,6"), [("t", vec![r"\fs5,6"], true)]);
    }

    #[test]
    fn text_without_a_known_name_is_left_out() {
        assert_eq!(
            split(r"foo\zoo(\b1)\ \(\i1)\\ u1x("),
            [("i", vec!["1)"], false), ("u", vec!["1x"], false)]
        );
    }
}
