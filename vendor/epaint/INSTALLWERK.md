# Why there is a copy of epaint

egui draws all text with [epaint](https://github.com/emilk/egui/tree/main/crates/epaint), which writes from
left to right only. Installwerk speaks Arabic, Hebrew, Persian and Urdu, so this copy of epaint 0.38.1 adds
right-to-left scripts after the Unicode Bidirectional Algorithm (UAX #9). `Cargo.toml` of the workspace uses
it instead of the published crate. Its licence is that of egui, MIT or Apache-2.0.

## What differs from the original

`vendor/epaint.patch` contains all changes.

| File | Change |
|---|---|
| `src/text/bidi.rs` | New: direction of each character, order of the glyphs of a row, alignment on the right |
| `src/text/text_layout.rs` | Text is split and shaped by direction; glyphs keep the order of the text and are moved after line breaking |
| `src/text/text_layout_types.rs` | Cursor, clicks and arrow keys follow the direction; paragraphs are aligned with each other |
| `src/text/galley_cache.rs` | The direction of the interface is a part of the cache key |
| `src/text/unicode.rs` | Zero width spaces are places to break lines, which Thai needs |
| `src/text/mod.rs` | Exports `set_right_to_left_interface` |
| `Cargo.toml` | Needs `unicode-bidi`; no benchmarks, tools for tests and lint rules of the original |

Text without right-to-left letters is laid out exactly as before.

## With a newer egui

The new egui asks for a newer epaint, so Cargo no longer uses this copy, and building fails because
`set_right_to_left_interface` is missing. Then:

1. Replace this folder with the sources of the new version from crates.io.
2. Apply the changes: `patch -p1 -d vendor/epaint < vendor/epaint.patch`, and settle what does not fit.
3. Run `cargo test -p installwerk-ui --test right_to_left`.
4. Write `vendor/epaint.patch` again and update `notices` (`UPDATE_NOTICES=1 cargo test -p installwerk --test notices`).

If egui can write from right to left by itself one day, this folder and the entry `[patch.crates-io]` can go.
