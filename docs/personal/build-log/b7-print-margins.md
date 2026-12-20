# B7: print frame margins

**Milestone:** board follow-up 5 (stacked on B2, PR 31).

## What works

- Every print frame (Print with border, Zine spread, Book spread, Custom) has margins: top, right, bottom, left, in inches. Default none.
- Select a print frame on the board: a **Margins** panel appears at the top right with **All sides**, Top, Bottom, Left and Right.
- A dashed line on the canvas shows the area inside the margins.
- The frame's slots sit inside the margins: Full spread, Left page and Right page of a zine or book spread, and the inside and corner slots of a print with border. Photos snap to them, so margins hold with snapping on.
- Command: `board.frame.set` takes `margin`, a number (every side) or `{top, right, bottom, left}` in inches (sides not named stay). Undo works. Margins can use at most 80% of a side.
- Boards saved before this load with no margins.

## What does not work yet

- Margins do not stop you moving a photo into them; snapping pulls to the live area, nothing is locked.
- A page gutter (space between the two pages of a spread) is not part of this.
- Board export (PR 29) does not yet know about margins: it exports the frame as before. Margins are guides and slot areas only.
- Not looked at on a Mac.

## Tests

`print_margins_pull_the_slots_inside_and_digital_frames_have_none` in `crates/engine/src/tests/board.rs`.
