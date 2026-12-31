//! The names of the override tags.

/// Define [`TagName`] with the text of every name.
macro_rules! tag_names {
    ($($name:ident $text:literal,)*) => {
        /// The name of an override tag.
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub(super) enum TagName {
            $(#[doc = concat!("`\\", $text, "`")] $name,)*
        }

        impl TagName {
            /// The name as it is written, without the backslash.
            pub(super) const fn as_str(self) -> &'static str {
                match self {
                    $(Self::$name => $text,)*
                }
            }
        }
    };
}

tag_names! {
    A "a", Alpha "alpha", Alpha1 "1a", Alpha2 "2a", Alpha3 "3a", Alpha4 "4a", An "an",
    B "b", Be "be", Blur "blur", Bord "bord",
    C "c", Color1 "1c", Color2 "2c", Color3 "3c", Color4 "4c", Clip "clip",
    Fad "fad", Fade "fade", Fax "fax", Fay "fay", Fe "fe", Fn "fn",
    Fr "fr", Frx "frx", Fry "fry", Frz "frz",
    Fs "fs", Fsc "fsc", Fscx "fscx", Fscy "fscy", Fsp "fsp",
    I "i", Iclip "iclip",
    K "k", Kf "kf", Ko "ko", Kt "kt", UpperK "K",
    Move "move", Org "org",
    P "p", Pbo "pbo", Pos "pos",
    Q "q", R "r", S "s", Shad "shad", T "t", U "u",
    Xbord "xbord", Xshad "xshad", Ybord "ybord", Yshad "yshad",
}

impl TagName {
    /// The name that `text` starts with and what follows it. A tag is called what
    /// its text starts with, whatever follows: `\fsize` is `\fs` with the value
    /// `ize`. Of two names, libass tries the longer one first.
    pub(super) fn split(text: &str) -> Option<(Self, &str)> {
        let bytes = text.as_bytes();
        let second = bytes.get(1).copied().unwrap_or_default();
        let candidates: &[Self] = match (*bytes.first()?, second) {
            (b'1', _) => &[Self::Color1, Self::Alpha1],
            (b'2', _) => &[Self::Color2, Self::Alpha2],
            (b'3', _) => &[Self::Color3, Self::Alpha3],
            (b'4', _) => &[Self::Color4, Self::Alpha4],
            (b'K', _) => &[Self::UpperK],
            (b'a', _) => &[Self::Alpha, Self::An, Self::A],
            (b'b', _) => &[Self::Blur, Self::Bord, Self::Be, Self::B],
            (b'c', _) => &[Self::Clip, Self::C],
            (b'f', b'a') => &[Self::Fax, Self::Fay, Self::Fade, Self::Fad],
            (b'f', b'e') => &[Self::Fe],
            (b'f', b'n') => &[Self::Fn],
            (b'f', b'r') => &[Self::Frx, Self::Fry, Self::Frz, Self::Fr],
            (b'f', b's') => &[Self::Fscx, Self::Fscy, Self::Fsc, Self::Fsp, Self::Fs],
            (b'i', _) => &[Self::Iclip, Self::I],
            (b'k', _) => &[Self::Kt, Self::Kf, Self::Ko, Self::K],
            (b'm', _) => &[Self::Move],
            (b'o', _) => &[Self::Org],
            (b'p', _) => &[Self::Pos, Self::Pbo, Self::P],
            (b'q', _) => &[Self::Q],
            (b'r', _) => &[Self::R],
            (b's', _) => &[Self::Shad, Self::S],
            (b't', _) => &[Self::T],
            (b'u', _) => &[Self::U],
            (b'x', _) => &[Self::Xbord, Self::Xshad],
            (b'y', _) => &[Self::Ybord, Self::Yshad],
            _ => &[],
        };
        candidates
            .iter()
            .find_map(|name| Some((*name, text.strip_prefix(name.as_str())?)))
    }

    /// Whether a value of the tag counts only in parentheses.
    pub(super) const fn needs_parentheses(self) -> bool {
        matches!(
            self,
            Self::Clip
                | Self::Fad
                | Self::Fade
                | Self::Iclip
                | Self::Move
                | Self::Org
                | Self::Pos
                | Self::T
        )
    }
}

#[cfg(test)]
mod tests {
    use super::TagName;

    /// The names in the order libass tries them.
    const NAMES: [&str; 54] = [
        "xbord", "ybord", "xshad", "yshad", "fax", "fay", "iclip", "blur", "fscx", "fscy", "fsc",
        "fsp", "fs", "bord", "move", "frx", "fry", "frz", "fr", "fn", "alpha", "an", "a", "pos",
        "fade", "fad", "org", "t", "clip", "c", "1c", "2c", "3c", "4c", "1a", "2a", "3a", "4a",
        "r", "be", "b", "i", "kt", "kf", "K", "ko", "k", "shad", "s", "u", "pbo", "p", "q", "fe",
    ];

    /// Compare with all names for every text of up to three of these letters, and
    /// for every name with something after it.
    #[test]
    fn a_name_is_the_first_one_that_libass_tries() {
        const LETTERS: &str = "1234Kabcdefhiklmnopqrstuxyz(&é ";
        let mut texts = vec![String::new()];
        for name in NAMES {
            texts.extend(["", "5", "x", "("].map(|end| format!("{name}{end}")));
        }
        for first in LETTERS.chars() {
            texts.push(first.into());
            for second in LETTERS.chars() {
                texts.push([first, second].iter().collect());
                texts.extend(
                    LETTERS
                        .chars()
                        .map(|third| [first, second, third].iter().collect()),
                );
            }
        }
        for text in texts {
            let name = NAMES.iter().find(|name| text.starts_with(*name));
            let expected = name.map(|name| (*name, &text[name.len()..]));
            let found = TagName::split(&text).map(|(name, rest)| (name.as_str(), rest));
            assert_eq!(found, expected, "{text}");
        }
    }
}
