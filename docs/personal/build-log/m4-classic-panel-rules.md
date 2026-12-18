# Milestone: Classic panel rules

**What works:** in the Classic theme the top bar, bottom bar and tool strip get an etched rule (a grey line with a white
line beside it) along the edge that parts them from the photo area (`bevel::rule`). Other themes are unchanged.

**What doesn't:** no navy title bar. On macOS the top bar *is* the window's title bar (the traffic lights sit in it and
the window is dragged by it), so a second navy strip would shift those; it needs a decision first. The photo area and
side panel have no sunken frame yet.

**Next step:** decide the title bar (navy fill on the top bar itself, or only on Windows/Linux), then sunken frames.
