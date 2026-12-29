//! `\an` and `\a`, read as libass reads them: `\an` takes a numpad value
//! 1-9, `\a` an SSA alignment number 1-11, where `\a4` and `\a8`, which
//! have no horizontal part, act as `\a5`. Other values set nothing.

use crate::layout::convert_ssa_alignment;
use crate::utils::c_atoi;

/// The numpad alignment an `\an` (`name` "an") or `\a` tag with `args`
/// sets, if any.
#[must_use]
pub fn parse_alignment_tag(name: &str, args: &str) -> Option<u8> {
    let value = u8::try_from(c_atoi(args)).ok()?;
    match name {
        "an" => (1..=9).contains(&value).then_some(value),
        "a" if (1..=11).contains(&value) => {
            let value = if value & 3 == 0 { 5 } else { value };
            Some(convert_ssa_alignment(value))
        }
        _ => None,
    }
}
