# Classic theme

Classic is a light theme: flat grey surfaces, square corners, hard one-pixel edges, a navy
accent and shadows with no blur. It is picked like the other themes (Settings ▸ Interface, or
`view.theme {"theme": "classic"}`). Its look is our own: five greys, black, white and navy. It
copies no other product's files, and its name is a plain descriptive word.

Milestone 1 added the theme tokens, square corners, hard shadows and the `crate::bevel` helper.

Milestone 2 turns on the framework's own shape settings for Classic (zero radii, a one-pixel
two-tone bevel on its surfaces, upright slider tabs) and makes the app's own buttons square, with
a raised bevel that sinks when pressed. A selected text button keeps its plain pressed-colour fill.
Still to do: bevels on app-drawn panels, a navy title bar, an icon toolbar and icons (their
licence needs a decision first).

## Licence audit of the design kit that inspired it

Nothing from the kit is committed. The kit is HTML and CSS; this app is Rust with egui, so its
CSS cannot be loaded, and only the ideas (palette, bevel rules, square corners) were reused.

| Kit item | Source | Licence | Decision |
| --- | --- | --- | --- |
| 65 icons (`assets/icons/16`, `32`) | Chicago95 (grassmunk/Chicago95) | README says `GPL-3.0+/MIT`; no root LICENSE file exists at `master`, and the per-folder notices were not found | **Left out.** `GPL-3.0` is not on `standards/licences.md`, and the dual-licence claim is unverified. Needs a maintainer-confirmed licence file, or our own icons, before use |
| `98.css` and its fonts | jdan/98.css v0.1.21 | MIT | **Left out.** Allowed licence, but it is CSS and a font; fonts belong in storytold/craft-fonts |
| `win95-1a.css`, templates, docs | Written by Claude from the owner's notes | n/a | **Left out.** CSS cannot be used here; values were re-expressed as Rust tokens |
| `his-ground-tile.png`, `his-plaster-tile.png` | Owner's processed screenshots | Owner's | **Left out.** Optional and flagged as generated-looking |
| `reference-shots/` (13 Wayback captures) | Other companies' 1996-97 pages | Their owners' | **Left out.** Study only |
| 88x31 badges, counters | None cleared | n/a | **Not used** |
