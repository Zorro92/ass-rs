//! Which events change while they are shown.

use ass_core::parser::Event;

use super::transition::is_transition_effect;

/// How the names of the tags start that change with time: `\t`, `\move`,
/// `\fad` and `\fade`, and those of karaoke.
const TIMED_TAGS: [&str; 5] = ["t", "move", "fad", "k", "K"];

/// Whether an event looks different from one moment to the next: it has a tag
/// that changes with time, or a `Banner` or `Scroll` effect. There can be
/// spaces between a backslash and the name of the tag.
pub(crate) fn is_animated(event: &Event) -> bool {
    let is_timed = |tag: &str| {
        let tag = tag.trim_start();
        TIMED_TAGS.iter().any(|name| tag.starts_with(name))
    };
    event.text.split('\\').skip(1).any(is_timed) || is_transition_effect(event.effect)
}

#[cfg(test)]
mod tests {
    use ass_core::parser::Event;

    use super::is_animated;

    fn event<'a>(text: &'a str, effect: &'a str) -> Event<'a> {
        Event {
            text,
            effect,
            ..Event::default()
        }
    }

    #[test]
    fn tags_that_change_with_time_are_found() {
        for text in [
            r"{\t(\fs20)}a",
            r"{\bord2\move(0,0,9,9)}a",
            r"{\fad(9,9)}a",
            r"{\kf20}a",
            r"{\K20}a",
            r"{\ move(0,0,9,9)}a",
        ] {
            assert!(is_animated(&event(text, "")), "{text}");
        }
        assert!(is_animated(&event("a", "Banner;10")));
    }

    #[test]
    fn still_events_are_not_animated() {
        for text in ["move", r"{\pos(9,9)\bord2}tk", r"a\Nk", ""] {
            assert!(!is_animated(&event(text, "")), "{text}");
        }
        assert!(!is_animated(&event("a", "Karaoke")));
    }
}
