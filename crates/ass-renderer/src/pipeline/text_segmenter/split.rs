//! Tag-block splitting and tag-name extraction

#[cfg(feature = "nostd")]
use alloc::vec::Vec;
#[cfg(not(feature = "nostd"))]
use std::vec::Vec;

/// Split an override block into its tags, without their backslashes.
///
/// As in libass, a tag's arguments run from its first `(` to the next `)`,
/// also when they hold tags themselves: in `\t(\clip(1,2,3,4)\fs20)` the
/// `\fs20` is a tag of its own. A tag without a `(` ends at a stray `)`, and
/// text that belongs to no tag is dropped.
pub(super) fn split_tags(block: &str) -> Vec<&str> {
    let mut tags = Vec::new();
    let mut rest = block;
    while let Some((_, after)) = rest.split_once('\\') {
        let name_end = after.find(['(', ')', '\\']).unwrap_or(after.len());
        let end = if after[name_end..].starts_with('(') {
            after.find(')').map_or(after.len(), |close| close + 1)
        } else {
            name_end
        };
        tags.push(&after[..end]);
        rest = &after[end..];
    }
    tags
}

/// Extract the tag name and its argument string from a single tag fragment.
pub(super) fn extract_tag_name_and_args(part: &str) -> (&str, &str) {
    // Extract tag name and arguments
    // Tag names can be alphabetic or start with a digit (like 1c, 3a, 4a)
    // Special handling for font name tag (fn) which can have letters immediately after
    if part.starts_with("fn") && part.len() > 2 {
        // Special case for \fn tag - everything after "fn" is the font name
        ("fn", &part[2..])
    } else if let Some(name) = part.strip_prefix('r') {
        // libass reads any tag starting with `r` as `\r`, with the rest of the
        // tag (`\rAlt`) naming the style to reset to.
        ("r", name)
    } else if part.starts_with(|c: char| c.is_ascii_digit()) {
        // Colour/alpha tags (\1c \2c \3c \4c \1a \2a \3a \4a) are a digit plus
        // exactly one letter, with the value following immediately. Take just
        // those two chars so a malformed value like `\1cH&H2A4F5D&` (a stray
        // letter before the `&H`, very common in real scripts — 6500+ times in
        // the benchmark) still resolves to `1c` rather than an unknown `1cH`;
        // parse_color / parse_alpha tolerate the leftover prefix.
        if part.len() >= 2 {
            (&part[..2], &part[2..])
        } else {
            (part, "")
        }
    } else if let Some(idx) = part.find(|c: char| !c.is_ascii_alphabetic()) {
        (&part[..idx], &part[idx..])
    } else {
        (part, "")
    }
}
