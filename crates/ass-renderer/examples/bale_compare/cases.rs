//! Test-case discovery for the `bale_compare` harness.
//!
//! A case is one `.ass` file plus the frame times and output size it is
//! rendered at. Sizes and times come, in order of precedence, from:
//!
//! 1. libass-tests reference images next to the script (`<stem>-<ms>.png`):
//!    their times, their size, and the group's `scale` file; fonts come only
//!    from the script's directory, as libass's own `compare` tool does.
//! 2. `; compare:` comment lines in the script, e.g.
//!    `; compare: times=500,1500 size=1280x720 fonts=. system=no`.
//! 3. Defaults: the script's `PlayResX`/`PlayResY` (libass's 384x288 when
//!    absent) and the midpoint of each dialogue event (at most eight).

use ass_core::parser::{Script, Section};
use std::path::{Path, PathBuf};

/// One script and how to render it.
pub struct Case {
    /// Display name: the path relative to the root it was found under.
    pub name: String,
    /// The script's text.
    pub text: String,
    /// Storage (output) width and height in pixels.
    pub size: (u32, u32),
    /// Supersampling factor of the libass-tests `scale` file (frame = size * scale).
    pub scale: (u32, u32),
    /// Frame times in milliseconds.
    pub times_ms: Vec<u64>,
    /// Directory whose font files both engines should load.
    pub fonts_dir: Option<PathBuf>,
    /// Whether libass may also use the system font provider (fontconfig).
    pub system_fonts: bool,
    /// libass-tests reference image per time, when present.
    pub references: Vec<Option<PathBuf>>,
}

/// Collect every `.ass` file under each root (files are taken as-is).
pub fn discover(roots: &[PathBuf]) -> Result<Vec<Case>, String> {
    let mut cases = Vec::new();
    for root in roots {
        let mut files = Vec::new();
        if root.is_dir() {
            walk(root, &mut files)?;
        } else {
            files.push(root.clone());
        }
        files.sort();
        let base = if root.is_dir() {
            root.as_path()
        } else {
            root.parent().unwrap_or(Path::new("."))
        };
        for file in files {
            let name = file
                .strip_prefix(base)
                .unwrap_or(&file)
                .to_string_lossy()
                .replace('/', "__");
            cases.push(load_case(&file, name)?);
        }
    }
    Ok(cases)
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries = std::fs::read_dir(dir).map_err(|e| format!("read {}: {e}", dir.display()))?;
    for entry in entries.flatten() {
        let path = entry.path();
        let hidden = path
            .file_name()
            .is_some_and(|n| n.to_string_lossy().starts_with('.'));
        if hidden {
            continue;
        }
        if path.is_dir() {
            walk(&path, out)?;
        } else if path.extension().is_some_and(|e| e == "ass" || e == "ssa") {
            out.push(path);
        }
    }
    Ok(())
}

fn load_case(path: &Path, name: String) -> Result<Case, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("read {}: {e}", path.display()))?;
    let text = String::from_utf8_lossy(&bytes).into_owned();
    let dir = path.parent().unwrap_or(Path::new(".")).to_path_buf();
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();

    let refs = reference_images(&dir, &stem);
    let mut case = Case {
        name,
        size: play_res(&text).unwrap_or((384, 288)),
        scale: (1, 1),
        times_ms: Vec::new(),
        fonts_dir: None,
        system_fonts: true,
        references: Vec::new(),
        text,
    };

    if refs.is_empty() {
        apply_directives(&mut case, &dir);
        if case.times_ms.is_empty() {
            case.times_ms = event_midpoints(&case.text);
        }
        case.references = vec![None; case.times_ms.len()];
    } else {
        let (w, h) = image::image_dimensions(&refs[0].1)
            .map_err(|e| format!("reference {}: {e}", refs[0].1.display()))?;
        case.size = (w, h);
        case.scale = read_scale(&dir);
        case.fonts_dir = Some(dir);
        case.system_fonts = false;
        case.times_ms = refs.iter().map(|(t, _)| *t).collect();
        case.references = refs.into_iter().map(|(_, p)| Some(p)).collect();
    }
    Ok(case)
}

fn reference_images(dir: &Path, stem: &str) -> Vec<(u64, PathBuf)> {
    let prefix = format!("{stem}-");
    let mut refs = Vec::new();
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let file = entry.file_name().to_string_lossy().into_owned();
            let Some(rest) = file.strip_prefix(&prefix) else {
                continue;
            };
            let Some(digits) = rest.strip_suffix(".png") else {
                continue;
            };
            if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
                continue;
            }
            if let Ok(t) = digits.parse() {
                refs.push((t, entry.path()));
            }
        }
    }
    refs.sort();
    refs
}

fn read_scale(dir: &Path) -> (u32, u32) {
    let Ok(text) = std::fs::read_to_string(dir.join("scale")) else {
        return (1, 1);
    };
    let text = text.trim();
    let (x, y) = text.split_once('x').unwrap_or((text, text));
    (x.parse().unwrap_or(1), y.parse().unwrap_or(1))
}

fn apply_directives(case: &mut Case, dir: &Path) {
    for line in case.text.lines() {
        let Some(rest) = line.trim().strip_prefix("; compare:") else {
            continue;
        };
        for item in rest.split_whitespace() {
            let Some((key, value)) = item.split_once('=') else {
                continue;
            };
            match key {
                "times" => {
                    case.times_ms = value.split(',').filter_map(|t| t.parse().ok()).collect();
                }
                "size" => {
                    if let Some((w, h)) = value.split_once('x') {
                        if let (Ok(w), Ok(h)) = (w.parse(), h.parse()) {
                            case.size = (w, h);
                        }
                    }
                }
                "fonts" => case.fonts_dir = Some(dir.join(value)),
                "system" => case.system_fonts = value != "no",
                _ => {}
            }
        }
    }
}

fn play_res(text: &str) -> Option<(u32, u32)> {
    let mut x = None;
    let mut y = None;
    for line in text.lines() {
        let line = line.trim();
        if let Some(v) = line.strip_prefix("PlayResX:") {
            x = v.trim().parse().ok();
        } else if let Some(v) = line.strip_prefix("PlayResY:") {
            y = v.trim().parse().ok();
        }
    }
    match (x, y) {
        (Some(x), Some(y)) => Some((x, y)),
        (Some(x), None) => Some((x, x * 3 / 4)),
        (None, Some(y)) => Some((y * 4 / 3, y)),
        (None, None) => None,
    }
}

fn event_midpoints(text: &str) -> Vec<u64> {
    let Ok(script) = Script::parse(text) else {
        return Vec::new();
    };
    let mut times = Vec::new();
    for section in script.sections() {
        if let Section::Events(events) = section {
            for event in events.iter().filter(|e| e.is_dialogue()) {
                if let (Ok(s), Ok(e)) = (event.start_time_cs(), event.end_time_cs()) {
                    times.push(u64::from(s + e) * 5);
                }
            }
        }
    }
    times.sort_unstable();
    times.dedup();
    times.truncate(8);
    times
}
