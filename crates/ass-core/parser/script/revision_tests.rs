//! Tests that every change of a script gives it another revision.

use super::*;
use crate::parser::ast::{Event, Section, Style};
#[cfg(not(feature = "std"))]
use alloc::vec;

const SOURCE: &str = "[Script Info]\nTitle: Test\n\n[V4+ Styles]\nFormat: Name, Fontname\nStyle: Default,Arial\n\n[Events]\nFormat: Start, End, Text\nDialogue: 0:00:00.00,0:00:05.00,Hello\n";

fn update(new_line: &str) -> UpdateOperation<'_> {
    UpdateOperation {
        offset: SOURCE.find("Dialogue").unwrap(),
        new_line,
        line_number: 10,
    }
}

#[test]
fn every_change_gives_another_revision() {
    const LINE: &str = "Dialogue: 0:00:00.00,0:00:05.00,Changed";
    let styles = || StyleBatch {
        styles: vec![Style::default()],
    };
    let events = || EventBatch {
        events: vec![Event::default()],
    };
    let changes: [&dyn Fn(&mut Script); 11] = [
        &|script| {
            script.add_section(Section::Styles(vec![]));
        },
        &|script| drop(script.remove_section(0)),
        &|script| {
            script.add_style(Style::default());
        },
        &|script| {
            script.add_event(Event::default());
        },
        &|script| drop(script.batch_add_styles(styles())),
        &|script| drop(script.batch_add_events(events())),
        &|script| script.set_styles_format(vec!["Name"]),
        &|script| script.set_events_format(vec!["Text"]),
        &|script| {
            let update = update(LINE);
            let old = script.update_line_at_offset(update.offset, LINE, update.line_number);
            assert!(old.is_ok());
        },
        &|script| {
            let result = script.batch_update_lines(vec![update(LINE)]);
            assert_eq!(result.updated.len(), 1);
        },
        &|script| {
            let result = script.atomic_batch_update(vec![], Some(styles()), Some(events()));
            assert!(result.is_ok());
        },
    ];
    for (number, change) in changes.iter().enumerate() {
        let original = Script::parse(SOURCE).unwrap();
        let mut script = original.clone();
        assert_eq!(script.revision(), original.revision());
        change(&mut script);
        assert_ne!(script.revision(), original.revision(), "change {number}");
        assert_ne!(script, original, "change {number}");
    }
}

#[test]
fn a_revision_is_not_compared() {
    let [first, second] = [SOURCE; 2].map(|source| Script::parse(source).unwrap());
    assert_ne!(first.revision(), second.revision());
    assert_eq!(first, second);
}

/// Two copies with the same event added are two scripts.
#[test]
fn changed_copies_have_revisions_of_their_own() {
    let script = Script::parse(SOURCE).unwrap();
    let changed = || {
        let mut copy = script.clone();
        copy.add_event(Event::default());
        copy.revision()
    };
    assert_ne!(changed(), changed());
}
