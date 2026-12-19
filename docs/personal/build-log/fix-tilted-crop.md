# Fix: tilted crop import (gap 2 of the M1 report)

**What works:** a crop in a sidecar or XMP file with a straighten angle now comes in as the same frame Lightroom shows. The corners are turned onto the crop tool's frame and the angle sign is flipped, the same conversion catalog imports already used. Test: `sidecar::tests::tilted_sidecar_crop_describes_the_same_frame_as_the_crop_tool` (made-up 60 x 40 photo, 32 degrees, both signs).

**What doesn't:** not compared against a real Lightroom export of photo B (those photos are not in the repo). XMP packets inside a Lightroom catalog take a different path and were not checked. Presets with a crop are not touched.

**Changed test:** `raw_sidecar_rating_and_crop_survive_naming_and_encoding_variants` used a 1.5 degree angle but only checks file naming; it now uses angle 0 so it still checks the left edge.

**Next step:** re-run the compatibility comparison on photo B.
