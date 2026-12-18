# M2: apply the black-and-white Look (gap 1)

**Date:** 2026-12-18.

## What works
- A photo whose embedded or sidecar settings name one of Lightroom's basic profiles in `crs:Look` (for example `Adobe Monochrome`) now selects our matching profile at the look's amount. Presets are unchanged.
- Re-render of the 5 test photos against Lightroom's exports (mean CIEDE2000, before to after): photo 1 24.5 to 7.6, photo 3 14.5 to 2.7, photo 4 9.3 to 3.7, photo 5 2.0 to 0.3. Photo 2 is still not comparable (tilted crop, gap 2).
- New tests: `a_photos_basic_profile_look_selects_our_matching_profile` (failed before the fix) and `a_look_that_stays_unavailable_is_still_reported_and_selects_nothing`.

## What doesn't
- Other looks (`Artistic 01`, third-party) are still reported as `Look` and change nothing. Embedded look tables are not read (clean-room).
- Gap 2 (tilted crop) and gap 3 (`Glow`, `ColorVariance`, `ReshapeAmount`) are not done.
- Remaining colour difference on photo 1 is not explained yet.

## Checks
- Ran: `cargo test -p lightcraft-engine --lib crs::` (33 pass) and the engine tests matching profile_refs, preset_import, import and develop (391 pass, 1 ignored).
- `cargo xtask ci --quick` stops at clippy on the upstream `drop_non_drop` error (see `docs/personal/upstream/clippy-drop-non-drop.md`), so its test, parity, wasm and heif steps did not run.

## Next step
Gap 2, or M3 profile matching once photo pairs are provided.
