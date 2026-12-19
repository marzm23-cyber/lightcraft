# Draft: map lens-profile strengths and CA fringe fields on import

Not opened upstream. Maps `LensProfileDistortionScale`, `LensProfileVignettingScale`, `ChromaticAberrationR` and
`ChromaticAberrationB` to the existing optics controls, and keeps `LensProfileChromaticAberrationScale`, `LookName` and
`MoireFilter` reported (no matching control). Touches `crates/engine/src/crs.rs`, `crs/registry.rs`, `crs/tests.rs`,
`docs/xmp-interop.md`. May conflict with the `crs.rs` rewrites in #4614 and #4831.
