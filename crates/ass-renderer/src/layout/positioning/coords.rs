/// Handle PlayResX/PlayResY coordinate scaling
pub fn scale_coordinates(
    x: f32,
    y: f32,
    play_res_x: f32,
    play_res_y: f32,
    screen_width: f32,
    screen_height: f32,
) -> (f32, f32) {
    let scale_x = screen_width / play_res_x;
    let scale_y = screen_height / play_res_y;
    (x * scale_x, y * scale_y)
}

/// Convert an SSA alignment number to its ASS numpad value, as libass reads
/// it: the low two bits pick left, centre or right, and 4 adds top and 8
/// middle (so 1-3 bottom, 5-7 top, 9-11 middle). A number without a
/// horizontal part is read as centred.
#[must_use]
pub fn convert_ssa_alignment(ssa_align: u8) -> u8 {
    let horizontal = match ssa_align & 3 {
        0 => 2,
        h => h,
    };
    let row = match ssa_align & 12 {
        4 => 6,
        8 => 3,
        _ => 0,
    };
    horizontal + row
}

#[cfg(test)]
mod tests {
    use super::convert_ssa_alignment;

    #[test]
    fn ssa_numbers_map_to_the_numpad() {
        let numpad: Vec<u8> = [1, 2, 3, 5, 6, 7, 9, 10, 11]
            .into_iter()
            .map(convert_ssa_alignment)
            .collect();
        assert_eq!(numpad, [1, 2, 3, 7, 8, 9, 4, 5, 6]);
    }
}
