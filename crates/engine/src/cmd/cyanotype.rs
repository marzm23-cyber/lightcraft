//! Cyanotype negatives (milestone C1): the calibration step wedge and the curve calibration. The negative
//! itself is an export option (`cyanotype` in `app.export` params, see [`crate::export::Cyanotype`]).

use serde_json::{Value, json};

use super::{CommandSpec, always, bad, cmd};
use crate::export::{Cyanotype, WEDGE_STEPS};
use crate::{Result, Session};

/// The preset a calibration starts from and the wedge takes its curve from when nothing else is named.
const DEFAULT_PRESET: &str = "Cyanotype negative 8x10";

/// The cyanotype settings of the call: its own `cyanotype` object, else those of the named (or default) export preset,
/// else the defaults. Also returns the preset's params for a saved copy.
fn settings(s: &Session, id: &str, p: &Value) -> Result<(Cyanotype, Value)> {
    let name = p.get("preset").and_then(Value::as_str).unwrap_or(DEFAULT_PRESET);
    let params = s
        .all_export_presets()
        .into_iter()
        .find(|(x, _)| x.name.eq_ignore_ascii_case(name.trim()))
        .map(|(x, _)| x.params)
        .ok_or_else(|| bad(id, format!("unknown export preset `{name}` (see export.presets)")))?;
    let own = p.get("cyanotype").or_else(|| params.get("cyanotype"));
    let c = match own {
        Some(v) if !v.is_null() => serde_json::from_value::<Cyanotype>(v.clone()).map_err(|e| bad(id, format!("`cyanotype`: {e}")))?,
        _ => Cyanotype::default(),
    };
    c.check().map_err(|e| bad(id, e))?;
    Ok((c, params))
}

fn number(id: &str, p: &Value, key: &str, default: f64, range: (f64, f64)) -> Result<f64> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(v) => v
            .as_f64()
            .filter(|n| (range.0..=range.1).contains(n))
            .ok_or_else(|| bad(id, format!("`{key}` must be a number from {} to {}", range.0, range.1))),
    }
}

fn known(id: &str, p: &Value, keys: &[&str]) -> Result<()> {
    match p.as_object().and_then(|o| o.keys().find(|k| !keys.contains(&k.as_str()))) {
        Some(k) => Err(bad(id, format!("unknown parameter `{k}` (one of {})", keys.join(", ")))),
        None => Ok(()),
    }
}

/// `export.cyanotypeWedge`: write the 21-step wedge.
fn wedge(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "export.cyanotypeWedge";
    known(ID, p, &["path", "widthIn", "heightIn", "ppi", "preset", "cyanotype"])?;
    let path = p.get("path").and_then(Value::as_str).filter(|x| !x.trim().is_empty()).ok_or_else(|| bad(ID, "missing `path`"))?;
    let (c, params) = settings(s, ID, p)?;
    let ppi = number(ID, p, "ppi", params.get("ppi").and_then(Value::as_f64).unwrap_or(360.0), (72.0, 2400.0))?.round();
    let (w_in, h_in) = (number(ID, p, "widthIn", 10.0, (1.0, 40.0))?, number(ID, p, "heightIn", 2.0, (0.5, 40.0))?);
    let (w, h) = ((w_in * ppi).round() as usize, (h_in * ppi).round() as usize);
    if w < WEDGE_STEPS {
        return Err(bad(ID, format!("the wedge needs at least {WEDGE_STEPS} pixels across")));
    }
    s.check_write_target(path).map_err(|e| bad(ID, e))?;
    let gray = c.wedge(w, h);
    let meta = lightcraft_codecs::EncodeMeta { icc: None, exif: None, xmp: None, ppi: Some(ppi as u16) };
    let image = lightcraft_codecs::EncodeImage::new(w as u32, h as u32, 1, lightcraft_codecs::Samples::U16(&gray));
    let bytes =
        lightcraft_codecs::encode::encode_tiff(&image, lightcraft_codecs::TiffCompression::Deflate, &meta).map_err(|e| bad(ID, e.to_string()))?;
    s.check_write_target(path).map_err(|e| bad(ID, e))?;
    crate::export::write_file(path, &bytes).map_err(|e| bad(ID, e))?;
    Ok(json!({"path": path, "width": w, "height": h, "ppi": ppi as u32, "steps": WEDGE_STEPS, "mirror": c.mirror, "bytes": bytes.len()}))
}

/// `export.cyanotypeCalibrate`: a corrected curve from the 21 readings of a printed wedge; saved as a preset when asked.
fn calibrate(s: &mut Session, p: &Value) -> Result<Value> {
    const ID: &str = "export.cyanotypeCalibrate";
    known(ID, p, &["readings", "preset", "cyanotype", "saveAs"])?;
    let readings: Vec<f32> = p
        .get("readings")
        .and_then(Value::as_array)
        .and_then(|a| a.iter().map(|v| v.as_f64().map(|n| n as f32)).collect())
        .ok_or_else(|| bad(ID, format!("`readings` must be a list of {WEDGE_STEPS} numbers, step 1 first")))?;
    let (c, mut params) = settings(s, ID, p)?;
    let out = c.calibrated(&readings).map_err(|e| bad(ID, e))?;
    let value = serde_json::to_value(&out).map_err(|e| bad(ID, e.to_string()))?;
    let Some(name) = p.get("saveAs").and_then(Value::as_str).map(str::trim).filter(|n| !n.is_empty()) else {
        return Ok(json!({"cyanotype": value}));
    };
    if let Some(o) = params.as_object_mut() {
        o.insert("cyanotype".into(), value.clone());
        // a saved process names its own folder
        o.insert("subfolder".into(), json!(name));
    }
    s.execute("export.savePreset", &json!({"name": name, "params": params}))?;
    Ok(json!({"cyanotype": value, "saved": name}))
}

pub fn specs() -> Vec<CommandSpec> {
    vec![
        cmd!(query "export.cyanotypeWedge", "Export Cyanotype Step Wedge", [], None,
            "{path, widthIn?: 1..40 (default 10), heightIn?: 0.5..40 (default 2), ppi?: 72..2400 (default the preset's or 360), preset?: export preset to take the curve and mirror from (default Cyanotype negative 8x10), cyanotype?: {process?, mirror?, curve?} instead} → {path, width, height, ppi, steps: 21, mirror, bytes}; writes a 16-bit greyscale TIFF of 21 even steps through the curve (step 1 on the left, the lightest print); replaces an existing output, never an original",
            always, wedge
        ),
        cmd!(
            "export.cyanotypeCalibrate",
            "Calibrate Cyanotype Curve",
            [],
            None,
            "{readings: 21 numbers, step 1 first, larger = darker print, preset?, cyanotype?, saveAs?: name} → {cyanotype: {process, mirror, curve}, saved?}; builds the curve that evens out the printed wedge made with the curve of `preset` (default Cyanotype negative 8x10) or `cyanotype`; with saveAs it saves the preset's settings with the new curve as a user export preset, one per process",
            always,
            calibrate
        ),
    ]
}
