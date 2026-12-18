# Milestone: M2 brush feather and erasures

**What works:** the fork's `main` already reads a Lightroom brush's feather (from `CenterWeight`, as hardness) and its
erasures (`MaskValue` 0 or below) in `crates/engine/src/crs_masks.rs`, and renders the stroke edge by process V16. So the
gap is already closed on `main`. This PR adds the one missing guard: a test that an erase stroke is read as an erase and
that a fully hard brush is less feathered than a soft one.

**What doesn't:** upstream PR #3194 was not cherry-picked. This thread cannot read the upstream repository, and its goal
is already met on `main`. Not checked: how this compares with #3194's own diff.

**Next step:** when the owner can reach upstream, compare #3194 with `main`; if it has more, cherry-pick it in its own PR.
