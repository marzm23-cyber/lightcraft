# L4: local Suggest tags

**Milestone:** L4 (wave 2, Editor Build executable plan), changed to local-only. Branch `claude/project-thread-opa1th`.

## What works

- A dialog (Photo > Suggest Tags…) that turns the feature on and downloads the model only after a tick box, suggests keywords for the selected photos, and adds the approved ones in one undo step.
- Only keywords from the user's own list; never people; nothing applied without approval; dismissed tags are not offered again.
- A background run over the whole library (activity row, can stop; what was read is kept).
- All of it also works headless: `visualTags.*` commands (see `docs/personal/visual-tags.md`).
- CLIP ViT-B/32 in Rust (vision and text towers), tested against random-weight tiny models (shapes, determinism, batch equals single). Stand-in model tests cover the rest.

## What does not work yet

- Real weights never ran (Hugging Face was not reachable from the build container): the match with real CLIP output is untested, and download hashes are unpinned.
- Scoring thresholds are untuned guesses.
- **No button inside the Keywording box**: one there pushed the keyword list down and broke two upstream tests that freeze that panel (layout and tab order). The entry point is Photo > Suggest Tags…; where a panel button goes is a choice for Marcellus.
- No automatic run after import. No pause or pace logic for the library run.
- The Mac GPU path is untested; speed on a CPU is about 0.2 s per photo.

## Next step

Marcellus downloads the model from the dialog, tries it on a few photos, then sends back the `shasum` lines and what was wrong or missing, to tune thresholds and pin hashes.
