# Draft for upstream: licensing and archive fields

Not sent anywhere. The fork added the Licensing and archive section (L1). If upstream wants any of it, the parts that are not personal are:

- `crates/meta/src/licensing.rs`: a licensing record (PLUS licensor, releases, data mining, IPTC digital source type, accession number and archive fields), the RightsStatements.org and Creative Commons label list, and writing it into an XMP packet.
- `photo.setMeta` taking the licensing keys, and `licensing.assignAccession` and `licensing.readyCheck`.

Open question for upstream: `craft-metadata` writes only the standard properties it knows; the PLUS properties are inserted after the packet is written (`inject_licensing`). Moving that into craft-libs would remove the string insertion.
