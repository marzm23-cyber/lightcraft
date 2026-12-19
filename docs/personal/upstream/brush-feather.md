# Note: brush feather and erasures (upstream #3194)

`main` already maps `CenterWeight` to feather and `MaskValue` <= 0 to an erase stroke. Added only a test for the erase
and hard-brush cases. Nothing to send upstream unless #3194 covers something `main` lacks.
