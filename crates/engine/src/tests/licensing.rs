//! Licensing and archive fields (milestone L1): editing a selection, presets, accession numbers, and what reaches a
//! sidecar and comes back from it.

use lightcraft_meta::{DataMining, ModelRelease, SourceType};
use serde_json::json;

use crate::Session;

fn demo_ids(s: &Session, n: usize) -> Vec<u64> {
    s.catalog.photos().take(n).map(|p| p.id.0).collect()
}

fn meta(s: &Session, id: u64) -> lightcraft_catalog::Meta {
    s.catalog.photo(lightcraft_catalog::PhotoId(id)).unwrap().meta.clone()
}

/// One call fills every licensing field of a selection and is one undo step; each photo's own caption is left alone.
#[test]
fn one_edit_fills_a_selection_and_undoes_in_one_step() {
    let mut s = Session::with_demo();
    let ids = demo_ids(&s, 5);
    s.execute("photo.setMeta", &json!({"ids": [ids[0]], "caption": "Own caption"})).unwrap();
    let undo_before = s.undo.len();
    s.execute(
        "photo.setMeta",
        &json!({
            "ids": ids,
            "licensorName": "Studio", "licensorEmail": "a@example.test", "licensorUrl": "https://example.test",
            "modelRelease": "notApplicable", "propertyRelease": "unlimited", "sourceType": "positiveFilm",
            "rightsLabel": "InC", "dateCertainty": "circa", "objectName": "Print 4", "measurements": "5 x 7 in"
        }),
    )
    .unwrap();
    assert_eq!(s.undo.len(), undo_before + 1, "one undo step");
    for id in &ids {
        let m = meta(&s, *id);
        assert_eq!(
            (m.licensing.licensor_name.as_str(), m.licensing.model_release, m.licensing.source_type),
            ("Studio", ModelRelease::NotApplicable, SourceType::PositiveFilm)
        );
        assert_eq!(lightcraft_meta::rights_label_for_uri(&m.copyright_url).map(|l| l.id), Some("InC"));
        assert_eq!(m.licensing.data_mining, DataMining::AiTrainingProhibited, "the default for a record just switched on");
    }
    assert_eq!(meta(&s, ids[0]).caption, "Own caption");
    s.execute("edit.undo", &json!({})).unwrap();
    assert!(meta(&s, ids[1]).licensing.is_blank());
}

#[test]
fn a_photo_left_alone_has_a_blank_record_and_bad_values_change_nothing() {
    let mut s = Session::with_demo();
    let id = demo_ids(&s, 1)[0];
    s.execute("photo.setMeta", &json!({"ids": [id], "title": "Only a title", "copyrightUrl": ""})).unwrap();
    assert!(meta(&s, id).licensing.is_blank(), "descriptive edits never switch the licensing record on");
    let err = s.execute("photo.setMeta", &json!({"ids": [id], "title": "x", "dataMining": "sometimes"})).unwrap_err();
    assert!(err.to_string().contains("dataMining"), "{err}");
    assert_eq!(meta(&s, id).title, "Only a title");
}

#[test]
fn accession_numbers_follow_the_year_and_group_and_never_change() {
    let mut s = Session::with_demo();
    s.clock = Box::new(|| "2026-12-19T10:00:00Z".to_string());
    let ids = demo_ids(&s, 4);
    let r = s.execute("licensing.assignAccession", &json!({"ids": [ids[0], ids[1]], "group": 3})).unwrap();
    assert_eq!(r["assigned"].as_array().unwrap().len(), 2);
    assert_eq!(meta(&s, ids[0]).licensing.accession, "2026.3.1");
    assert_eq!(meta(&s, ids[1]).licensing.accession, "2026.3.2");
    // a second run numbers on from the highest, skips photos that have one, and a new group starts again
    s.execute("licensing.assignAccession", &json!({"ids": [ids[1], ids[2]], "group": 3})).unwrap();
    s.execute("licensing.assignAccession", &json!({"ids": [ids[3]], "group": 4})).unwrap();
    let numbers: Vec<String> = ids.iter().map(|id| meta(&s, *id).licensing.accession).collect();
    assert_eq!(numbers, ["2026.3.1", "2026.3.2", "2026.3.3", "2026.4.1"]);
    let err = s.execute("photo.setMeta", &json!({"ids": [ids[0]], "accession": "2026.9.9"})).unwrap_err();
    assert!(err.to_string().contains("never changes"), "{err}");
    assert_eq!(meta(&s, ids[0]).licensing.accession, "2026.3.1");
}

/// The three built-in presets apply by name, one of them can be the import preset, and a saved preset replaces one.
#[test]
fn built_in_presets_apply_and_a_saved_one_replaces_them() {
    let mut s = Session::with_demo();
    let id = demo_ids(&s, 1)[0];
    let list = s.execute("metadata.presets", &json!({})).unwrap();
    let names: Vec<&str> = list.as_array().unwrap().iter().filter_map(|p| p["name"].as_str()).collect();
    assert_eq!(names, ["My street work", "Film scan", "Commission"]);
    s.execute("metadata.applyPreset", &json!({"name": "film scan", "ids": [id]})).unwrap();
    let m = meta(&s, id);
    assert_eq!((m.licensing.source_type, m.licensing.date_certainty.id()), (SourceType::NegativeFilm, "year"));
    assert!(s.execute("metadata.deletePreset", &json!({"name": "Film scan"})).is_err(), "a built-in preset is not deleted");
    s.execute("library.preferences", &json!({"import": {"metadataPreset": "Commission"}})).unwrap();
    s.execute("metadata.savePreset", &json!({"name": "Commission", "fields": {"dataMining": "allowed"}})).unwrap();
    let list = s.execute("metadata.presets", &json!({})).unwrap();
    assert_eq!(list.as_array().unwrap().len(), 3, "the saved preset replaced the built-in one");
    assert!(s.execute("metadata.savePreset", &json!({"name": "Bad", "fields": {"modelRelease": "maybe"}})).is_err());
    assert!(s.execute("metadata.savePreset", &json!({"name": "NoNumbers", "fields": {"accession": "2026.1.1"}})).is_err());
}

/// Every field written to the sidecar is read back from it, and the sidecar carries the standard properties.
#[test]
fn the_record_round_trips_through_a_sidecar() {
    let mut s = Session::with_demo();
    s.clock = Box::new(|| "2026-12-19T10:00:00Z".to_string());
    let id = demo_ids(&s, 1)[0];
    s.execute("photo.setMeta", &json!({"ids": [id], "creator": "Ann Maker", "caption": "A corner", "usageTerms": "Ask first"})).unwrap();
    s.execute(
        "photo.setMeta",
        &json!({
            "ids": [id], "rightsLabel": "CC-BY", "licensorName": "Maker Studio", "licensorEmail": "m@example.test", "licensorUrl": "https://m.example.test",
            "modelRelease": "limited", "propertyRelease": "none", "dataMining": "genAiTrainingProhibited", "sourceType": "negativeFilm",
            "dateCertainty": "decade", "objectName": "Corner of 1st", "dateEarliest": "1980", "dateLatest": "1989", "measurements": "4 x 5 in",
            "originalLocation": "Box 12", "condition": "Curled", "source": "City archive", "accessDate": "2026-12-01", "creditLine": ""
        }),
    )
    .unwrap();
    s.execute("licensing.assignAccession", &json!({"ids": [id]})).unwrap();
    let before = meta(&s, id);
    let packet = crate::sidecar::sidecar_packet(s.catalog.photo(lightcraft_catalog::PhotoId(id)).unwrap(), &s.catalog);
    for expect in [
        "<dc:identifier>2026.1.1</dc:identifier>",
        "<photoshop:Credit>Ann Maker / Maker Studio</photoshop:Credit>",
        "Iptc4xmpExt:DigitalSourceType>http://cv.iptc.org/newscodes/digitalsourcetype/negativeFilm<",
        "<plus:LicensorName>Maker Studio</plus:LicensorName>",
        "plus:ModelReleaseStatus>http://ns.useplus.org/ldf/vocab/MR-LMR<",
        "plus:DataMining>http://ns.useplus.org/ldf/vocab/DMI-PROHIBITED-GENAIMLTRAINING<",
        "xmpRights:WebStatement>https://creativecommons.org/licenses/by/4.0/<",
    ] {
        assert!(packet.contains(expect), "{expect} is in the sidecar:\n{packet}");
    }
    // read into a photo with a blank record, as an import does
    let sc = crate::sidecar::parse_sidecar(&packet, crate::crs::Target::Rendered).unwrap();
    let mut other = s.catalog.photo(lightcraft_catalog::PhotoId(id)).unwrap().as_ref().clone();
    other.meta.licensing = Default::default();
    crate::sidecar::merge_into(&mut other, &sc, &[], "now");
    assert_eq!(other.meta.licensing, before.licensing);
    assert_eq!(other.meta.copyright_url, before.copyright_url);
}

/// A record never touched writes none of the standard properties, so another app's `dc:source` is not removed.
#[test]
fn an_untouched_photo_keeps_another_apps_licensing_properties_and_a_touched_one_owns_them() {
    let dir = std::env::temp_dir().join(format!("lc-licensing-merge-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("a.xmp");
    let old = lightcraft_meta::inject_licensing(
        &lightcraft_meta::write_xmp_lc(&lightcraft_meta::Metadata::default(), &[]),
        "   <dc:source>Their source</dc:source>\n   <plus:DataMining>http://ns.useplus.org/ldf/vocab/DMI-ALLOWED</plus:DataMining>\n",
    );
    std::fs::write(&path, &old).unwrap();
    let mut s = Session::with_demo();
    let id = demo_ids(&s, 1)[0];
    let untouched = crate::sidecar::sidecar_packet(s.catalog.photo(lightcraft_catalog::PhotoId(id)).unwrap(), &s.catalog);
    let merged = crate::sidecar::merge_for_test(&path, untouched, false);
    assert!(merged.contains("Their source") && merged.contains("DMI-ALLOWED"), "{merged}");
    s.execute("photo.setMeta", &json!({"ids": [id], "dataMining": "prohibited"})).unwrap();
    let touched = crate::sidecar::sidecar_packet(s.catalog.photo(lightcraft_catalog::PhotoId(id)).unwrap(), &s.catalog);
    let merged = crate::sidecar::merge_for_test(&path, touched, true);
    assert!(!merged.contains("Their source") && !merged.contains("DMI-ALLOWED") && merged.contains("DMI-PROHIBITED<"), "{merged}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ready_check_counts_what_photos_lack() {
    let mut s = Session::with_demo();
    let ids = demo_ids(&s, 3);
    s.execute(
        "photo.setMeta",
        &json!({"ids": [ids[0]], "caption": "c", "keywords": ["k"], "modelRelease": "notApplicable", "propertyRelease": "notApplicable"}),
    )
    .unwrap();
    let r = s.execute("licensing.readyCheck", &json!({"ids": ids})).unwrap();
    assert_eq!(r["photos"], 3);
    assert_eq!(r["ready"], 1);
    assert_eq!(r["missing"]["modelRelease"], 2);
    assert_eq!(r["missing"]["caption"], 2);
}
