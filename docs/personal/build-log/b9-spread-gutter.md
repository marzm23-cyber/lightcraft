# B9: spread gutter

**Milestone:** a gutter (the gap down the fold) for zine and book spreads on the board.

**What works**
- `board.frame.set` takes `gutter` (inches) for zine and book spreads. Other frames refuse it.
- The Left page and Right page slots stop at the edges of the gap, so photos filled into them, and the snap lines, respect it. The Full spread slot is unchanged.
- The margins panel shows a Gutter field when a spread is selected; the board paints a shaded band down the fold.
- Old boards load with no gutter, so nothing changes for them. One undo step per change.

**What doesn't**
- Board export does not draw or trim the gutter yet; it still renders what is placed.
- Not eyeballed in the running app.

**Next step:** look at it on the Mac, then make export follow margins and gutter together.
