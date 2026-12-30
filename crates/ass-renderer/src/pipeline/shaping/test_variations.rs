//! Tables that say how the glyphs of fonts built for tests vary along the one
//! axis that they have.

use super::test_font::Table;

/// Changes that apply from the first to the last of these places, and in full
/// at the one between them.
pub(super) type Region = [f32; 3];

/// Changes of a glyph: the first points of it, as many as there are here, move
/// by `(x, y)` where they apply in full.
pub(super) type Move = (Region, u8, (i16, i16));

fn words(words: &[i16]) -> Vec<u8> {
    words.iter().flat_map(|word| word.to_be_bytes()).collect()
}

/// A place in 16384ths.
fn place(at: f32) -> i16 {
    (at * 16_384.0).round() as i16
}

/// A table that puts the first place of each pair at the second one.
pub(super) fn avar(map: &[(f32, f32)]) -> Table {
    let mut table = words(&[1, 0, 0, 1, map.len() as i16]);
    table.extend(
        map.iter()
            .flat_map(|&(from, to)| words(&[place(from), place(to)])),
    );
    (*b"avar", table)
}

/// A table with the changes of each glyph. Those that apply from 0 to their
/// peak use the peak that all glyphs share, which is 1.
pub(super) fn gvar(glyphs: &[&[Move]]) -> Table {
    let (mut offsets, mut data) = (vec![0_u32], Vec::new());
    for moves in glyphs {
        if !moves.is_empty() {
            data.extend(glyph_changes(moves));
        }
        offsets.push(data.len() as u32);
    }
    let shared = 20 + 4 * offsets.len() as u32;
    let mut table = words(&[1, 0, 1, 1]);
    table.extend(shared.to_be_bytes());
    table.extend(words(&[glyphs.len() as i16, 1]));
    table.extend((shared + 2).to_be_bytes());
    table.extend(offsets.iter().flat_map(|at| at.to_be_bytes()));
    table.extend(words(&[place(1.0)]));
    table.extend(data);
    (*b"gvar", table)
}

fn glyph_changes(moves: &[Move]) -> Vec<u8> {
    let (mut headers, mut data) = (Vec::new(), Vec::new());
    for &(region, points, (x, y)) in moves {
        let start = data.len();
        data.extend([points, points - 1, 0]);
        data.extend((1..points).map(|_| 1));
        for by in [x, y] {
            data.push(0x40 | (points - 1));
            data.extend((0..points).flat_map(|_| by.to_be_bytes()));
        }
        headers.extend(((data.len() - start) as u16).to_be_bytes());
        if region == [0.0, 1.0, 1.0] {
            headers.extend(0x2000_u16.to_be_bytes());
        } else {
            let [from, peak, to] = region.map(place);
            headers.extend(0xE000_u16.to_be_bytes());
            headers.extend(words(&[peak, from, to]));
        }
    }
    let mut changes = words(&[moves.len() as i16, 4 + headers.len() as i16]);
    changes.extend(headers);
    changes.extend(data);
    changes
}

/// Changes that apply in one `region`, with one for each glyph.
fn store(region: Region, changes: &[i16]) -> Vec<u8> {
    let [from, peak, to] = region.map(place);
    let mut store = words(&[1, 0, 12, 1, 0, 22]);
    store.extend(words(&[1, 1, from, peak, to]));
    let count = changes.len() as i16;
    store.extend(words(&[count, i16::from(count > 0), 1, 0]));
    store.extend(words(changes));
    store
}

/// A table with how much wider each glyph gets where the `changes` apply.
pub(super) fn hvar(region: Region, changes: &[i16]) -> Table {
    let mut table = words(&[1, 0, 0, 20, 0, 0, 0, 0, 0, 0]);
    table.extend(store(region, changes));
    (*b"HVAR", table)
}

/// A table with how much what each tag stands for changes where the changes
/// apply. The tags have to be sorted.
pub(super) fn mvar(region: Region, changes: &[([u8; 4], i16)]) -> Table {
    let count = changes.len() as i16;
    let mut table = words(&[1, 0, 0, 8, count, 12 + 8 * count]);
    for (index, (tag, _)) in changes.iter().enumerate() {
        table.extend(tag);
        table.extend(words(&[0, index as i16]));
    }
    let changes: Vec<_> = changes.iter().map(|(_, change)| *change).collect();
    table.extend(store(region, &changes));
    (*b"MVAR", table)
}

/// Tables with the `heights` of the glyphs and how much higher each gets where
/// the `changes` apply.
pub(super) fn vertical(heights: &[i16], region: Region, changes: &[i16]) -> [Table; 3] {
    let mut header = vec![0; 36];
    header[1] = 1;
    header[35] = heights.len() as u8;
    let own = heights.iter().flat_map(|&height| words(&[height, 0]));
    let mut table = words(&[1, 0, 0, 24, 0, 0, 0, 0, 0, 0, 0, 0]);
    table.extend(store(region, changes));
    [
        (*b"vhea", header),
        (*b"vmtx", own.collect()),
        (*b"VVAR", table),
    ]
}

/// A table for one glyph, which is drawn by this `charstring`. Its changes
/// apply in this `region`.
pub(super) fn cff2(charstring: &[u8], region: Region) -> Table {
    let index = |item: &[u8]| {
        let end = item.len() as u8 + 1;
        [&[0, 0, 0, 1, 1, 1, end], item].concat()
    };
    let at = |offset: usize| [&[29][..], &(offset as u32).to_be_bytes()].concat();
    let store = store(region, &[]);
    let charstrings = index(charstring);
    let start = 5 + 19 + 4;
    let fonts = start + charstrings.len();
    let private = [at(0), at(start), vec![18]].concat();
    let fonts_index = index(&private);
    let store_at = fonts + fonts_index.len();
    let top = [
        at(start),
        vec![17],
        at(fonts),
        vec![12, 36],
        at(store_at),
        vec![24],
    ]
    .concat();
    let mut table = vec![2, 0, 5, 0, top.len() as u8];
    table.extend(top);
    table.extend([0; 4]);
    table.extend(charstrings);
    table.extend(fonts_index);
    table.extend((store.len() as u16).to_be_bytes());
    table.extend(store);
    (*b"CFF2", table)
}
