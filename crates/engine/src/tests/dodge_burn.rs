//! Dodge and burn by brightness through the commands: the mask it makes, painting it on, editing it, and bad input.

use lightcraft_develop::{MaskOp, MaskShape};
use serde_json::json;

use crate::Session;

fn masks(s: &Session) -> Vec<lightcraft_develop::Mask> {
    s.develop_of(s.active().unwrap()).unwrap().masks.clone()
}

#[test]
fn burn_makes_a_band_mask_and_selects_it() {
    let mut s = Session::with_demo();
    let out = s.execute("dodgeBurn.add", &json!({"band": 7, "bands": 7, "amount": -1.0})).unwrap();
    let m = masks(&s).pop().unwrap();
    assert_eq!(out["id"], m.id);
    assert_eq!(s.active_mask, Some(m.id));
    assert_eq!(m.adjust.exposure, -1.0);
    assert!(m.name.starts_with("Burn"), "{}", m.name);
    assert_eq!(m.components.len(), 1);
    assert!(matches!(m.components[0].shape, MaskShape::LuminanceRange { .. }));
    // the band reaches the top of the brightness scale and starts well above the middle
    let (lo, hi) = match m.components[0].shape {
        MaskShape::LuminanceRange { lo, hi, .. } => (lo, hi),
        _ => (f64::NAN, f64::NAN),
    };
    assert!(lo > 0.7 && hi >= 1.0);
    assert_eq!(out["name"], "Bright highlights");
}

#[test]
fn dodge_and_burn_differ_by_the_sign_of_the_amount() {
    let mut s = Session::with_demo();
    s.execute("dodgeBurn.add", &json!({"band": 2, "amount": 0.8})).unwrap();
    s.execute("dodgeBurn.add", &json!({"band": 2, "amount": -0.8})).unwrap();
    let m = masks(&s);
    assert!(m[0].name.starts_with("Dodge") && m[0].adjust.exposure > 0.0);
    assert!(m[1].name.starts_with("Burn") && m[1].adjust.exposure < 0.0);
}

#[test]
fn painting_it_on_limits_the_brush_to_the_band() {
    let mut s = Session::with_demo();
    s.execute("dodgeBurn.add", &json!({"band": 6, "brush": true})).unwrap();
    let m = masks(&s).pop().unwrap();
    assert_eq!(m.components.len(), 2);
    assert_eq!(m.components[1].op, MaskOp::Intersect);
    // a stroke lands in that brush, not in a new component that would widen the selection
    s.execute("mask.brushStroke", &json!({"points": [[0.4, 0.4], [0.5, 0.5]]})).unwrap();
    let m = masks(&s).pop().unwrap();
    assert_eq!(m.components.len(), 2);
    assert!(matches!(&m.components[1].shape, MaskShape::Brush { strokes } if strokes.len() == 1));
}

#[test]
fn editing_moves_the_band_and_keeps_the_strokes() {
    let mut s = Session::with_demo();
    let id = s.execute("dodgeBurn.add", &json!({"band": 6, "brush": true, "amount": -1.0})).unwrap()["id"].clone();
    s.execute("mask.brushStroke", &json!({"points": [[0.4, 0.4], [0.5, 0.5]]})).unwrap();
    let out = s.execute("dodgeBurn.update", &json!({"id": id, "band": 3, "amount": 0.5})).unwrap();
    assert_eq!((out["band"].as_u64(), out["bands"].as_u64()), (Some(3), Some(7)));
    let m = masks(&s).pop().unwrap();
    assert_eq!(m.adjust.exposure, 0.5);
    assert!(m.name.starts_with("Dodge"));
    assert!(matches!(&m.components[1].shape, MaskShape::Brush { strokes } if strokes.len() == 1));
    // a different number of bands keeps the band over the same brightness: the old band's middle (3rd of 7) lies in the new one
    let out = s.execute("dodgeBurn.update", &json!({"id": id, "bands": 11})).unwrap();
    assert_eq!(out["bands"], 11);
    let (new, old_middle) = (out["band"].as_f64().unwrap(), 2.5 / 7.0);
    assert!((new - 1.0) / 11.0 <= old_middle && old_middle <= new / 11.0, "{out}");
}

#[test]
fn bad_input_is_refused_without_changing_the_photo() {
    let mut s = Session::with_demo();
    for p in [
        json!({}),
        json!({"band": 0}),
        json!({"band": 8, "bands": 7}),
        json!({"band": 1, "bands": 3}),
        json!({"band": 1, "bands": 12}),
        json!({"band": "x"}),
        json!({"band": 1, "amount": "lots"}),
    ] {
        assert!(s.execute("dodgeBurn.add", &p).is_err(), "{p}");
    }
    assert!(masks(&s).is_empty());
    // an ordinary mask is not a dodge and burn mask
    s.execute("mask.add", &json!({"kind": "radial"})).unwrap();
    assert!(s.execute("dodgeBurn.update", &json!({"band": 2})).is_err());
    // a huge amount is held to the limit, not refused
    s.execute("dodgeBurn.add", &json!({"band": 1, "amount": 99})).unwrap();
    assert_eq!(masks(&s).pop().unwrap().adjust.exposure, 3.0);
}

#[test]
fn the_band_table_covers_the_whole_scale() {
    let mut s = Session::with_demo();
    let out = s.execute("dodgeBurn.bands", &json!({"bands": 9})).unwrap();
    let list = out["bands"].as_array().unwrap();
    assert_eq!(list.len(), 9);
    for pair in list.windows(2) {
        assert_eq!(pair[0]["toEv"], pair[1]["fromEv"], "no gap or overlap between bands");
    }
    assert!(list[0]["fromEv"].as_f64().unwrap() < list[8]["toEv"].as_f64().unwrap());
}
