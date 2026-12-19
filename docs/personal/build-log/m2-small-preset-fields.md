# Milestone: M2 small preset fields

**What works:** a preset or sidecar's `LensProfileDistortionScale` and `LensProfileVignettingScale` now set the profile
distortion and vignetting strengths (`optics.profile_distortion`, `optics.profile_vignetting`), and
`ChromaticAberrationR` / `ChromaticAberrationB` set the Red/Cyan and Blue/Yellow fringe sliders (`optics.ca_red`,
`optics.ca_blue`). They no longer show in the unmapped report. A test per group guards it.

**What doesn't:** `LensProfileChromaticAberrationScale` (the profile has no CA strength control), `LookName` (a name
with no rendering data) and `MoireFilter` (no moire control) stay in the unmapped report. The fringe sliders are matched
to Lightroom's fields by name; they are not measured against Lightroom. Open upstream PRs #4614 and #4831 rewrite
`crs.rs`, so this diff is small on purpose.

**Next step:** measure the fringe sign against a Lightroom render when the owner has a photo with those values.
