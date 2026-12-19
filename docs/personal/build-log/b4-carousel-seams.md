# B4: carousel seam guides show over the photo

**Milestone:** board follow-up 1 (stacked on B2, PR 31).

## What was wrong

The dashed lines between the slides of an IG carousel were drawn with the frame, before the photos. A photo laid across the carousel is opaque and sits on top of the frame, so it hid every seam it covered. A small photo, or an empty carousel, still showed them; that is why they seemed to come and go. Export was never affected: it slices the frame by slide width, not by what is painted.

## What works now

- The seams are drawn after the photos, so they always show, over a photo too.
- Each seam is two dashed lines on top of each other, a dark one and a light one, so it can be seen on a pale photo and on a dark one.
- Each seam runs a few pixels past the top and bottom of the frame, so it reads as a guide and not as part of the picture.
- A frame being dragged carries its seams with it.

## What does not work yet

- The look was not checked on a Mac (the thread ran headless). Only `cargo check` for the crate and its tests ran.
- No automated test: this is paint order, and the board has no screenshot test yet.

## Next step

Marcellus: open a board, add an IG carousel with 3 slides, drag one big photo across all three, and look for the two dashed lines.
