//! Dodge and burn by brightness (`lightcraft_develop::dodge_burn`): lighten or darken one band of the photo's own
//! brightness, everywhere or only under a brush. Bands come from brightness alone, never from subject or sky detection.

use lightcraft_develop::dodge_burn::{self, Band, DEFAULT_BANDS, DEFAULT_SOFTNESS, MAX_BANDS, MIN_BANDS};
use serde_json::{Value, json};

use super::masks::{mask_id, masks_edit};
use super::{CommandSpec, bad, bool_or, cmd, f64_or, has_active};
use crate::Result;

/// An integer parameter within `lo..=hi`; `default` when absent or null, an error for anything else.
fn int_in(p: &Value, key: &str, c: &str, default: usize, lo: usize, hi: usize) -> Result<usize> {
    match p.get(key).filter(|v| !v.is_null()) {
        None => Ok(default),
        Some(v) => v
            .as_u64()
            .and_then(|v| usize::try_from(v).ok())
            .filter(|v| (lo..=hi).contains(v))
            .ok_or_else(|| bad(c, format!("`{key}` must be a whole number from {lo} to {hi}"))),
    }
}

/// A finite number parameter; `default` when absent, an error for a value that is not a number.
fn number(p: &Value, key: &str, c: &str, default: f64) -> Result<f64> {
    match p.get(key).filter(|v| !v.is_null()) {
        None => Ok(default),
        Some(v) => v.as_f64().filter(|v| v.is_finite()).ok_or_else(|| bad(c, format!("`{key}` must be a number"))),
    }
}

fn describe(b: Band, softness: f64, amount: f64) -> Value {
    json!({"band": b.index + 1, "bands": b.count, "name": b.name(), "softness": softness, "amount": amount})
}

pub fn specs() -> Vec<CommandSpec> {
    vec![
        cmd!(
            "dodgeBurn.add",
            "Dodge and Burn by Brightness",
            [],
            None,
            "{band: 1..bands (1 is the deepest shadow), bands?: 5..11 (7), amount?: stops −3..3 (below 0 burns, above 0 dodges; default −0.7), softness?: 0..1 (0.5), brush?: bool — paint it on: only the brush strokes inside the band change} → {id, band, bands, name, softness, amount}",
            has_active,
            |s, p| {
                let bands = int_in(p, "bands", "dodgeBurn.add", DEFAULT_BANDS, MIN_BANDS, MAX_BANDS)?;
                let band = int_in(p, "band", "dodgeBurn.add", 0, 1, bands)?;
                if band == 0 {
                    return Err(bad("dodgeBurn.add", format!("missing `band`: a whole number from 1 to {bands}")));
                }
                let band = Band::new(bands, band - 1);
                let amount = dodge_burn::clamp_amount(number(p, "amount", "dodgeBurn.add", -0.7)?);
                let softness = number(p, "softness", "dodgeBurn.add", DEFAULT_SOFTNESS)?.clamp(0.0, 1.0);
                let brush = bool_or(p, "brush", false);
                let id = s.active().ok_or_else(|| bad("dodgeBurn.add", "no active photo"))?;
                let next = s.develop_of(id).map(|d| d.next_mask_id()).unwrap_or(1);
                masks_edit(s, "dodgeBurn.add", "Dodge and Burn", |masks, active| {
                    masks.push(dodge_burn::new_mask(next, band, amount, softness, brush));
                    *active = Some(next);
                    Ok(())
                })?;
                let mut out = describe(band, softness, amount);
                out["id"] = json!(next);
                Ok(out)
            }
        ),
        cmd!(
            "dodgeBurn.update",
            "Edit Dodge and Burn",
            [],
            None,
            "{id?: maskId, band?: 1..bands, bands?: 5..11, amount?: stops −3..3, softness?: 0..1} — whatever is left out stays as it is; the mask's brush strokes and other sliders are kept → {id, band, bands, name, softness, amount}",
            has_active,
            |s, p| {
                let mid = mask_id(p, s.active_mask, "dodgeBurn.update")?;
                let id = s.active().ok_or_else(|| bad("dodgeBurn.update", "no active photo"))?;
                let current = s
                    .develop_of(id)
                    .and_then(|d| d.masks.iter().find(|m| m.id == mid).and_then(dodge_burn::read))
                    .ok_or_else(|| bad("dodgeBurn.update", format!("mask {mid} is not a dodge and burn mask")))?;
                // a new band count keeps the band's place on the scale, as near as the new cuts allow
                let bands = int_in(p, "bands", "dodgeBurn.update", current.band.count, MIN_BANDS, MAX_BANDS)?;
                let kept = (((current.band.index as f64 + 0.5) / current.band.count as f64) * bands as f64).floor() as usize + 1;
                let band = int_in(p, "band", "dodgeBurn.update", kept.min(bands), 1, bands)?;
                let band = Band::new(bands, band - 1);
                let amount = dodge_burn::clamp_amount(number(p, "amount", "dodgeBurn.update", current.amount)?);
                let softness = number(p, "softness", "dodgeBurn.update", current.softness)?.clamp(0.0, 1.0);
                masks_edit(s, "dodgeBurn.update", "Edit Dodge and Burn", |masks, _| {
                    let m = masks.iter_mut().find(|m| m.id == mid).ok_or_else(|| bad("dodgeBurn.update", format!("no mask {mid}")))?;
                    dodge_burn::retarget(m, band, amount, softness);
                    Ok(())
                })?;
                let mut out = describe(band, softness, amount);
                out["id"] = json!(mid);
                Ok(out)
            }
        ),
        cmd!(
            read "dodgeBurn.bands",
            "Dodge and Burn Bands",
            [],
            None,
            "{bands?: 5..11 (7), softness?: 0..1 (0.5)} → {bands: [{band, name, fromEv, toEv}]} — the band's edges in stops from mid-grey; the first band also takes everything darker and the last everything brighter",
            |_| Ok(()),
            |_, p| {
                let n = int_in(p, "bands", "dodgeBurn.bands", DEFAULT_BANDS, MIN_BANDS, MAX_BANDS)?;
                let _ = f64_or(p, "softness", DEFAULT_SOFTNESS);
                let list: Vec<Value> = (0..n)
                    .map(|i| {
                        let b = Band::new(n, i);
                        let (from, to) = b.span_ev();
                        json!({"band": i + 1, "name": b.name(), "fromEv": from, "toEv": to})
                    })
                    .collect();
                Ok(json!({"bands": list}))
            }
        ),
    ]
}
