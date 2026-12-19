//! Suggest Tags in the app: nothing is downloaded before the user agrees, the photos are read on a worker thread, and
//! the keywords offered are added only when approved (one step that Undo takes back).

use std::sync::Arc;
use std::time::Duration;

use lightcraft_catalog::{Op, Photo, PhotoId, Source};
use lightcraft_engine::visual_tags::model::TagModel;
use lightcraft_raster::Rgb32f;
use serde_json::json;

use crate::headless::Headless;
use crate::state::Dialog;
use crate::{LightcraftApp, Services};

/// A model that only knows the colours red and green: a picture's vector points at its colour, and so does a word.
struct Colours;

fn unit(v: [f32; 2]) -> Vec<f32> {
    let n = (v[0] * v[0] + v[1] * v[1]).sqrt().max(1e-6);
    vec![v[0] / n, v[1] / n]
}

impl TagModel for Colours {
    fn id(&self) -> String {
        "stub-colours".into()
    }

    fn embed_image(&self, rgb: &[f32], _: usize, _: usize) -> Result<Vec<f32>, String> {
        let n = (rgb.len() / 3).max(1) as f32;
        let (mut r, mut g) = (0.0, 0.0);
        for px in rgb.as_chunks::<3>().0 {
            r += px[0] / n;
            g += px[1] / n;
        }
        Ok(unit([r, g]))
    }

    fn embed_texts(&self, texts: &[&str]) -> Result<Vec<Vec<f32>>, String> {
        Ok(texts.iter().map(|t| if t.to_lowercase().contains("red") { unit([1.0, 0.0]) } else { unit([0.0, 1.0]) }).collect())
    }
}

fn app() -> Headless {
    let mut app = LightcraftApp::new(lightcraft_engine::Session::new(), Services { png: None, ..Default::default() });
    // (the third photo has the two words, which is what the keyword list is made of)
    for (i, name) in ["red1", "green2", "red3"].into_iter().enumerate() {
        let mut p = Photo::new(
            PhotoId(i as u64 + 1),
            Source::File { path: format!("/p/{name}.jpg") },
            &format!("{name}.jpg"),
            "JPEG",
            64,
            64,
            "2026-01-01T00:00:00",
        );
        if i == 2 {
            p.meta.keywords = vec!["Red".into(), "Green".into()];
        }
        app.session.catalog.apply(Op::AddPhoto { photo: Box::new(p) }).unwrap();
    }
    app.session.media.file_loader = Some(Arc::new(|path: &str, _, _| {
        let c = if path.contains("red") { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] };
        Ok((Rgb32f::from_fn(64, 64, |_, _| c), Default::default()))
    }));
    app.session.visual_tags.use_model(Arc::new(Colours));
    Headless::new(app, [1200.0, 800.0], 1.0)
}

fn keywords(h: &Headless, id: u64) -> Vec<String> {
    h.app.session.catalog.photo(PhotoId(id)).map(|p| p.meta.keywords.clone()).unwrap_or_default()
}

#[test]
fn nothing_is_downloaded_before_the_box_is_ticked() {
    let mut h = app();
    // the model is not here and the feature is off
    h.app.session.visual_tags.set_dir(Some(std::env::temp_dir().join("lightcraft-no-such-tag-model")));
    h.app.run("photo.suggestTags", json!({})).unwrap();
    assert!(matches!(h.app.ui.dialog, Some(Dialog::SuggestTags)));
    assert!(!crate::suggest_tags::can_confirm(&h.app), "the download waits for the box");
    assert!(crate::suggest_tags::confirm(&mut h.app).is_err());
    assert!(!h.app.session.visual_tags.enabled(), "a refused confirm leaves the feature off");
    assert!(!crate::suggest_tags::ok_label(&h.app).is_empty(), "the button says what it does");
}

#[test]
fn suggestions_wait_for_approval_and_one_undo_takes_them_back() {
    let mut h = app();
    h.app.run("visualTags.enable", json!({"on": true})).unwrap();
    h.app.session.selection.ids = vec![PhotoId(1), PhotoId(2)];
    h.app.run("photo.suggestTags", json!({})).unwrap();
    let listed = h.step_until(Duration::from_secs(60), |h| h.app.caches.suggest_tags_len() == 2);
    assert!(listed, "both photos get a suggestion");
    assert!(keywords(&h, 1).is_empty() && keywords(&h, 2).is_empty(), "nothing is added by itself");
    assert!(crate::suggest_tags::can_confirm(&h.app));
    crate::suggest_tags::confirm(&mut h.app).unwrap();
    assert_eq!(keywords(&h, 1), ["Red"]);
    assert_eq!(keywords(&h, 2), ["Green"]);
    h.app.run("edit.undo", json!({})).unwrap();
    assert!(keywords(&h, 1).is_empty() && keywords(&h, 2).is_empty(), "approving a batch is one undo step");
}
