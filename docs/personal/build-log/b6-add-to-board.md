# B6: right-click Add to Board

**Milestone:** board follow-up 2 (stacked on B2, PR 31).

## What works

- Right-click a photo in the grid, the filmstrip strip, Compare or the loupe: **Add to Board** sits under Add to Album. It lists every board in the library, then **New Board…**.
- The selected photos go onto the chosen board's current track (on its first frame, else the middle of the board). You stay where you are; the board that was open stays open. A toast says how many went on.
- New Board… makes a board, puts the photos on it and keeps the previously open board open.
- Photos that are only browsed from disk (Local) are off, with a tip, as for albums.

## What does not work yet

- Not looked at on a Mac.
- New Board… uses the default name ("Board 1"); rename it from the Board view.

## Tests

`right_click_add_to_board_puts_the_photo_on_the_chosen_board_and_stays_in_the_grid` (right-click, hover the submenu, click a board).
