//! Minimal TrueType fonts built in memory for unit tests of character maps,
//! names and simple layout.

/// A character map: platform id, encoding id, and `(code, glyph)` pairs.
pub(super) type Cmap<'a> = (u16, u16, &'a [(u16, u16)]);
/// A name record: platform id, encoding id, name id and raw bytes.
pub(super) type Name<'a> = (u16, u16, u16, &'a [u8]);

/// Build a font with `glyphs` empty glyphs whose advances are 100, 200, …,
/// and the given format-4 character maps and name records.
pub(super) fn build(glyphs: u16, cmaps: &[Cmap<'_>], names: &[Name<'_>]) -> Vec<u8> {
    build_with_charset(glyphs, cmaps, names, None)
}

/// Like [`build`], with an OS/2 table whose `fsSelection` high byte is
/// `charset` when one is given.
pub(super) fn build_with_charset(
    glyphs: u16,
    cmaps: &[Cmap<'_>],
    names: &[Name<'_>],
    charset: Option<u8>,
) -> Vec<u8> {
    build_with_boxes(glyphs, cmaps, names, charset, &[])
}

/// A font with an `OS/2` table that has this weight class and `fsSelection`.
pub(super) fn build_with_style(names: &[Name<'_>], weight: u16, selection: u16) -> Vec<u8> {
    let mut tables = tables(2, &[], names, Some(0), &[]);
    let os2 = &mut tables[0].1;
    os2[4..6].copy_from_slice(&weight.to_be_bytes());
    os2[62..64].copy_from_slice(&selection.to_be_bytes());
    assemble(&tables)
}

/// Like [`build_with_charset`], where glyph `i` is a rectangle with corners
/// `boxes[i]` (`x_min, y_min, x_max, y_max`) when that box is not empty.
pub(super) fn build_with_boxes(
    glyphs: u16,
    cmaps: &[Cmap<'_>],
    names: &[Name<'_>],
    charset: Option<u8>,
    boxes: &[[i16; 4]],
) -> Vec<u8> {
    assemble(&tables(glyphs, cmaps, names, charset, boxes))
}

/// A font whose glyph 1 has one contour with these points `(x, y)`, which are
/// on the curve or control points.
pub(super) fn build_with_points(points: &[(i16, i16, bool)]) -> Vec<u8> {
    let header = [1, 0, 0, 1000, 1000, points.len() as i16 - 1, 0];
    let mut glyf: Vec<u8> = header.iter().flat_map(|word| word.to_be_bytes()).collect();
    glyf.extend(points.iter().map(|(_, _, on)| u8::from(*on)));
    let (columns, rows): (Vec<_>, Vec<_>) = points.iter().map(|&(x, y, _)| (x, y)).unzip();
    for places in [columns, rows] {
        let before = core::iter::once(&0).chain(&places);
        let steps = places.iter().zip(before);
        glyf.extend(steps.flat_map(|(to, from)| (to - from).to_be_bytes()));
    }
    glyf.resize(glyf.len().next_multiple_of(2), 0);
    let end = (glyf.len() / 2) as u16;
    let mut tables = tables(2, &[], &[], None, &[]);
    for (tag, table) in &mut tables {
        match &*tag {
            b"glyf" => table.clone_from(&glyf),
            b"loca" => *table = [0, 0, end].iter().flat_map(|at| at.to_be_bytes()).collect(),
            _ => {}
        }
    }
    assemble(&tables)
}

/// A font without glyphs, whose table for their outlines is a `CFF2` one.
pub(super) fn build_with_cff2(names: &[Name<'_>]) -> Vec<u8> {
    let mut tables = tables(1, &[], names, None, &[]);
    tables.retain(|(tag, _)| !matches!(tag, b"glyf" | b"loca"));
    let mut cff2 = vec![2, 0, 5, 0, 2, 139 + 11, 17];
    cff2.resize(15, 0);
    tables.insert(0, (*b"CFF2", cff2));
    assemble(&tables)
}

/// A variable font with one empty glyph, whose axis and `styles` are those of
/// its [`fvar`] table.
pub(super) fn build_variable(
    names: &[Name<'_>],
    axis: ([u8; 4], [i16; 3]),
    styles: &[(u16, i16)],
) -> Vec<u8> {
    with_tables(&build(1, &[], names), &[(*b"fvar", fvar(axis, styles))])
}

/// A table with one axis, which has a tag and a least, default and greatest
/// value. The `styles` are the ids of their names and their places on it.
pub(super) fn fvar((tag, values): ([u8; 4], [i16; 3]), styles: &[(u16, i16)]) -> Vec<u8> {
    let mut fvar: Vec<u8> = [1, 0, 16, 2, 1, 20, styles.len() as u16, 8]
        .iter()
        .flat_map(|word| word.to_be_bytes())
        .collect();
    fvar.extend(tag);
    for value in values {
        fvar.extend(value.to_be_bytes());
        fvar.extend([0; 2]);
    }
    fvar.extend([0; 4]);
    for (name, value) in styles {
        fvar.extend([name.to_be_bytes(), [0; 2], value.to_be_bytes(), [0; 2]].concat());
    }
    fvar
}

/// `font` with these tables added, or in place of those that it has.
pub(super) fn with_tables(font: &[u8], added: &[Table]) -> Vec<u8> {
    let count = usize::from(font[5]);
    let mut tables = added.to_vec();
    for record in font[12..].chunks_exact(16).take(count) {
        let [start, length] = [8, 12].map(|at| {
            let word = record[at..at + 4].try_into().expect("word");
            u32::from_be_bytes(word) as usize
        });
        let tag = record[..4].try_into().expect("tag");
        if added.iter().all(|(other, _)| *other != tag) {
            tables.push((tag, font[start..start + length].to_vec()));
        }
    }
    tables.sort_unstable_by_key(|(tag, _)| *tag);
    assemble(&tables)
}

/// Make the glyph of `font` that is a box from (0, 0) to (7, 7) consist of
/// glyph 0, with these `flags` for the part.
pub(super) fn make_composite(font: &mut [u8], flags: i16) {
    let words = |words: &[i16]| -> Vec<u8> { words.iter().flat_map(|w| w.to_be_bytes()).collect() };
    let glyph = words(&[1, 0, 0, 7, 7, 3, 0]);
    let place = font.windows(glyph.len()).position(|bytes| bytes == glyph);
    let place = place.expect("glyph");
    let composite = words(&[-1, 0, 0, 7, 7, 3 | flags, 0, 0, 0]);
    font[place..place + composite.len()].copy_from_slice(&composite);
}

/// A font with two glyphs besides the empty one, whose `map` leads to the
/// first of them. For the language system `language` its `locl` feature draws
/// the second one instead.
pub(super) fn build_with_language_forms(
    map: &[(u16, u16)],
    names: &[Name<'_>],
    language: [u8; 4],
) -> Vec<u8> {
    let words = |words: &[u16]| -> Vec<u8> { words.iter().flat_map(|w| w.to_be_bytes()).collect() };
    let gsub = [
        words(&[1, 0, 10, 36, 50]),
        words(&[1]),
        b"DFLT".to_vec(),
        words(&[8, 0, 1]),
        language.to_vec(),
        words(&[10, 0, 0xFFFF, 1, 0]),
        words(&[1]),
        b"locl".to_vec(),
        words(&[8, 0, 1, 0]),
        words(&[1, 4, 1, 0, 1, 8]),
        words(&[2, 8, 1, 2]),
        words(&[1, 1, 1]),
    ];
    let mut tables = tables(3, &[(3, 1, map)], names, None, &[]);
    tables.push((*b"GSUB", gsub.concat()));
    tables.sort_unstable_by_key(|(tag, _)| *tag);
    assemble(&tables)
}

/// A font with one glyph more than its `forms`, besides the empty one. Each form
/// is the tag of a feature, a glyph, and the glyph drawn for it.
pub(super) fn build_with_forms(
    map: &[(u16, u16)],
    names: &[Name<'_>],
    forms: &[([u8; 4], u16, u16)],
) -> Vec<u8> {
    let words = |words: &[u16]| -> Vec<u8> { words.iter().flat_map(|w| w.to_be_bytes()).collect() };
    let count = forms.len() as u16;
    let scripts = 18 + 2 * count;
    let features = 2 + 12 * count;
    let mut gsub = words(&[1, 0, 10, 10 + scripts, 10 + scripts + features, 1]);
    gsub.extend(b"DFLT");
    gsub.extend(words(&[8, 4, 0, 0, 0xFFFF, count]));
    gsub.extend(words(&(0..count).collect::<Vec<_>>()));
    gsub.extend(words(&[count]));
    for (at, (tag, ..)) in (0..).zip(forms) {
        gsub.extend(tag);
        gsub.extend(words(&[2 + 6 * count + 6 * at]));
    }
    gsub.extend((0..count).flat_map(|at| words(&[0, 1, at])));
    gsub.extend(words(&[count]));
    gsub.extend((0..count).flat_map(|at| words(&[2 + 2 * count + 22 * at])));
    for (_, from, to) in forms {
        gsub.extend(words(&[1, 0, 1, 8, 2, 8, 1, *to, 1, 1, *from]));
    }
    let mut tables = tables(count + 2, &[(3, 1, map)], names, None, &[]);
    tables.push((*b"GSUB", gsub));
    tables.sort_unstable_by_key(|(tag, _)| *tag);
    assemble(&tables)
}

/// Give `font` this ascender instead of 800.
pub(super) fn set_ascender(font: &mut [u8], ascender: i16) {
    let is_record = |bytes: &[u8]| bytes == b"hhea";
    let record = font.windows(4).position(is_record).expect("hhea");
    let offset = font[record + 8..record + 12].try_into().expect("offset");
    let at = u32::from_be_bytes(offset) as usize + 4;
    font[at..at + 2].copy_from_slice(&ascender.to_be_bytes());
}

/// A table of a font: its tag and its contents.
pub(super) type Table = ([u8; 4], Vec<u8>);

fn tables(
    glyphs: u16,
    cmaps: &[Cmap<'_>],
    names: &[Name<'_>],
    charset: Option<u8>,
    boxes: &[[i16; 4]],
) -> Vec<Table> {
    let mut head = vec![0u8; 54];
    head[..4].copy_from_slice(&[0, 1, 0, 0]);
    head[12..16].copy_from_slice(&0x5F0F_3CF5u32.to_be_bytes());
    head[18..20].copy_from_slice(&1000u16.to_be_bytes());
    let mut hhea = vec![0u8; 36];
    hhea[..4].copy_from_slice(&[0, 1, 0, 0]);
    hhea[4..6].copy_from_slice(&800i16.to_be_bytes());
    hhea[6..8].copy_from_slice(&(-200i16).to_be_bytes());
    hhea[34..36].copy_from_slice(&glyphs.to_be_bytes());
    let mut maxp = vec![0, 0, 0x50, 0];
    maxp.extend(glyphs.to_be_bytes());
    let hmtx: Vec<u8> = (1..=glyphs)
        .zip(
            boxes
                .iter()
                .map(|edges| edges[0])
                .chain(core::iter::repeat(0)),
        )
        .flat_map(|(g, left)| [(g * 100).to_be_bytes(), left.to_be_bytes()].concat())
        .collect();
    let (glyf, loca) = outlines(glyphs, boxes);
    let mut os2 = vec![0u8; 78];
    os2[62] = charset.unwrap_or(0);
    let mut tables = vec![
        (*b"OS/2", os2),
        (*b"cmap", cmap(cmaps)),
        (*b"glyf", glyf),
        (*b"head", head),
        (*b"hhea", hhea),
        (*b"hmtx", hmtx),
        (*b"loca", loca),
        (*b"maxp", maxp),
        (*b"name", name(names)),
    ];
    if charset.is_none() {
        tables.remove(0);
    }
    tables
}

/// The font file with these tables.
fn assemble(tables: &[Table]) -> Vec<u8> {
    let mut font = vec![0, 1, 0, 0];
    font.extend(u16::try_from(tables.len()).unwrap_or(0).to_be_bytes());
    font.extend([0u8; 6]);
    let mut offset = 12 + 16 * tables.len();
    let mut data = Vec::new();
    for (tag, table) in tables {
        font.extend(tag);
        font.extend([0u8; 4]);
        font.extend(u32::try_from(offset).unwrap_or(0).to_be_bytes());
        font.extend(u32::try_from(table.len()).unwrap_or(0).to_be_bytes());
        data.extend(table);
        while data.len() % 4 != 0 {
            data.push(0);
        }
        offset = 12 + 16 * tables.len() + data.len();
    }
    font.extend(data);
    font
}

/// `glyf` and short `loca` tables with one rectangle per non-empty box.
fn outlines(glyphs: u16, boxes: &[[i16; 4]]) -> (Vec<u8>, Vec<u8>) {
    let mut glyf: Vec<u8> = Vec::new();
    let mut loca: Vec<u8> = Vec::new();
    for glyph in 0..usize::from(glyphs) {
        loca.extend(u16::try_from(glyf.len() / 2).unwrap_or(0).to_be_bytes());
        let Some(&[x0, y0, x1, y1]) = boxes.get(glyph).filter(|b| b[2] > b[0]) else {
            continue;
        };
        let words = [1, x0, y0, x1, y1, 3, 0];
        glyf.extend(words.iter().flat_map(|word| word.to_be_bytes()));
        glyf.extend([1u8; 4]);
        let deltas = [x0, x1 - x0, 0, x0 - x1, y0, 0, y1 - y0, 0];
        glyf.extend(deltas.iter().flat_map(|delta| delta.to_be_bytes()));
    }
    loca.extend(u16::try_from(glyf.len() / 2).unwrap_or(0).to_be_bytes());
    glyf.resize(glyf.len().max(4), 0);
    (glyf, loca)
}

fn cmap(cmaps: &[Cmap<'_>]) -> Vec<u8> {
    let mut header = vec![0, 0];
    header.extend(u16::try_from(cmaps.len()).unwrap_or(0).to_be_bytes());
    let mut body = Vec::new();
    for &(platform, encoding, pairs) in cmaps {
        header.extend(platform.to_be_bytes());
        header.extend(encoding.to_be_bytes());
        let offset = 4 + 8 * cmaps.len() + body.len();
        header.extend(u32::try_from(offset).unwrap_or(0).to_be_bytes());
        body.extend(format4(pairs));
    }
    header.extend(body);
    header
}

/// A format-4 subtable with one segment per mapped code, sorted by code.
fn format4(pairs: &[(u16, u16)]) -> Vec<u8> {
    let mut pairs = pairs.to_vec();
    pairs.sort_unstable();
    pairs.push((0xFFFF, 0));
    let segments = u16::try_from(pairs.len()).unwrap_or(0);
    let mut table = vec![0, 4];
    table.extend((16 + 8 * segments).to_be_bytes());
    table.extend([0, 0]);
    table.extend((segments * 2).to_be_bytes());
    table.extend([0u8; 6]);
    table.extend(pairs.iter().flat_map(|(code, _)| code.to_be_bytes()));
    table.extend([0, 0]);
    table.extend(pairs.iter().flat_map(|(code, _)| code.to_be_bytes()));
    let deltas = pairs.iter().map(|&(code, glyph)| {
        if code == 0xFFFF {
            1
        } else {
            glyph.wrapping_sub(code)
        }
    });
    table.extend(deltas.flat_map(u16::to_be_bytes));
    table.extend(pairs.iter().flat_map(|_| [0, 0]));
    table
}

fn name(names: &[Name<'_>]) -> Vec<u8> {
    let count = u16::try_from(names.len()).unwrap_or(0);
    let mut table = vec![0, 0];
    table.extend(count.to_be_bytes());
    table.extend((6 + 12 * count).to_be_bytes());
    let mut strings: Vec<u8> = Vec::new();
    for &(platform, encoding, id, bytes) in names {
        for field in [platform, encoding, 0, id] {
            table.extend(field.to_be_bytes());
        }
        table.extend(u16::try_from(bytes.len()).unwrap_or(0).to_be_bytes());
        table.extend(u16::try_from(strings.len()).unwrap_or(0).to_be_bytes());
        strings.extend(bytes);
    }
    table.extend(strings);
    table
}
