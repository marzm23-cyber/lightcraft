//! Match to hero (`develop.matchLook`): carry one finished photo's look to others, then tune each photo's Exposure and
//! Contrast so its tone lands on the hero's (see [`crate::look_match`]). The hero's crop and local adjustments are never
//! copied, and nothing is detected: tone only, by luminance.

use lightcraft_catalog::{Op, PhotoId};
use lightcraft_develop::{DevelopSettings, SettingsGroup};
use serde_json::{Value, json};

use super::{CommandSpec, bad, cmd, f64_or, has_selection};
use crate::Result;
use crate::look_match::{DEFAULT_TOLERANCE, Fit, LookMatch, Row, Tone, fit};
use crate::media::SourceLevel;

/// The picture the tone is read from: small, as a histogram needs no more.
const SIDE: usize = 256;

/// Groups copied from the hero by default: the copy groups without framing (Geometry) as well. Crop, Masks, Spots, Red Eye
/// and Lens Blur are already out of [`SettingsGroup::default_copy`].
fn default_groups() -> Vec<SettingsGroup> {
    SettingsGroup::default_copy().into_iter().filter(|g| *g != SettingsGroup::Geometry).collect()
}

fn tone_of(src: &lightcraft_raster::Rgb32f, info: &lightcraft_pipeline::SourceInfo, d: &DevelopSettings) -> Option<Tone> {
    let req = lightcraft_pipeline::RenderRequest::fit(SIDE, SIDE);
    Tone::of(&lightcraft_pipeline::render(src, info, d, &req).histogram)
}

fn row_json(r: &Row) -> Value {
    json!({
        "id": r.id.0,
        "exposure": r.after.light.exposure,
        "contrast": r.after.light.contrast,
        "exposureBefore": r.before.light.exposure,
        "contrastBefore": r.before.light.contrast,
        "midError": r.fit.mid_error,
        "spreadError": r.fit.spread_error,
        "within": r.fit.within,
    })
}

pub fn specs() -> Vec<CommandSpec> {
    vec![
        cmd!(
            "develop.matchLook",
            "Match Look to Hero",
            ["Photo"],
            None,
            "{hero?: photo id (default: the active photo), ids?: photos (default: the selection), groups?: [settingsGroup] (default: the copy groups without Geometry; crop and local adjustments are never copied), tolerance?: 0..1 (default 0.03, the distance of the median and of the spread between the 10th and 90th percentile of luminance)} — copy the hero's develop settings to the other photos, then set each photo's Exposure and Contrast so its tone matches the hero's; one undo step → {hero, changed, matched, rows: [{id, exposure, contrast, exposureBefore, contrastBefore, midError, spreadError, within}], notMeasured?, skipped: [{id, reason}]}. No model, no detection: tone only.",
            has_selection,
            |s, p| {
                const C: &str = "develop.matchLook";
                let hero = match p.get("hero").filter(|v| !v.is_null()) {
                    Some(v) => PhotoId(v.as_u64().ok_or_else(|| bad(C, "`hero` must be a photo id"))?),
                    None => s.active().ok_or_else(|| bad(C, "no active photo to use as the hero"))?,
                };
                let hero_d = s.develop_of(hero).ok_or_else(|| bad(C, "no such hero photo"))?;
                let tolerance = f64_or(p, "tolerance", DEFAULT_TOLERANCE).clamp(0.002, 0.5);
                let groups: Vec<SettingsGroup> = match p.get("groups").filter(|v| !v.is_null()) {
                    Some(v) => serde_json::from_value::<Vec<SettingsGroup>>(v.clone()).map_err(|e| bad(C, format!("invalid `groups`: {e}")))?,
                    None => default_groups(),
                };
                // never the framing or the local work, whatever groups are asked for
                let groups: Vec<SettingsGroup> = groups
                    .into_iter()
                    .filter(|g| {
                        !matches!(
                            g,
                            SettingsGroup::Crop | SettingsGroup::Masks | SettingsGroup::Spots | SettingsGroup::RedEye | SettingsGroup::LensBlur
                        )
                    })
                    .collect();
                let partial = lightcraft_develop::extract_groups(&hero_d, &groups);
                let ids: Vec<PhotoId> = s.targets(p)?.into_iter().filter(|id| *id != hero).collect();
                if ids.is_empty() {
                    return Err(bad(C, "select the photos to match besides the hero"));
                }

                // the hero's tone, from its own render
                let wanted = [(hero, Some(hero_d.clone()))];
                let (src, info) = s
                    .sources_with(&wanted, SourceLevel::Preview)
                    .into_iter()
                    .next()
                    .map(|(_, r)| r)
                    .ok_or_else(|| bad(C, "the hero could not be read"))?
                    .map_err(|e| bad(C, format!("the hero could not be read: {e}")))?;
                let target = tone_of(&src, &info, &hero_d).ok_or_else(|| bad(C, "the hero rendered nothing"))?;

                // the settings each photo gets before its tone is tuned (a profile made for another camera stays off)
                let mut items: Vec<(PhotoId, DevelopSettings)> = ids
                    .iter()
                    .filter_map(|id| s.develop_of(*id).map(|d| (*id, s.carried_onto(*id, Some(&hero_d.profile.id), &d, &partial))))
                    .collect();
                let failed = super::negative::measure_unmeasured(s, &mut items, &partial);
                let mut rows: Vec<Row> = Vec::new();
                let mut skipped: Vec<Value> = Vec::new();
                for chunk in items.chunks(8) {
                    use rayon::prelude::*;
                    let asked: Vec<_> = chunk.iter().map(|(id, d)| (*id, Some(std::sync::Arc::new(d.clone())))).collect();
                    let reads = s.sources_with(&asked, SourceLevel::Preview);
                    let fits: Vec<std::result::Result<Fit, String>> = reads
                        .into_par_iter()
                        .zip(chunk.par_iter())
                        .map(|((_, read), (_, d))| {
                            let (src, info) = read?;
                            let start = (d.light.exposure, d.light.contrast);
                            let render = |e: f64, c: f64| {
                                let mut t = d.clone();
                                t.light.exposure = e;
                                t.light.contrast = c;
                                tone_of(&src, &info, &t)
                            };
                            fit(render, target, start, tolerance).ok_or_else(|| "its render was empty".to_string())
                        })
                        .collect();
                    for ((id, d), f) in chunk.iter().zip(fits) {
                        match f {
                            Ok(f) => {
                                let before = s.develop_of(*id).unwrap_or_default();
                                let mut after = d.clone();
                                after.light.exposure = f.exposure;
                                after.light.contrast = f.contrast;
                                rows.push(Row { id: *id, before, after: std::sync::Arc::new(after), fit: f });
                            }
                            Err(why) => skipped.push(json!({"id": id.0, "reason": why})),
                        }
                    }
                }

                let keep = crate::LensBlurKeep::of_partial(&partial);
                let ops: Vec<Op> = rows.iter().filter_map(|r| s.develop_op_carried(r.id, (*r.after).clone(), "Match Look to Hero", keep)).collect();
                let changed = ops.len();
                if changed > 0 {
                    s.commit("Match Look to Hero", Op::Batch { ops })?;
                }
                failed.remember(s);
                let matched = rows.iter().filter(|r| r.fit.within).count();
                let out_rows: Vec<Value> = rows.iter().map(row_json).collect();
                s.look_match = LookMatch { hero: Some(hero), target: Some(target), tolerance, rows };
                let mut out = json!({"hero": hero.0, "changed": changed, "matched": matched, "rows": out_rows, "skipped": skipped});
                if !failed.listed.is_empty() {
                    out["notMeasured"] = super::negative::not_measured_json(&failed.listed);
                }
                Ok(out)
            }
        ),
        cmd!(
            "develop.matchLookUndo",
            "Undo Match for Photo",
            [],
            None,
            "{ids?: photos of the last Match Look to Hero (default: all of them)} — put each photo back to the settings it had before the match, as a new History step; a photo edited since is left alone → {restored, skipped: [{id, reason}]}",
            has_selection,
            |s, p| {
                const C: &str = "develop.matchLookUndo";
                let asked: Option<Vec<PhotoId>> = match p.get("ids").filter(|v| !v.is_null()) {
                    Some(v) => Some(
                        v.as_array()
                            .ok_or_else(|| bad(C, "`ids` must be photo ids"))?
                            .iter()
                            .map(|x| x.as_u64().map(PhotoId).ok_or_else(|| bad(C, "`ids` must be photo ids")))
                            .collect::<Result<_>>()?,
                    ),
                    None => None,
                };
                let (mut ops, mut skipped, mut done) = (Vec::new(), Vec::new(), Vec::new());
                for r in s.look_match.rows.clone() {
                    if asked.as_ref().is_some_and(|a| !a.contains(&r.id)) {
                        continue;
                    }
                    match s.develop_of(r.id) {
                        Some(now) if *now == *r.after => {
                            ops.extend(s.develop_op(r.id, (*r.before).clone(), "Undo Match Look"));
                            done.push(r.id);
                        }
                        Some(_) => skipped.push(json!({"id": r.id.0, "reason": "edited since the match"})),
                        None => skipped.push(json!({"id": r.id.0, "reason": "no such photo"})),
                    }
                }
                let restored = ops.len();
                if restored > 0 {
                    s.commit("Undo Match Look", Op::Batch { ops })?;
                }
                s.look_match.rows.retain(|r| !done.contains(&r.id));
                Ok(json!({"restored": restored, "skipped": skipped}))
            }
        ),
        cmd!(
            query "develop.matchLookState",
            "Match Look State",
            [],
            None,
            "{} — the last Match Look to Hero (what the review grid shows) → {hero, tolerance, target: {low, mid, high}, rows: [{id, exposure, contrast, exposureBefore, contrastBefore, midError, spreadError, within}]}; hero is null before any match",
            crate::cmd::always,
            |s, _| {
                let m = &s.look_match;
                Ok(json!({
                    "hero": m.hero.map(|h| h.0),
                    "tolerance": m.tolerance,
                    "target": m.target.map(|t| json!({"low": t.low, "mid": t.mid, "high": t.high})),
                    "rows": m.rows.iter().map(row_json).collect::<Vec<_>>(),
                }))
            }
        ),
    ]
}
