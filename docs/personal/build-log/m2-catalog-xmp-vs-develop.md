# Milestone: M2 catalog edit versus XMP sidecar

**What works:** when a photo Lightroom has edited is added by a catalog import and also has an XMP sidecar, the catalog's
develop settings now win over the sidecar's. Before, a plain import kept the sidecar's edit and skipped the catalog's
(only `updateExisting` applied the catalog's). The import report has a new count, `catalogOverSidecar`, for photos where
this happened. Chosen by the owner: the catalog always wins.

**What doesn't:** there is no "newer file wins" rule; Lightroom's real rule was not checked (no Adobe files read) and the
catalog has no usable edit time. Not tried on a real catalog. Photos already in the library keep their own edits as before.

**Next step:** compare against the owner's catalog and sidecars in M1, and see whether any photo needs the sidecar instead.
