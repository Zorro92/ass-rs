# Using ass-rs in Bale instead of libass

For the fork's `main` at `79393b7` (2026-12-31), compared with libass 0.17.5 and
read against `native/bale-gpu/src/ass.rs` and `subs/overlay.rs`. It has the cache
limits and no longer needs the unmaintained `ttf-parser`.

**State.** 519 of the 521 frames of the main comparison set are byte for byte
those of libass. So far this was only run on Linux. `cargo check` passes for
`x86_64-pc-windows-msvc`; nothing has run on Windows, the console or in Bale.

## What replaces what

| libass | ass-rs |
|---|---|
| `ass_read_memory` | `Script::parse(&str)`. The script borrows its text, so keep both together. |
| `ass_set_frame_size` | `RenderContext::new(width, height)`, `Renderer::set_context` |
| `ass_set_storage_size` | `RenderContext::set_storage_resolution`. Always set it: blur, `\frx`/`\fry` and the pixel aspect depend on it. |
| `ass_add_font` | `RenderContext::add_fonts` |
| `ass_set_fonts`, DirectWrite | `RenderContext::set_platform_fonts`, see below |
| `ass_set_cache_limits` | `Renderer::set_cache_limits`, see below |
| `ass_render_frame` | `Renderer::render_frame_bitmaps(&script, Duration)` |
| `ASS_Image` | `RenderBitmap::Coverage`: 8-bit mask, place, one colour |

Pass the time as a `Duration`. A plain number means centiseconds, which is too
coarse for animations.

`RenderBitmap::Coverage` has a tightly packed mask (no stride) and a straight
RGBA colour whose last byte is opacity; `ASS_Image` has transparency there.
There is also `RenderBitmap::Rgba` (premultiplied), so handle both.

## What Bale has to do itself

- **Black bars.** There are no margins. With `ass_set_use_margins(0)` libass
  clips to the video, so this is the same: render at the size of the video's
  rectangle and add its left and top edge when drawing the masks.
- **"Nothing changed".** `render_frame_bitmaps` doesn't report it. Keep the last
  list and compare place, colour and `Arc::ptr_eq` of the masks. Cached masks
  are shared between frames, so the same comparison can keep an atlas entry.
- **Live captions.** Events can't be added to a parsed script, moved or pruned.
  Keep the header and the events as text and parse again after a change. Adding a
  caption, parsing everything and drawing takes 0.3 ms with 100 captions, 0.8 ms
  with 1,000, 2.2 ms with 3,000 and 6.5 ms with 10,000 (median on a desktop PC;
  not measured on the console). Drop captions that are over to keep it short.
- **Scripts without a styles section.** `ass_read_memory` rejects these files.
  ass-rs shows them in the default style, as libass does after
  `ass_process_codec_private`. Check for `Section::Styles` to keep rejecting them.
- **Matroska headers.** Cut `CodecPrivate` at the first NUL before adding events:
  as in libass, a NUL ends the script.

## Fonts on Windows

Implement `PlatformFonts` with DirectWrite:

- `fallback(family, Some(ch))`: the family DirectWrite maps the character to,
  like `get_fallback` in libass's `ass_directwrite.c`. Without it ass-rs uses a
  built-in list of families.
- `substitutes(family)`: the family itself, then the replacement for a generic
  name (`sans-serif` and so on, the list in `ass_directwrite.c`), then the
  family of `subs::fallback::family_for`. ass-rs has no setter for a default
  family (it uses Arial); in this place it works like libass's.

`RenderContext::new` lists the installed fonts through `fontdb`, once per
process. Whether the console lets an app read those font files was not checked.

Keep one `RenderContext` for the process and `clone()` it for each new renderer:
clones share the font files that were read, their hinting and what was found for a
name. A context from `RenderContext::new` reads the files again. On a desktop PC the
first frame of a further renderer takes 0.16 ms instead of 3.6 ms with a Japanese
font of 19.5 MB. Fonts that come with the script are not faster this way.

## Build and memory

- The renderer needs Rust 1.85. It builds no C code.
- For a check of advisories: `ttf-parser` (RUSTSEC-2026-0192) is not in the
  dependency tree any more. `crossbeam-epoch` (from
  `rayon`) and `serde_json` have to be at least 0.9.20 and 1.0.157 in Bale's lock
  file, which `cargo update -p` can choose.
- `x86-64-v3` makes large blurs faster, if the console build can use it.
- Without limits the caches can add up to about 640 MiB. Set them as for libass:

  ```rust
  renderer.set_cache_limits(CacheLimits { masks: 64 << 20, fonts: 48 << 20 });
  let taken = renderer.cache_usage(); // .masks, .fonts, .total()
  ```

  As in libass they are checked between frames, so what one frame needs is kept
  even if it is more. The drawn frames don't depend on them.

Seven scripts drawn at 3840x2160 as bitmaps (desktop PC, whole process):

| Script | Peak without limits | Peak with 64 + 48 MiB | Extra work |
|---|---|---|---|
| k1 | 64 MiB | 65 MiB | 3 % |
| k2 | 97 MiB | 77 MiB | 0.7 % |
| k3 (one frame alone returns 88 MiB of masks) | 219 MiB | 192 MiB | 1.9 % |
| k4 | 78 MiB | 62 MiB | below 1 % |
| k9 | 82 MiB | 66 MiB | none |
| k12 | 132 MiB | 69 MiB | none |
| embedded fonts | 45 MiB | 45 MiB | none |

With 32 + 32 MiB the extra work was 17 % for k1 and at most 2.4 % for the others.
"Extra work" is the number of instructions. k2 and k3 were drawn for their first
200 and 140 frames only, the others whole.

## Suggested first step

Put ass-rs behind a debug switch next to `ass::Session`, for whole files only
(no live captions), and compare the drawn frames of the same script and time.
