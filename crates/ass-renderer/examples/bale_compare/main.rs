//! Batch A/B harness: ass-rs's software backend against libass.
//!
//! Renders every `.ass` script under the given paths with both engines at the
//! same frame times and output size, writes one PNG per frame with
//! `[ass-rs | libass | diff]` side by side (diff: red = only ass-rs has ink,
//! cyan = only libass, white = both but different colour), and a
//! `report.json` with a score per frame. When a libass-tests reference image
//! exists for a frame, the live libass render is also scored against it, as a
//! check of the harness itself.
//!
//! See `cases.rs` for how sizes, times and fonts are chosen per script. For
//! cases with their own font directory, run one process per directory with
//! `FONTCONFIG_FILE` pointing at a config that lists it: ass-rs reads fonts
//! only through its process-wide system font database.
//!
//! Usage:
//! ```text
//! cargo run --release --features libass-compare --example bale_compare -- \
//!     --out DIR [--tol 24] [--bg 96] PATH...
//! ```

mod cases;
mod score;

use ass_core::parser::Script;
use ass_renderer::backends::BackendType;
use ass_renderer::debug::libass::Libass;
use ass_renderer::renderer::{RenderContext, Renderer};
use score::Rgba;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::time::Instant;

struct Config {
    out: PathBuf,
    tol: u8,
    bg: u8,
    paths: Vec<PathBuf>,
}

fn parse_config() -> Result<Config, String> {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let mut cfg = Config {
        out: PathBuf::from("target/bale-compare"),
        tol: 24,
        bg: 96,
        paths: Vec::new(),
    };
    let mut it = argv.into_iter();
    while let Some(arg) = it.next() {
        let mut value = || it.next().ok_or_else(|| format!("missing value for {arg}"));
        match arg.as_str() {
            "--out" => cfg.out = PathBuf::from(value()?),
            "--tol" => cfg.tol = value()?.parse().map_err(|_| "bad --tol")?,
            "--bg" => cfg.bg = value()?.parse().map_err(|_| "bad --bg")?,
            _ if arg.starts_with("--") => return Err(format!("unknown arg {arg}")),
            _ => cfg.paths.push(PathBuf::from(arg)),
        }
    }
    if cfg.paths.is_empty() {
        return Err("no input paths".into());
    }
    Ok(cfg)
}

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.0
}

fn render_ours(case: &cases::Case, frame: (u32, u32)) -> Result<(Vec<Rgba>, f64, f64), String> {
    let script = Script::parse(&case.text).map_err(|e| format!("ass-rs parse: {e:?}"))?;
    let t0 = Instant::now();
    let ctx = RenderContext::with_font_database(frame.0, frame.1, fontdb::Database::new());
    let mut renderer =
        Renderer::new(BackendType::Software, ctx).map_err(|e| format!("ass-rs init: {e}"))?;
    let mut frames = Vec::new();
    let mut first_ms = 0.0;
    for (k, &t) in case.times_ms.iter().enumerate() {
        let time_cs = u32::try_from(t / 10).map_err(|_| "time too large")?;
        let out = renderer
            .render_frame(&script, time_cs)
            .map_err(|e| format!("ass-rs render: {e}"))?;
        if k == 0 {
            first_ms = ms(t0);
        }
        frames.push(Rgba {
            w: out.width(),
            h: out.height(),
            px: score::unpremultiply(out.data()),
        });
    }
    let t1 = Instant::now();
    if let Some(&t) = case.times_ms.first() {
        for _ in 0..5 {
            renderer
                .render_frame_bitmaps(&script, u32::try_from(t / 10).unwrap_or(0))
                .map_err(|e| format!("ass-rs bitmaps: {e}"))?;
        }
    }
    Ok((frames, first_ms, ms(t1) / 5.0))
}

fn render_libass(case: &cases::Case, frame: (u32, u32)) -> Result<(Vec<Rgba>, f64, f64), String> {
    let t0 = Instant::now();
    let lib = Libass::new(frame.0, frame.1).map_err(|e| format!("libass init: {e}"))?;
    lib.set_extract_fonts(true);
    let dir = case
        .fonts_dir
        .as_ref()
        .map(|d| d.to_string_lossy().into_owned());
    lib.set_fonts(dir.as_deref(), "Arial", case.system_fonts)
        .map_err(|e| format!("libass fonts: {e}"))?;
    let track = lib
        .read_track(&case.text)
        .map_err(|e| format!("libass track: {e}"))?;
    let mut frames = Vec::new();
    let mut first_ms = 0.0;
    for (k, &t) in case.times_ms.iter().enumerate() {
        let f = lib.render_track(&track, i64::try_from(t).unwrap_or(0));
        if k == 0 {
            first_ms = ms(t0);
        }
        frames.push(Rgba {
            w: f.width,
            h: f.height,
            px: f.rgba,
        });
    }
    let t1 = Instant::now();
    if let Some(&t) = case.times_ms.first() {
        for _ in 0..5 {
            lib.render_count(&track, i64::try_from(t).unwrap_or(0));
        }
    }
    Ok((frames, first_ms, ms(t1) / 5.0))
}

fn load_reference(path: &std::path::Path) -> Result<Rgba, String> {
    let img = image::open(path)
        .map_err(|e| format!("reference {}: {e}", path.display()))?
        .to_rgba8();
    Ok(Rgba {
        w: img.width(),
        h: img.height(),
        px: img.into_raw(),
    })
}

fn run_case(cfg: &Config, case: &cases::Case) -> Result<Vec<Value>, String> {
    let frame = (case.size.0 * case.scale.0, case.size.1 * case.scale.1);
    let (ours, ours_first, ours_warm) = render_ours(case, frame)?;
    let (theirs, lib_first, lib_warm) = render_libass(case, frame)?;
    let (w, h) = case.size;
    let mut rows = Vec::new();
    for (k, &t) in case.times_ms.iter().enumerate() {
        let a = score::over_grey(
            &score::downsample(&ours[k], case.scale.0, case.scale.1),
            cfg.bg,
        );
        let lib = score::downsample(&theirs[k], case.scale.0, case.scale.1);
        let b = score::over_grey(&lib, cfg.bg);
        let s = score::score(&a, &b, w, h, cfg.bg, cfg.tol);
        let png = cfg.out.join(format!("{}-{t:06}.png", case.name));
        score::write_panel(&png, &a, &b, (w, h), &s, cfg.bg)?;
        let reference = match &case.references[k] {
            Some(path) => {
                let r = load_reference(path)?;
                if (r.w, r.h) == (w, h) {
                    let rr = score::over_grey(&r, cfg.bg);
                    Some(score::score(&b, &rr, w, h, cfg.bg, cfg.tol).matched)
                } else {
                    None
                }
            }
            None => None,
        };
        rows.push(json!({
            "case": case.name,
            "time_ms": t,
            "size": [w, h],
            "scale": [case.scale.0, case.scale.1],
            "match": (s.matched * 100.0).round() / 100.0,
            "match_1px": (s.matched_1px * 100.0).round() / 100.0,
            "pct_over_tol": (s.pct_over_tol * 1000.0).round() / 1000.0,
            "ink_ratio": if s.ink_ratio.is_finite() { (s.ink_ratio * 1000.0).round() / 1000.0 } else { -1.0 },
            "bbox_ass_rs": s.bbox_a,
            "bbox_libass": s.bbox_b,
            "libass_vs_reference": reference,
            "ass_rs_first_ms": ours_first,
            "ass_rs_warm_ms": ours_warm,
            "libass_first_ms": lib_first,
            "libass_warm_ms": lib_warm,
            "image": png.file_name().map(|n| n.to_string_lossy().into_owned()),
        }));
    }
    Ok(rows)
}

fn run() -> Result<(), String> {
    let cfg = parse_config()?;
    std::fs::create_dir_all(&cfg.out).map_err(|e| format!("create out dir: {e}"))?;
    let t = Instant::now();
    let _ = ass_renderer::pipeline::font_loader::shared_system_fonts();
    let font_scan_ms = ms(t);
    let cases = cases::discover(&cfg.paths)?;
    let mut rows = Vec::new();
    let mut errors = Vec::new();
    for case in &cases {
        match run_case(&cfg, case) {
            Ok(r) => {
                for row in &r {
                    println!(
                        "{:>7.2} {:>7.2}  {:<50} t={}",
                        row["match"].as_f64().unwrap_or(0.0),
                        row["match_1px"].as_f64().unwrap_or(0.0),
                        case.name,
                        row["time_ms"]
                    );
                }
                rows.extend(r);
            }
            Err(e) => {
                println!("  ERROR  {:<50} {e}", case.name);
                errors.push(json!({ "case": case.name, "error": e }));
            }
        }
    }
    let report = json!({
        "ass_rs_font_scan_ms": font_scan_ms,
        "tolerance": cfg.tol,
        "background": cfg.bg,
        "frames": rows,
        "errors": errors,
    });
    let text = serde_json::to_string_pretty(&report).map_err(|e| format!("json: {e}"))?;
    std::fs::write(cfg.out.join("report.json"), text).map_err(|e| format!("write report: {e}"))?;
    Ok(())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("bale_compare error: {e}");
        std::process::exit(1);
    }
}
