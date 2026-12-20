# B9: drag a board onto a folder in the left nav

**Milestone:** board follow-up 4 (after B8, PR 40).

## What works

- Pick up a board row in the **Boards** section (or in a folder in **Albums**) and drag it onto a folder row: the folder gets an outline, and letting go files the board there (`board.move`, one undo step through `board.undo`). A closed folder opens after the pointer rests on it for about half a second. After the drop, the folder is open so the board shows in its new place.
- While a board is dragged, a **Top Level** target shows in the Boards and Albums headers when the board sits in a folder. Dropping there takes it out of the folder.
- The drag shows the board's name at the pointer, like an album drag does.
- A board dropped on its own folder, on another board, or anywhere else changes nothing.
- Folder rows in the Boards section are not draggable (they are not boards).

## Fixed on the way

- A board row in the Albums section used to start an *album* drag with the board's id, so dropping it on a folder could have moved an unrelated album that has the same number. Board drags are now their own kind (`dragging_board`).

## What does not work yet

- Folders that hold no board are not listed in the Boards section, so you cannot drop on them there. Drop on the folder in **Albums** instead (its folder rows take boards too).
- No hand-ordering of boards among each other (they sort by name).
- Not looked at on a Mac.

## Tests

`a_board_dragged_onto_a_folder_row_is_filed_in_it_in_one_undo_step`, `a_board_dropped_on_its_own_folder_or_on_a_board_changes_nothing` (real pointer drag through `ui.drag`).
