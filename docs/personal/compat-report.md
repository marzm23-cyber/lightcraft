# M1 compatibility report

**Date:** 2026-12-18. **Base:** fork `main` (upstream `4ae55be5e` plus the fork rules). Built and run on a Linux cloud machine, CPU rendering only. Counts and field names only; no file names or contents.

## Summary
- **5 raw photos, 2 cameras (Ricoh GR III and GR IIIx), all DNG.** All 5 imported. Both cameras are `verified` in `docs/raw/coverage.tsv`.
- **The photos carry their Lightroom edit settings inside the DNG.** LightCraft read all 5 sets (`sidecars: 5`), so no catalog was needed.
- **Biggest gap: Lightroom's black-and-white `Look` is not applied.** All 5 Lightroom JPEGs are black and white (saturation 0.00). LightCraft rendered all 5 in colour. Switching LightCraft to its black-and-white treatment cut the mean colour difference by 3 to 10 times on the 4 comparable photos (table 4).
- **Second gap: a tilted crop (32 degrees) came out very different** on 1 of 5 photos, so that photo could not be compared.
- **Not tested, nothing provided:** profiles (0 files), catalog (0 files), and the profile order check.
- LightCraft's unmapped report names 4 fields on every photo and 2 on the 1 preset.

## 1. Cameras and import
| Camera | Photos | Coverage class | Imported | Failed |
| --- | --- | --- | --- | --- |
| Ricoh GR IIIx | 3 | verified | 3 | 0 |
| Ricoh GR III | 2 | verified | 2 | 0 |

Decoded from sensor data or preview only, and which colour source was used: not checked in this run.

## 2. Presets
| Item | Count |
| --- | --- |
| Preset files | 1 |
| Imported (dry run) | 1 |
| Failed | 0 |
| Mask effects | 0 |
| Dividers | 0 |

| Unmapped field | Presets hit |
| --- | --- |
| `CameraProfile` | 1 |
| `Look` | 1 |

The real (not dry) import was not run; the dry run reads the same data.

## 3. Profiles
0 files provided. Not run.

## 4. Photo settings and render check
Unmapped on the photos' own settings: `ColorVariance`, `Glow`, `Look`, `ReshapeAmount`, on 5 of 5 photos.

Each photo was rendered in LightCraft from its embedded settings (sRGB JPEG, long edge 2048) and compared with the Lightroom JPEG using `personal/lc-compare` (both shrunk to 512 px, CIEDE2000; a mean around 1 is a close match, above 5 is clearly different).

| Photo | Lightroom export | As imported: mean / 95th | With black-and-white treatment: mean / 95th |
| --- | --- | --- | --- |
| A | black and white | 24.5 / 32.9 | 7.9 / 21.1 |
| B | black and white | not comparable (crop) | not comparable (crop) |
| C | black and white | 14.5 / 25.2 | 3.1 / 6.7 |
| D | black and white | 9.3 / 18.7 | 4.0 / 10.2 |
| E | black and white | 2.0 / 8.9 | 0.2 / 0.6 |

Notes:
- The black-and-white column used LightCraft's own treatment switch on top of the imported settings. It shows the missing step is the black-and-white `Look`. It does not prove that `Look` carries nothing else.
- Photo B has a 32 degree crop angle. LightCraft produced a narrow strip where Lightroom produced a full-width frame, so the aspect ratios differ and the tool refused to compare them.
- Side-by-side images were saved outside the repo only.

## 5. Profile order check
Not run: no profile was provided.

## 6. Catalog
Not run: 0 `.lrcat` files provided. The only Lightroom library on the machine is the cloud kind, which this importer does not read.

## Gaps ranked
| # | Gap | Hits | Files a fix would likely touch |
| --- | --- | --- | --- |
| 1 | `Look` (and `CameraProfile` on the preset) not applied, so black-and-white looks render in colour | 5 of 5 photos, 1 of 1 preset | `crates/engine/src/crs.rs`, `crates/engine/src/crs/registry.rs`, `crates/pipeline/src/finish.rs` |
| 2 | Tilted crop (`CropAngle` about 32 degrees) gives a different frame | 1 of 5 photos | `crates/engine/src/crs.rs` (crop mapping) |
| 3 | `Glow`, `ColorVariance`, `ReshapeAmount` unmapped; effect on the picture not measured | 5 of 5 photos | `crates/engine/src/crs/registry.rs` |

## Not done
Profiles, catalog, and the profile order check (nothing to test). Colour source per file. The `cargo xtask ci --quick` run is reported in the PR.
