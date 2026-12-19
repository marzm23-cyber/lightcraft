# Suggest Tags (milestone L4)

Offers keywords for photos from **your own keyword list only**, using a small model that runs on this computer. Nothing leaves the computer, nothing is applied until you approve it, and it is **off until you turn it on**.

## What it does

- **Photo > Suggest Tags…** opens a dialog.
- First time: the dialog says what it does and how big the download is (about 605 MB). Tick the box, then **Turn On & Download**. Nothing is fetched before that.
- Once the model is here: **Suggest for the selected photos** reads them and lists the tags it would add, each with a box. Tick or untick, then **Add N Tags**. One Undo takes the whole batch back.
- **Turn down unticked** remembers that you said no: those tags are not offered again for those photos.
- **Read the whole library** reads every photo in the background, a few at a time, and can be stopped. What was read is kept, so later suggestions are quick.
- **Your own tags** is a field in the same window: type keywords (commas between) and press Return or Add to put them on the selected photos, one undo step.
- **How many tags** picks Fewer, Balanced or More.

## Rules it keeps

- Only keywords that already exist in your library or keyword list are offered. Never new words, never captions.
- Keywords marked as a person (and anything under them) are never offered. A photo never gets a keyword it already has, or one above it in the tree.
- Settings file `visual-tags-settings.json` has a `skip` list for keywords you never want offered.

## Model

| | |
|---|---|
| Model | LAION CLIP ViT-B/32 (`laion/CLIP-ViT-B-32-laion2B-s34B-b79K`), Hugging Face safetensors. (OpenAI's own repository has no safetensors file, so it can't be used.) |
| Licence | MIT (LAION / OpenCLIP). Fine for a personal GPL build. |
| Download | about 605 MB (f32). Kept in `<config>/models/clip-vit-b32` (or `LIGHTCRAFT_TAGS_DIR`). Not in the repo. |
| Speed (measured) | about 0.2 s per photo on a 4-core CPU, so about 9 hours for 160,000 photos on that CPU. Unmeasured on a Mac (Metal should be much faster). |
| Keyword list | one-off: about 1 to 1.5 minutes on that CPU for about 1000 keywords; kept in memory for the session |
| Stored vectors | `visual-tags.bin` beside the library, about 82 MB for 160,000 photos |

## Honest limits

- The scoring thresholds (Fewer / Balanced / More) are **starting values, not tuned on real photos**. Expect to adjust them.
- The model could not be downloaded in the build environment, so **the download hashes are not pinned yet** and the real weights were never run. Only a small random-weight model of the same shape was tested. The loader checks every tensor name and shape instead.
- To pin the hashes once the model is on your Mac, run in Terminal, one line at a time:
  1. Find the model folder: the Suggest Tags dialog's status (`visualTags.status`, field `dir`) names it. It ends in `models/clip-vit-b32`.
  2. `cd` into it, then run `shasum -a 256 vocab.json merges.txt model.safetensors`
  Send the three results back and they go into `crates/segment/src/tags/files.rs`.
- There is no button inside the Keywording box yet: it pushes the keyword list down and two tests that freeze that panel's layout and tab order fail. Where it goes is a choice for you.
- No automatic run after import yet: select the new photos and press Suggest, or run the library read.

## Commands

`visualTags.status`, `visualTags.enable {on}`, `visualTags.settings {sensitivity?, skip?}`, `visualTags.model.download {acknowledged: true}`, `visualTags.model.cancel`, `visualTags.suggest {ids?, sensitivity?}`, `visualTags.scan {on?, wait?}`, `visualTags.apply {items}`, `visualTags.dismiss {items}`, plus the UI command `photo.suggestTags`.
