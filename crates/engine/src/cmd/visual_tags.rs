//! Tag suggestions from what is in a photo (`visualTags.*`, milestone L4): turn it on, download the model after a yes,
//! ask for suggestions, read the whole library in the background, approve or turn down. See [`crate::visual_tags`].
//!
//! Nothing is applied to a photo except by `visualTags.apply`, which takes the keywords the user approved.

use lightcraft_catalog::PhotoId;
use serde_json::{Value, json};

use super::{CommandSpec, always, bad, bool_or, cmd};
use crate::visual_tags::{self, Sensitivity};
use crate::{Result, Session};

/// Why suggestions can't be asked for now (the command's `enabled`).
fn ready(s: &Session) -> std::result::Result<(), String> {
    if !s.visual_tags.enabled() {
        return Err("Suggest tags is off (Settings)".into());
    }
    if !s.visual_tags.installed() {
        return Err("the tag model is not installed (Settings)".into());
    }
    Ok(())
}

/// `[{id, keywords: [..]}]` as photos and the keywords chosen for each.
fn items(p: &Value, c: &str) -> Result<Vec<(PhotoId, Vec<String>)>> {
    let list = p.get("items").and_then(Value::as_array).ok_or_else(|| bad(c, "`items` is a list of {id, keywords}"))?;
    list.iter()
        .map(|item| {
            let id = item.get("id").and_then(Value::as_u64).map(PhotoId).ok_or_else(|| bad(c, "each item needs a photo `id`"))?;
            let keywords = item
                .get("keywords")
                .and_then(Value::as_array)
                .ok_or_else(|| bad(c, "each item needs a list of `keywords`"))?
                .iter()
                .filter_map(|k| k.as_str().map(str::to_string))
                .collect();
            Ok((id, keywords))
        })
        .collect()
}

fn sensitivity(p: &Value, c: &str) -> Result<Option<Sensitivity>> {
    match p.get("sensitivity") {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v.as_str().and_then(Sensitivity::parse).map(Some).ok_or_else(|| bad(c, "`sensitivity` is fewer, balanced or more")),
    }
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![
        cmd!(
            read "visualTags.status",
            "Suggest Tags Status",
            [],
            None,
            "{} → {available, enabled, installed, loaded, dir, sensitivity, skip, photosRead, turnedDown, sizeBytes, license, mirrors, download: {running, done, total, file, error, finished}, scan: {running, done, total, failed}, lastScan, error}",
            always,
            |s, _| Ok(s.tags_status())
        ),
        cmd!(
            query "visualTags.enable",
            "Turn Suggest Tags On or Off",
            [],
            None,
            "{on: bool} — suggest tags from what is in the photos (off until the user turns it on; the model is a separate download, `visualTags.model.download`) → {enabled, installed}",
            always,
            |s, p| {
                let on = p.get("on").and_then(Value::as_bool).ok_or_else(|| bad("visualTags.enable", "`on` is true or false"))?;
                s.visual_tags.update_settings(|st| st.enabled = on)?;
                if !on {
                    s.tags_scan_stop();
                }
                Ok(json!({"enabled": on, "installed": s.visual_tags.installed()}))
            }
        ),
        cmd!(
            query "visualTags.settings",
            "Suggest Tags Settings",
            [],
            None,
            "{sensitivity?: fewer | balanced | more, skip?: [keywords never suggested, with what is under them]} → {sensitivity, skip}",
            always,
            |s, p| {
                let c = "visualTags.settings";
                let level = sensitivity(p, c)?;
                let skip: Option<Vec<String>> = match p.get("skip") {
                    None | Some(Value::Null) => None,
                    Some(Value::Array(a)) => Some(a.iter().filter_map(Value::as_str).map(lightcraft_catalog::keywords::clean).filter(|k| !k.is_empty()).collect()),
                    Some(_) => return Err(bad(c, "`skip` is a list of keywords")),
                };
                s.visual_tags.update_settings(|st| {
                    if let Some(l) = level {
                        st.sensitivity = Some(l.id().to_string());
                    }
                    if let Some(k) = skip {
                        st.skip = k;
                    }
                })?;
                let st = s.visual_tags.settings();
                Ok(json!({"sensitivity": st.sensitivity().id(), "skip": st.skip}))
            }
        ),
        cmd!(
            query "visualTags.model.download",
            "Download Tag Model",
            [],
            None,
            "{acknowledged: true} — download the tag model (about 605 MB, OpenAI's CLIP ViT-B/32, MIT licence) in the background; only after the user agreed to it. Watch visualTags.status; visualTags.model.cancel stops it (it resumes later) → {started, installed, downloading}",
            always,
            |s, p| {
                let c = "visualTags.model.download";
                if p.get("acknowledged").and_then(Value::as_bool) != Some(true) {
                    return Err(bad(
                        c,
                        format!(
                            "the tag model is a {:.0} MB download ({}): pass `acknowledged: true` once the user has agreed to download it",
                            visual_tags::APPROX_BYTES as f64 / 1e6,
                            visual_tags::LICENSE
                        ),
                    ));
                }
                let started = s.visual_tags.start_download(&s.activity)?;
                let downloading = s.visual_tags.download_status()["running"].as_bool().unwrap_or(false);
                Ok(json!({"started": started, "installed": s.visual_tags.installed(), "downloading": downloading}))
            }
        ),
        cmd!(
            query "visualTags.model.cancel",
            "Cancel Tag Model Download",
            [],
            None,
            "{} — stop the download (what has arrived is kept, and a new download resumes from it) → {cancelled}",
            always,
            |s, _| Ok(json!({"cancelled": s.visual_tags.cancel_download()}))
        ),
        cmd!(
            query "visualTags.suggest",
            "Suggest Tags",
            [],
            None,
            "{ids?, sensitivity?: fewer | balanced | more} — suggest keywords from what is in the photos (the selection when `ids` is missing), only from the user's own keyword list, never people, nothing applied. Reads the photos that have not been read yet (the first time takes about a fifth of a second a photo on a CPU, and a minute or two once for the keyword list) → {photos: [{id, suggestions: [{keyword, score}]}], unread: [ids that could not be read], wordsMissing}",
            ready,
            |s, p| {
                let ids = s.targets(p)?;
                if ids.is_empty() {
                    return Err(bad("visualTags.suggest", "no photos selected"));
                }
                let r = s.tags_suggest_now(&ids, sensitivity(p, "visualTags.suggest")?)?;
                Ok(visual_tags::suggested_json(&r))
            }
        ),
        cmd!(
            query "visualTags.scan",
            "Read Library for Suggested Tags",
            [],
            None,
            "{on?: bool = true, wait?: bool = false} — read every photo of the library that has not been read, a few at a time in the background (the selection first), so Suggest Tags answers at once afterwards; stops with `on: false` (what was read is kept). `wait` returns when it ends (the command line) → {started, total} or {stopped}",
            ready,
            |s, p| {
                if !bool_or(p, "on", true) {
                    return Ok(json!({"stopped": s.tags_scan_stop()}));
                }
                let total = s.tags_scan_start()?;
                if bool_or(p, "wait", false) {
                    s.tags_scan_wait();
                    return Ok(json!({"started": true, "total": total, "lastScan": s.visual_tags.last_scan()}));
                }
                Ok(json!({"started": true, "total": total}))
            }
        ),
        cmd!(
            "visualTags.apply",
            "Add Suggested Tags",
            [],
            None,
            "{items: [{id, keywords: [..]}]} — add the keywords the user approved to each photo, as one step Undo takes back; only keywords the library has → {changed: photos}",
            always,
            |s, p| {
                let list = items(p, "visualTags.apply")?;
                if list.len() > MAX_ITEMS {
                    return Err(bad("visualTags.apply", format!("at most {MAX_ITEMS} photos at a time")));
                }
                let changed = s.tags_apply(&list)?;
                Ok(json!({"changed": changed}))
            }
        ),
        cmd!(
            query "visualTags.dismiss",
            "Turn Down Suggested Tags",
            [],
            None,
            "{items: [{id, keywords: [..]}]} — these suggestions are not offered for these photos again → {dismissed}",
            always,
            |s, p| {
                let list = items(p, "visualTags.dismiss")?;
                Ok(json!({"dismissed": s.tags_dismiss(&list)}))
            }
        ),
    ]
}

/// Most photos one `visualTags.apply` takes (a mistaken call can't build an op of any size).
const MAX_ITEMS: usize = 100_000;
