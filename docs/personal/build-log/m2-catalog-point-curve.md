# Milestone: M2 catalog point curve

**What works:** already fixed on `main`. A catalog's develop text is read by the same code as an XMP sidecar, so the master
2012 curve (`ToneCurvePV2012`), the red/green/blue curves and the older single `ToneCurve` all reach the curve panel, and a
curve is not reported as unmapped. The existing catalog test only checked exposure, so this PR adds two tests that check the
curve itself (point count, a lifted midpoint, per-channel curves, the older-process curve).

**What doesn't:** nothing failed, so no code changed. Not covered: a curve on a virtual copy or in a snapshot (a virtual
copy goes through the same code; snapshots are only archived, not applied); upstream issue #4915 was not read, since this
thread cannot reach storytold/lightcraft; a real catalog was not tried.

**Next step:** try it with the owner's catalog in M1 and see whether a curve is missing there.
