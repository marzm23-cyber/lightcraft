# B5: Back leaves the board

**Milestone:** board follow-up 4 (stacked on B2, PR 31).

## What works

- **Back button** at the left of the Board toolbar ("← Back"): goes to the photo grid. The board stays saved.
- **Escape and the top bar's Back arrow** (the existing `view.back` command): in the Board view the first press lets go of a selected photo or frame, the next press leaves the board for the grid.
- Escape no longer has its own handler inside the board canvas; it goes through `view.back`, so the board behaves like every other view.

## What does not work yet

- Back always goes to the photo grid. It does not remember which view you came from.
- Not looked at on a Mac.

## Tests

`back_lets_go_of_the_selection_first_and_the_next_back_leaves_the_board_for_the_grid` and `the_back_button_in_the_board_toolbar_goes_to_the_grid` in `crates/ui-egui/src/tests/board.rs`.
