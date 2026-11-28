# vendor/infekt-core

Copy of `crates/infekt-core` from https://github.com/syndicodefront/infekt,
commit `ee9dc58` (2026-08-12), GPL-2.0.

## Changes (all in `src/nfo_data.rs`, marked `NFOLister patch`)

1. `NfoCharset` is public.
2. New field `requested_charset` and methods `set_charset()`, `get_charset()`:
   the charset chosen in the status bar is used for the next load.
   Upstream resets the charset to `Auto` on every load (`clear_loaded_state`),
   so a forced charset was not possible.
3. `get_last_error()`.
4. `grid_width()`, `grid_height()`, `grid_char()`, `link_url()` are public
   (were `pub(super)`): the plugin draws classic mode, selection and search from the grid.

No other changes. To update: copy the new `crates/infekt-core`, then apply the
changes above again.
