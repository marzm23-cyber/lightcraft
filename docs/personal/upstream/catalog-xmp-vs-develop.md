# Note: catalog edit versus XMP sidecar (upstream #3750)

Fork behaviour chosen by the owner: the catalog wins. A plain import used to keep the sidecar's settings for a new photo;
`keep_develop` in `crates/engine/src/lightroom_catalog.rs` now excludes photos the run just added. Upstream may prefer
another rule, so check #3750 before sending anything.
