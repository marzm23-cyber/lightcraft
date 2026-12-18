# Draft: a photo's own `crs:Look` that names a basic profile

Not opened upstream. Draft text only.

## Problem
A photo whose embedded or sidecar settings carry `crs:Look` named `Adobe Monochrome` rendered in colour. `Look` was mapped only for presets (`profile_refs.rs`); for photos it was always reported as unmapped. In a 5-photo test (Ricoh DNGs) all 5 carried this Look.

## Change
In `crs::to_partial`, for photo targets (not `Target::Any`), a `Look` whose name is one of the six basic profiles (`Adobe Color`, `Neutral`, `Vivid`, `Landscape`, `Portrait`, `Monochrome`) sets `profile.id` and `profile.amount`, and counts as read. Any other Look stays in `unmapped`. Presets are unchanged. `docs/xmp-interop.md` gains one paragraph.

## Not done
Embedded `Parameters` tables and other named looks (`Artistic 01`, third-party). Decoding those is a clean-room question and out of scope.

## Tests
`a_photos_basic_profile_look_selects_our_matching_profile` fails before the fix. `a_look_that_stays_unavailable_is_still_reported_and_selects_nothing` guards the rest.
