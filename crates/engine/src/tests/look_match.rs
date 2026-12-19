//! Match Look to Hero (`develop.matchLook`): the hero's look and tone reach the other photos, their crops stay their
//! own, and each photo can be taken back alone.

use lightcraft_catalog::PhotoId;
use lightcraft_geom::{CropGeometry, Rect};
use serde_json::json;

use crate::Session;
use crate::look_match::Tone;
use crate::media::SourceLevel;

/// A grey ramp scaled by `level`: a source as bright as `level` says.
fn ramp(level: f32) -> std::sync::Arc<lightcraft_raster::Rgb32f> {
    let mut img = lightcraft_raster::Rgb32f::new(48, 32);
    for (i, px) in img.data.iter_mut().enumerate() {
        let v = (0.05 + 0.9 * ((i % 48) as f32 / 48.0)) * level;
        *px = [v, v, v];
    }
    std::sync::Arc::new(img)
}

/// Give `id` that ramp as its source.
fn lit(s: &mut Session, id: PhotoId, level: f32) {
    let img = ramp(level);
    let info = lightcraft_pipeline::SourceInfo::default();
    s.media.insert_with_info(id, SourceLevel::Thumb, img.clone(), info.clone());
    s.media.insert_with_info(id, SourceLevel::Preview, img, info);
}

fn tone(s: &Session, id: PhotoId, level: f32) -> Tone {
    let src = ramp(level);
    let req = lightcraft_pipeline::RenderRequest::fit(128, 128);
    let d = s.develop_of(id).unwrap();
    Tone::of(&lightcraft_pipeline::render(&src, &Default::default(), &d, &req).histogram).expect("pixels")
}

fn set(s: &mut Session, id: PhotoId, f: impl FnOnce(&mut lightcraft_develop::DevelopSettings)) {
    let mut d = (*s.develop_of(id).unwrap()).clone();
    f(&mut d);
    s.catalog.apply(lightcraft_catalog::Op::SetDevelop { id, settings: std::sync::Arc::new(d), label: "x".into(), edited: None }).unwrap();
}

#[test]
fn a_dark_photo_takes_the_heros_look_and_tone_and_keeps_its_own_crop() {
    let mut s = Session::with_demo();
    let ids: Vec<PhotoId> = s.visible_cloned().into_iter().take(3).collect();
    let (hero, a, b) = (ids[0], ids[1], ids[2]);
    lit(&mut s, hero, 1.0);
    lit(&mut s, a, 0.35);
    lit(&mut s, b, 0.35);
    set(&mut s, hero, |d| {
        d.light.contrast = 30.0;
        d.color.saturation = 12.0;
    });
    let own = CropGeometry { rect: Rect { x0: 0.1, y0: 0.1, x1: 0.6, y1: 0.6 }, angle: 0.0 };
    set(&mut s, a, |d| d.crop.geometry = own);
    s.execute("library.select", &json!({"ids": [hero.0, a.0, b.0], "active": hero.0})).unwrap();

    let gap_before = (tone(&s, a, 0.35).mid - tone(&s, hero, 1.0).mid).abs();
    let r = s.execute("develop.matchLook", &json!({})).unwrap();
    assert_eq!(r["changed"], 2, "{r}");

    // the look came over, the framing did not
    assert_eq!(s.develop_of(a).unwrap().color.saturation, 12.0);
    assert_eq!(s.develop_of(a).unwrap().crop.geometry, own, "crop stays its own");
    assert!(s.develop_of(b).unwrap().crop.geometry.is_identity());
    // and the tone moved toward the hero's
    let gap_after = (tone(&s, b, 0.35).mid - tone(&s, hero, 1.0).mid).abs();
    assert!(gap_after < gap_before, "{gap_after} < {gap_before}");
    assert!(s.develop_of(b).unwrap().light.exposure > 0.0, "a darker photo is lifted");
}

#[test]
fn one_photo_can_be_taken_back_and_one_edited_since_is_left_alone() {
    let mut s = Session::with_demo();
    let ids: Vec<PhotoId> = s.visible_cloned().into_iter().take(3).collect();
    let (hero, a, b) = (ids[0], ids[1], ids[2]);
    for (id, l) in [(hero, 1.0), (a, 0.4), (b, 0.4)] {
        lit(&mut s, id, l);
    }
    s.execute("library.select", &json!({"ids": [hero.0, a.0, b.0], "active": hero.0})).unwrap();
    s.execute("develop.matchLook", &json!({})).unwrap();
    assert!(s.develop_of(a).unwrap().light.exposure != 0.0);

    set(&mut s, b, |d| d.light.shadows = 40.0);
    let r = s.execute("develop.matchLookUndo", &json!({"ids": [a.0, b.0]})).unwrap();
    assert_eq!(r["restored"], 1, "{r}");
    assert_eq!(s.develop_of(a).unwrap().light.exposure, 0.0, "back to what it had");
    assert!(s.develop_of(b).unwrap().light.shadows == 40.0 && s.develop_of(b).unwrap().light.exposure != 0.0, "left alone");
}

#[test]
fn the_hero_alone_is_refused_not_silently_done() {
    let mut s = Session::with_demo();
    let hero = s.visible_cloned()[0];
    lit(&mut s, hero, 1.0);
    s.execute("library.select", &json!({"ids": [hero.0], "active": hero.0})).unwrap();
    assert!(s.execute("develop.matchLook", &json!({})).is_err());
}
