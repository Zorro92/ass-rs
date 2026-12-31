# Using ass-rs in Bale instead of libass

For the fork's `main` at `b6a3959` (2026-12-30), compared with libass 0.17.5 and
read against `native/bale-gpu/src/ass.rs` and `subs/overlay.rs`.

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
  Keep the header and the events as text and parse again after a change. How
  long that takes with many captions was not measured.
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

## Build and memory

- The renderer needs Rust 1.85. It builds no C code.
- `x86-64-v3` makes large blurs faster, if the console build can use it.
- The caches have fixed limits that add up to about 600 MiB at worst (Bale gives libass
  64 MiB for bitmaps). They can't be set from outside yet. Measure this first on
  the console.

## Suggested first step

Put ass-rs behind a debug switch next to `ass::Session`, for whole files only
(no live captions), and compare the drawn frames of the same script and time.
