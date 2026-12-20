# B8: Boards section in the left nav, boards in folders

**Milestone:** board follow-up 3 (stacked on B2, PR 31).

## Does this need a catalog schema change? No.

Albums and folders are catalog records (`Album` with `folder = true` and a `parent`). Boards were already outside the catalog, in `boards.json`. A board now has an optional `parent`: the id of an album folder. Nothing in the catalog changed. Old `boards.json` files load as before (no parent = top level). If a folder is deleted, its boards simply show at the top level.

Trade-off: a catalog backup on its own still does not carry boards (as in B1), and the folder link is by id, so a board does not move when a folder is renamed (it follows by id) but is not removed when the folder is deleted.

## What works

- New **Boards** section in the left panel, right under Albums. It can be folded, hidden and dragged like the others. The **+** on its header makes a board and opens it.
- Boards are listed under the album folders that hold them (folders with no boards inside are not shown here) and loose boards below. Click a board: it opens in the Board view.
- In the **Albums** section, a folder also lists the boards filed in it, after its albums. Click opens the board.
- Right-click a board (either section): Open Board, Rename… (a name field at the top of the Boards section), Move to Folder (No Folder, or any album folder), Delete.
- Commands: `board.move {board?, folder: id|null}`, `board.new` takes `folder`, `board.list` reports each board's `folder`. Creation with a folder is one undo step.
- The Board view now shows the normal left panel; the separate boards list that replaced it is gone.

## What does not work yet

- Drag a board onto a folder: not done; use Move to Folder.
- A board cannot hold a place among albums by hand-ordering; boards sort by name.
- Existing saved sidebar layouts get Boards added at the end of the list (a new layout puts it under Albums); drag it up.
- Not looked at on a Mac. One unrelated test, `i18n::tests::source_strings_use_paintable_symbols`, fails in this environment on two files this change does not touch (`appkit_defaults.rs`, `docs/whats-new.md`).

## Tests

Engine: `a_board_can_be_filed_in_an_album_folder_and_moved_out`. UI: `the_boards_section_lists_boards_by_folder_and_a_click_opens_one_in_the_board_view`. Fifteen existing tests that listed the sidebar sections now list Boards too.
