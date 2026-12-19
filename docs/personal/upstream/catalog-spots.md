# Note: catalog heal and clone spots (upstream #4176)

Fork-only, written without reading #4176. `lua_settings_props` (`preset_import.rs`) now keeps the retouch containers, and
`legacy_spot` (`crs_masks.rs`) reads a struct as well as a text line. Compare with #4176 before sending anything upstream.
