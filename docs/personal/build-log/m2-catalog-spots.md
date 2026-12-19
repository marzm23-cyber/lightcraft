# Milestone: M2 catalog heal and clone spots

**What works:** a catalog's develop settings write heal and clone spots as `RetouchInfo` tables. The importer used to
skip them (they were not even reported as spots). Now each table becomes a spot: heal or clone, centre, size, opacity and
an explicit source. A test with a heal and a clone spot guards it. `.lrtemplate` presets share this reader, so a template
that carries spots would now apply them.

**What doesn't:** written from scratch, not a copy of upstream PR #4176 (this thread cannot read upstream), so it may differ
from it. Only the `RetouchInfo` table form is tested; a catalog's `RetouchAreas` form is read through the same path as XMP
but is untested. Feather and the removal method are ours. Not tried on a real catalog.

**Next step:** check with the owner's catalog that spots land where Lightroom puts them, and compare with #4176 when
upstream can be read; drop this if #4176 covers more.
