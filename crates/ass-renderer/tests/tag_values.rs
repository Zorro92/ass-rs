//! The values of override tags, read as libass reads them
//! (`ass_parse_tags`): numbers like C reads them, a tag without a value goes
//! back to the style, and tags apply in the order of the text, those in a
//! `\t` too.
#![cfg(all(feature = "software-backend", feature = "analysis-integration"))]

use ass_core::parser::Script;
use ass_renderer::backends::BackendType;
use ass_renderer::renderer::{RenderContext, Renderer};

/// Render `text` five seconds into an event of ten, in a style whose values
/// all differ from their defaults: 60 px bold underlined Arial, stretched to
/// 120 % by 90 %, 3 px apart, turned by 10 degrees, with a border of 4 px and
/// a shadow of 6 px.
fn render(text: &str) -> Vec<u8> {
    let script = format!(
        "[Script Info]\nScriptType: v4.00+\nPlayResX: 640\nPlayResY: 360\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Arial,60,&H20FFFFFF,&H40FF00FF,&H60804020,&H80206080,-1,0,-1,0,120,90,3,10,1,4,6,5,10,10,10,1\nStyle: Alt,Arial,40,&H00FFFF00,&H40FF00FF,&H00804020,&H80206080,0,-1,0,-1,100,100,0,0,1,2,1,5,10,10,10,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:00.00,0:00:10.00,Default,,0,0,0,,{text}\n"
    );
    let script = Script::parse(&script).expect("parse");
    let context = RenderContext::new(640, 360);
    let mut renderer = Renderer::new(BackendType::Software, context).expect("renderer");
    let frame = renderer.render_frame(&script, 500).expect("render");
    frame.data().to_vec()
}

/// The block `{tags}` before a word looks like the block `{meaning}`.
#[track_caller]
fn assert_same(tags: &str, meaning: &str) {
    let text = |tags: &str| format!("{{{tags}}}Tags");
    assert!(
        render(&text(tags)) == render(&text(meaning)),
        "{tags} is not {meaning}"
    );
}

#[track_caller]
fn assert_differs(tags: &str, other: &str) {
    let text = |tags: &str| format!("{{{tags}}}Tags");
    assert!(
        render(&text(tags)) != render(&text(other)),
        "{tags} is the same as {other}"
    );
}

#[test]
fn a_tag_without_a_value_goes_back_to_the_style() {
    for (set, reset) in [
        (r"\fs90", r"\fs"),
        (r"\fscx50", r"\fscx"),
        (r"\fscy50", r"\fscy"),
        (r"\fscx50\fscy50", r"\fsc"),
        (r"\fsp9", r"\fsp"),
        (r"\frz60", r"\frz"),
        (r"\frz60", r"\fr"),
        (r"\frx60", r"\frx"),
        (r"\fry60", r"\fry"),
        (r"\fax0.5", r"\fax"),
        (r"\fay0.5", r"\fay"),
        (r"\b0", r"\b"),
        (r"\i1", r"\i"),
        (r"\u0", r"\u"),
        (r"\s1", r"\s"),
        (r"\bord9", r"\bord"),
        (r"\xbord9", r"\xbord"),
        (r"\ybord9", r"\ybord"),
        (r"\shad9", r"\shad"),
        (r"\xshad9", r"\xshad"),
        (r"\yshad9", r"\yshad"),
        (r"\blur3", r"\blur"),
        (r"\be3", r"\be"),
        (r"\c&H0000FF&", r"\c"),
        (r"\1c&H0000FF&", r"\1c"),
        (r"\3c&H0000FF&", r"\3c"),
        (r"\4c&H0000FF&", r"\4c"),
        (r"\1a&H90&", r"\1a"),
        (r"\3a&H90&", r"\3a"),
        (r"\4a&H00&", r"\4a"),
        (r"\alpha&H90&", r"\alpha"),
        (r"\fnLiberation Serif", r"\fn"),
        (r"\fnLiberation Serif", r"\fn0"),
    ] {
        assert_differs(set, "");
        assert_same(&format!("{set}{reset}"), "");
    }
}

#[test]
fn a_reset_goes_back_to_the_named_style() {
    assert_same(r"\rAlt\fs90\fs", r"\rAlt");
    assert_same(r"\rAlt\b1\i0\s0\b\i\s", r"\rAlt");
    assert_same(r"\rAlt\c&HFF&\bord9\c\bord", r"\rAlt");
    assert_same(r"\rAlt\t(0,10000,\fs80)", r"\rAlt\fs60");
}

#[test]
fn numbers_end_where_they_stop_making_sense() {
    assert_same(r"\fs30x", r"\fs30");
    assert_same(r"\fs30 40", r"\fs30");
    assert_same(r"\frz2.5e1deg", r"\frz25");
    assert_same(r"\bord", r"\bord4");
    assert_same(r"\bordx", r"\bord0");
    assert_same(r"\fscx-50", r"\fscx0");
}

#[test]
fn values_can_stand_in_parentheses() {
    assert_same(r"\fs(30)", r"\fs30");
    assert_same(r"\frz( 40 )", r"\frz40");
    assert_same(r"\fs90(30)", r"\fs30");
    assert_same(r"\ fs30", r"\fs30");
    assert_same(r"\pos (100,100)", r"\pos(100,100)");
    assert_same(r"\pos(100,,100)", r"\pos(100,100)");
}

/// A signed size is relative, in tenths of the current one; a size that is
/// not above 0 stands for the style's.
#[test]
fn font_sizes_can_be_relative() {
    assert_same(r"\fs+5", r"\fs90");
    assert_same(r"\fs-5", r"\fs30");
    assert_same(r"\fs40\fs+5", r"\fs60");
    assert_same(r"\fs40\fs-10", "");
    assert_same(r"\fs40\fs0", "");
    assert_same(r"\t(\fs+10)", r"\fs90");
}

#[test]
fn flags_are_zero_or_one() {
    assert_same(r"\b0\b5", "");
    assert_same(r"\i1\i2", "");
    assert_same(r"\u0\u-1", "");
    assert_same(r"\s1\s7", "");
    assert_same(r"\i1x", r"\i1");
}

/// Arial comes in 400 and 700. The regular face is closer to 600, but gets
/// emboldened.
#[test]
fn a_weight_picks_the_closest_face() {
    for light in [r"\b100", r"\b300", r"\b400", r"\b500"] {
        assert_same(light, r"\b0");
    }
    for bold in [r"\b700", r"\b900", r"\b99999"] {
        assert_same(&format!(r"\b0{bold}"), r"\b1");
    }
    assert_differs(r"\b600", r"\b0");
    assert_differs(r"\b600", r"\b1");
}

/// A colour or alpha that is no number is 0.
#[test]
fn colours_that_are_no_numbers_are_zero() {
    assert_same(r"\c&Hxyz&", r"\c&H000000&");
    assert_same(r"\1a&Hxyz&", r"\1a&H00&");
    assert_same(r"\alphax", r"\alpha&H00&");
}

/// `\bord` and `\shad` set both axes, also after a tag for one of them.
#[test]
fn a_border_for_both_axes_replaces_one_for_an_axis() {
    assert_same(r"\xbord9\bord2", r"\bord2");
    assert_same(r"\ybord9\bord", "");
    assert_same(r"\xshad-9\yshad9\shad2", r"\shad2");
    assert_same(r"\shad-3", r"\shad0");
}

#[test]
fn blurs_have_limits() {
    assert_same(r"\blur-3", r"\blur0");
    assert_same(r"\blur500", r"\blur100");
    assert_same(r"\be-3", r"\be0");
}

#[test]
fn a_transform_moves_each_axis_of_border_and_shadow() {
    assert_same(r"\t(\xbord8)", r"\xbord6");
    assert_same(r"\t(\ybord8)", r"\ybord6");
    assert_same(r"\t(\xshad-8)", r"\xshad-1");
    assert_same(r"\t(\yshad8)", r"\yshad7");
    assert_same(r"\xbord0\t(\bord8)", r"\xbord4\ybord6");
}

/// The tags of a `\t` apply where it stands, so a tag after it replaces what
/// it did.
#[test]
fn tags_after_a_transform_replace_its_values() {
    assert_same(r"\t(\fs90)\fs30", r"\fs30");
    assert_same(r"\t(\frz90)\frz0\t(\frz40)", r"\frz20");
    assert_same(r"\t(\c&H0000FF&)\c&H00FF00&", r"\c&H00FF00&");
}

/// Tags that set no amount apply at once inside a `\t`.
#[test]
fn a_transform_applies_other_tags_at_once() {
    assert_same(r"\t(9000,9500,\i1)", r"\i1");
    assert_same(
        r"\t(9000,9500,\b0\fnLiberation Serif)",
        r"\b0\fnLiberation Serif",
    );
    assert_same(r"\t(9000,9500,\an7)", r"\an7");
    assert_same(r"\fs30\t(9000,9500,\fs)", "");
    assert_same(r"\fs30\t(9000,9500,\r)", "");
    assert_same(r"\t(9000,9500,\pos(100,100))", r"\pos(100,100)\t(\frz)");
}

/// A `\t` in a `\t` has its own times, which also hold for what follows it.
#[test]
fn a_transform_in_a_transform_has_its_own_times() {
    assert_same(r"\frz0\t(0,1000,\t(0,10000,\frz40)", r"\frz20");
    assert_same(r"\frz0\t(0,1000,\t\frz40)", r"\frz20");
}

#[test]
fn places_need_the_right_number_of_values() {
    assert_same(r"\pos(100)\pos(200,100)", r"\pos(200,100)");
    assert_same(r"\pos(1,2,3)\pos(200,100)", r"\pos(200,100)");
    assert_same(r"\pos(200x,100y)", r"\pos(200,100)");
    assert_same(r"\org(1)\org(100,100)", r"\org(100,100)");
    assert_same(r"\move(1,2,3,4,5)", "");
}

#[test]
fn a_movement_can_run_backwards_in_time() {
    let halfway = r"\pos(200,100)";
    assert_same(r"\move(100,100,300,100)", halfway);
    assert_same(r"\move(100,100,300,100,6000,4000)", halfway);
    assert_same(r"\move(100,100,300,100,-5000,15000)", halfway);
    assert_same(r"\move(100,100,300,100,0,-10)", halfway);
}

#[test]
fn a_fade_is_exact_to_the_millisecond() {
    assert_same(r"\fade(0,255,0,0,1,2,3)", "");
    assert_same(r"\fad(9961,0)", r"\fade(127,127,127,0,0,0,0)");
    assert_same(r"\fad(9960,0)", r"\fade(126,126,126,0,0,0,0)");
    assert_same(r"\fad(100)", "");
}

/// `\pbo` moves a drawing down.
#[test]
fn a_drawing_can_be_moved_off_the_baseline() {
    let square =
        |tags: &str| format!(r"{{\pos(100,200)\an7\frz0\p1{tags}}}m 0 0 l 50 0 50 50 0 50");
    let beside = |tags: &str| render(&format!("{}{{\\p0}}H", square(tags)));
    assert!(beside(r"\pbo20") != beside(""));
    assert!(beside(r"\pbo20\pbo0") == beside(""));
    assert!(render(&square(r"\p0\p1x")) == render(&square("")));
}

#[test]
fn an_invalid_wrap_style_is_the_scripts() {
    let words = "word word word word word word word word word word";
    let wrapped = |tags: &str| render(&format!("{{{tags}}}{words}"));
    assert!(wrapped(r"\q2") != wrapped(""));
    assert!(wrapped(r"\q2\q9") == wrapped(""));
    assert!(wrapped(r"\q2\q") == wrapped(""));
    assert!(wrapped(r"\q2x") == wrapped(r"\q2"));
}
