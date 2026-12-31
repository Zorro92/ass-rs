# Using ass-rs in Bale instead of libass

For the fork's `main` at `52a4363` (2026-12-31), compared with libass 0.17.5 and
read against `native/bale-gpu/src/ass.rs` and `subs/overlay.rs`.

**New since `79393b7`.** No interface that Bale uses has changed.

- While nothing on the picture changes, `render_frame_bitmaps` returns the last
  bitmaps again without drawing, with the same `Arc`s.
- Contexts can share fonts (see "Fonts on Windows").
- Blurs, borders, clips, tags and parsing are faster. On a desktop PC a frame now
  takes 0.02 to 1.5 times as long as with libass, before 1.2 to 3.2 times. The
  heaviest real script went from 7.1 to 3.0 ms a frame (libass 2.1 ms), and its
  first frame from 14.8 to 10.2 ms (libass 7.9 ms). Parsing a script of 3.4 MB
  went from 12.7 to 5.2 ms.
- With the features Bale uses, `rayon`, `crossbeam-epoch` and `serde_json` are not
  in the dependency tree of `ass-renderer` any more.
- `Script::revision()` tells whether a script has changed.

**State.** 519 of the 521 frames of the main comparison set are byte for byte
those of libass, on Linux. On the Xbox Bale drew 72 pictures with `79393b7`: 69 are
those of libass, the other 3 use font names that ass-rs finds and libass on Windows
doesn't. `52a4363` has not run on Windows or the console yet; `bale-gpu` with
`debug-probes` passes `cargo check` for `x86_64-pc-windows-msvc` with it.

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
  list and compare place, colour and `Arc::ptr_eq` of the masks. For a subtitle
  that stands still they are always the same ones. Cached masks
  are shared between frames, so the same comparison can keep an atlas entry.
- **Live captions.** Events can't be added to a parsed script, moved or pruned.
  Keep the header and the events as text and parse again after a change. Adding a
  caption, parsing everything and drawing takes 0.3 ms with 100 captions, 0.4 ms
  with 1,000, 0.9 ms with 3,000 and 2.4 ms with 10,000 (median on a desktop PC;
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

For a fast first picture, map all installed fonts once per process with fontdb's
`Database::make_shared_face_data`, and make each context from a copy of that
database. ass-rs then reads no font file. It can't do this itself: the function is
`unsafe`, and ass-rs allows no such code. On the Xbox this took the first picture of
a new renderer from 30 to 4 ms, and with three given fonts and a Japanese fallback
from 70 to 14 ms (measured by Bale at `79393b7`).

What is left is that every context from `with_font_database` reads the names of all
fonts again for its first text. `main` has these since `2b4c0fd`:

- `RenderContext::with_fonts_of(&kept, width, height)` makes a context of any size
  that shares the names, the font files and the hinting of `kept`. A clone shares
  them too, but keeps its size. Add the fonts of the script to the new context, not
  to `kept`.
- `kept.read_font_names()` reads the names ahead of the first text.
- A renderer whose context has its own font list no longer searches the installed
  fonts as well (20 ms once per process on a desktop PC, 800 ms with font files that
  are not cached).

On a desktop PC with 533 fonts, mapped, the first frame of a further renderer takes
1.4 ms instead of 2.5 ms for a line of dialogue.

## Build and memory

- The renderer needs Rust 1.85. It builds no C code.
- For a check of advisories: `ttf-parser` (RUSTSEC-2026-0192) is not in the
  dependency tree any more.
- Building for `x86-64-v3` saves only 5 to 10 % of the time.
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
