//! Suggested tags with a stand-in model that only knows three colours: a picture's vector points at its colour, and so
//! does the word "red", "green" or "blue". That is enough to check everything around the model: what is offered, what
//! is never offered, what is written only after approval, and what is remembered.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use lightcraft_catalog::keywords::KeywordInfo;
use lightcraft_catalog::{Op, Photo, PhotoId, Source};
use lightcraft_raster::Rgb32f;
use serde_json::json;

use super::TagModel;
use crate::Session;

/// Counts what it is asked, so a test can say "not read again".
#[derive(Default)]
struct Colours {
    pictures: AtomicUsize,
    texts: AtomicUsize,
}

fn unit(v: [f32; 3]) -> Vec<f32> {
    let n = v.iter().map(|a| a * a).sum::<f32>().sqrt();
    v.iter().map(|a| a / n).collect()
}

impl TagModel for Colours {
    fn id(&self) -> String {
        "stub-colours".into()
    }

    fn embed_image(&self, rgb: &[f32], _: usize, _: usize) -> Result<Vec<f32>, String> {
        self.pictures.fetch_add(1, Ordering::SeqCst);
        let n = (rgb.len() / 3).max(1) as f32;
        let mut m = [0f32; 3];
        for px in rgb.as_chunks::<3>().0 {
            m.iter_mut().zip(px).for_each(|(a, b)| *a += b / n);
        }
        if m.iter().all(|v| *v < 1e-4) {
            return Err("a black picture".into());
        }
        Ok(unit(m))
    }

    fn embed_texts(&self, texts: &[&str]) -> Result<Vec<Vec<f32>>, String> {
        self.texts.fetch_add(texts.len(), Ordering::SeqCst);
        Ok(texts
            .iter()
            .map(|t| {
                let t = t.to_lowercase();
                if t.contains("red") {
                    unit([1.0, 0.0, 0.0])
                } else if t.contains("green") {
                    unit([0.0, 1.0, 0.0])
                } else if t.contains("blue") {
                    unit([0.0, 0.0, 1.0])
                } else {
                    unit([1.0, 1.0, 1.0])
                }
            })
            .collect())
    }
}

/// Photos `/p/<name>.jpg` whose colour is in their name, each with the keywords given; the stand-in model, on.
fn session(photos: &[(&str, &[&str])]) -> (Session, Arc<Colours>) {
    let mut s = Session::new();
    for (i, (name, keywords)) in photos.iter().enumerate() {
        let mut p = Photo::new(
            PhotoId(i as u64 + 1),
            Source::File { path: format!("/p/{name}.jpg") },
            &format!("{name}.jpg"),
            "JPEG",
            64,
            64,
            "2026-01-01T00:00:00",
        );
        p.meta.keywords = keywords.iter().map(|k| k.to_string()).collect();
        s.catalog.apply(Op::AddPhoto { photo: Box::new(p) }).unwrap();
    }
    s.media.file_loader = Some(Arc::new(|path: &str, _, _| {
        let c = if path.contains("red") {
            [1.0, 0.0, 0.0]
        } else if path.contains("green") {
            [0.0, 1.0, 0.0]
        } else if path.contains("blue") {
            [0.0, 0.0, 1.0]
        } else if path.contains("black") {
            [0.0, 0.0, 0.0]
        } else {
            return Err(format!("{path}: gone"));
        };
        Ok((Rgb32f::from_fn(64, 64, |_, _| c), Default::default()))
    }));
    let model = Arc::new(Colours::default());
    s.visual_tags.use_model(model.clone());
    s.visual_tags.update_settings(|st| st.enabled = true).unwrap();
    (s, model)
}

fn names(r: &serde_json::Value, id: u64) -> Vec<String> {
    r["photos"]
        .as_array()
        .and_then(|a| a.iter().find(|p| p["id"] == id))
        .map(|p| p["suggestions"].as_array().unwrap().iter().map(|s| s["keyword"].as_str().unwrap().to_string()).collect())
        .unwrap_or_default()
}

/// Three photos, and photo 4 that has the three colour words to give the list its vocabulary.
fn colours() -> (Session, Arc<Colours>) {
    session(&[("red1", &[]), ("green2", &[]), ("blue3", &[]), ("red4", &["Red", "Green", "Blue"])])
}

#[test]
fn it_is_off_until_turned_on_and_nothing_loads_then() {
    let (mut s, model) = colours();
    s.visual_tags.update_settings(|st| st.enabled = false).unwrap();
    let e = s.execute("visualTags.suggest", &json!({"ids": [1]})).unwrap_err().to_string();
    assert!(e.contains("off"), "{e}");
    assert!(s.tags_plan(&[PhotoId(1)]).is_err());
    assert!(s.tags_scan_start().is_err());
    assert_eq!((model.pictures.load(Ordering::SeqCst), model.texts.load(Ordering::SeqCst)), (0, 0), "the model was never asked");
    let status = s.execute("visualTags.status", &json!({})).unwrap();
    assert_eq!(status["enabled"], false);
}

#[test]
fn a_photo_is_offered_the_words_for_what_is_in_it_and_nothing_is_written() {
    let (mut s, _) = colours();
    let r = s.execute("visualTags.suggest", &json!({"ids": [1, 2, 3]})).unwrap();
    assert_eq!(names(&r, 1), ["Red"]);
    assert_eq!(names(&r, 2), ["Green"]);
    assert_eq!(names(&r, 3), ["Blue"]);
    assert!(s.catalog.photo(PhotoId(1)).unwrap().meta.keywords.is_empty(), "suggesting writes nothing");
    assert_eq!(s.undo.len(), 0, "nothing to undo: nothing was done");
}

#[test]
fn it_only_offers_words_the_user_has_and_never_one_the_photo_has_or_a_person() {
    let (mut s, _) = session(&[("red1", &["Green"]), ("words2", &["Red", "Green", "Blue", "Red Ann"])]);
    s.catalog
        .apply(Op::SetKeyword { path: "Red Ann".into(), info: Some(serde_json::from_str::<KeywordInfo>(r#"{"person": true}"#).unwrap()) })
        .unwrap();
    let r = s.execute("visualTags.suggest", &json!({"ids": [1], "sensitivity": "more"})).unwrap();
    let got = names(&r, 1);
    assert!(got.contains(&"Red".to_string()));
    assert!(!got.iter().any(|k| k == "Red Ann"), "a person is never suggested, though the word matches: {got:?}");
    assert!(!got.iter().any(|k| k.contains("Quartz")), "a word nobody listed can't come up");
    // the photo has Green already: not offered again whatever it scores
    let s2 = names(&s.execute("visualTags.suggest", &json!({"ids": [1], "sensitivity": "more"})).unwrap(), 1);
    assert!(!s2.contains(&"Green".to_string()));
}

#[test]
fn a_keyword_the_user_said_never_to_suggest_is_left_out() {
    let (mut s, _) = colours();
    s.execute("visualTags.settings", &json!({"skip": ["red"]})).unwrap();
    let r = s.execute("visualTags.suggest", &json!({"ids": [1]})).unwrap();
    // (a word left out of the list leaves the others as they were, so what is left may still score)
    assert!(!names(&r, 1).contains(&"Red".to_string()), "{r}");
    assert_eq!(s.execute("visualTags.status", &json!({})).unwrap()["skip"], json!(["red"]));
}

#[test]
fn each_photo_is_read_once_and_each_word_embedded_once() {
    let (mut s, model) = colours();
    s.execute("visualTags.suggest", &json!({"ids": [1, 2, 3, 4]})).unwrap();
    let (pictures, texts) = (model.pictures.load(Ordering::SeqCst), model.texts.load(Ordering::SeqCst));
    assert_eq!(pictures, 4);
    assert!(texts >= 6, "three words, two prompts each");
    // asking again, with another sensitivity, and after the keyword list grew by one word: only the new word is embedded
    s.execute("visualTags.suggest", &json!({"ids": [1, 2, 3, 4], "sensitivity": "fewer"})).unwrap();
    s.execute("photo.setMeta", &json!({"ids": [4], "addKeywords": ["Sunset"]})).unwrap();
    s.execute("visualTags.suggest", &json!({"ids": [1, 2, 3, 4]})).unwrap();
    assert_eq!(model.pictures.load(Ordering::SeqCst), pictures, "no photo read twice");
    assert_eq!(model.texts.load(Ordering::SeqCst), texts + 2, "the one new word, two prompts");
}

#[test]
fn a_photo_that_cannot_be_read_is_reported_and_not_tried_again() {
    let (mut s, model) = session(&[("red1", &[]), ("black2", &[]), ("missing3", &[]), ("words4", &["Red"])]);
    let r = s.execute("visualTags.suggest", &json!({"ids": [1, 2, 3]})).unwrap();
    assert_eq!(names(&r, 1), ["Red"]);
    assert_eq!(r["unread"], json!([2, 3]), "the black one the model refused, the missing file");
    let before = model.pictures.load(Ordering::SeqCst);
    s.execute("visualTags.suggest", &json!({"ids": [2, 3]})).unwrap();
    assert_eq!(model.pictures.load(Ordering::SeqCst), before, "not tried again");
}

#[test]
fn approving_adds_only_listed_keywords_in_one_step_and_undo_takes_it_back() {
    let (mut s, _) = colours();
    let r = s
        .execute(
            "visualTags.apply",
            &json!({"items": [{"id": 1, "keywords": ["red", "Nonsense"]}, {"id": 2, "keywords": ["Green"]}, {"id": 3, "keywords": []}]}),
        )
        .unwrap();
    assert_eq!(r["changed"], 2);
    assert_eq!(s.catalog.photo(PhotoId(1)).unwrap().meta.keywords, ["Red"], "spelled as the list has it; the unknown word is left out");
    assert_eq!(s.catalog.photo(PhotoId(2)).unwrap().meta.keywords, ["Green"]);
    s.execute("edit.undo", &json!({})).unwrap();
    assert!(
        s.catalog.photo(PhotoId(1)).unwrap().meta.keywords.is_empty() && s.catalog.photo(PhotoId(2)).unwrap().meta.keywords.is_empty(),
        "one undo"
    );
    // an approved word is no longer offered
    s.execute("visualTags.apply", &json!({"items": [{"id": 1, "keywords": ["Red"]}]})).unwrap();
    assert!(names(&s.execute("visualTags.suggest", &json!({"ids": [1]})).unwrap(), 1).is_empty());
}

#[test]
fn a_suggestion_turned_down_does_not_come_back_for_that_photo_only() {
    let (mut s, _) = session(&[("red1", &[]), ("red2", &[]), ("words3", &["Red"])]);
    assert_eq!(names(&s.execute("visualTags.suggest", &json!({"ids": [1, 2]})).unwrap(), 1), ["Red"]);
    s.execute("visualTags.dismiss", &json!({"items": [{"id": 1, "keywords": ["Red"]}]})).unwrap();
    let r = s.execute("visualTags.suggest", &json!({"ids": [1, 2]})).unwrap();
    assert!(names(&r, 1).is_empty());
    assert_eq!(names(&r, 2), ["Red"]);
}

#[test]
fn reading_the_library_goes_on_in_the_background_and_leaves_one_row_that_can_stop() {
    let names: Vec<String> = (0..40).map(|i| format!("red{i}")).collect();
    let photos: Vec<(&str, &[&str])> = names.iter().map(|n| (n.as_str(), &[][..])).collect();
    let (mut s, model) = session(&photos);
    let total = s.tags_scan_start().unwrap();
    assert_eq!(total, 40);
    assert!(s.activity.list().iter().any(|r| r.kind == super::KIND), "a row in the activity stack");
    assert!(s.tags_scan_start().is_err(), "one run at a time");
    s.tags_scan_wait();
    assert_eq!(model.pictures.load(Ordering::SeqCst), 40);
    assert!(s.activity.list().iter().all(|r| r.kind != super::KIND), "the row goes with the run");
    let st = s.execute("visualTags.status", &json!({})).unwrap();
    assert_eq!(st["photosRead"], 40);
    assert_eq!(st["lastScan"]["read"], 40);
    // nothing left to read
    assert_eq!(s.tags_scan_start().unwrap(), 0);
    s.tags_scan_wait();
}

#[test]
fn a_stopped_run_keeps_what_it_read_and_the_next_one_reads_the_rest() {
    let names: Vec<String> = (0..64).map(|i| format!("green{i}")).collect();
    let photos: Vec<(&str, &[&str])> = names.iter().map(|n| (n.as_str(), &[][..])).collect();
    let (mut s, _) = session(&photos);
    s.tags_scan_start().unwrap();
    // let the first step finish, then stop
    while s.visual_tags.store.is_empty() {
        s.tags_tick();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(s.tags_scan_stop());
    s.tags_scan_wait();
    let read = s.visual_tags.store.len();
    assert!((1..64).contains(&read), "stopped along the way: {read}");
    assert_eq!(s.visual_tags.last_scan().map(|r| r.stopped), Some(true));
    assert_eq!(s.tags_scan_start().unwrap(), 64 - read);
    s.tags_scan_wait();
    assert_eq!(s.visual_tags.store.len(), 64);
}

#[test]
fn the_model_is_not_downloaded_without_a_yes() {
    let (mut s, _) = colours();
    let e = s.execute("visualTags.model.download", &json!({})).unwrap_err().to_string();
    assert!(e.contains("acknowledged"), "{e}");
}

#[test]
fn a_model_that_will_not_load_is_a_message_not_a_crash() {
    let (mut s, _) = colours();
    s.visual_tags.set_dir(Some(std::env::temp_dir().join("lc-no-such-tag-model")));
    let e = s.execute("visualTags.suggest", &json!({"ids": [1]})).unwrap_err().to_string();
    assert!(e.contains("not installed"), "{e}");
}
