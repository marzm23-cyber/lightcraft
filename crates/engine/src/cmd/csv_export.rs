//! Agency and archive CSV export (milestone L3): `export.agencyCsv` and `export.archiveCsv`.
//!
//! Both read the catalog only and write one text file (or return the text when no `path` is given). Columns and
//! limits for each agency were checked against the agency's own help pages on 2026-12-19; see
//! `docs/personal/build-log/l3.md` for the pages. A limit that a photo exceeds is never silently ignored: the
//! value is cut at the limit where the agency cuts it, and a warning names the file and what was cut.

use lightcraft_catalog::{Meta, Photo};
use serde_json::{Value, json};

use super::{CommandSpec, bad, cmd, has_selection, str_param};
use crate::{EngineError, Result, Session};

const AGENCY: &str = "export.agencyCsv";
const ARCHIVE: &str = "export.archiveCsv";

/// Adobe Stock: file of at most 5,000 rows and 1 MB; filename 30, title 70, keywords 50.
const ADOBE_MAX_ROWS: usize = 5000;
const ADOBE_MAX_BYTES: usize = 1 << 20;
const ADOBE_FILENAME: usize = 30;
const ADOBE_TITLE: usize = 70;
const ADOBE_KEYWORDS: usize = 50;
/// Stocksy: 10 to 50 keywords.
const STOCKSY_MIN_KEYWORDS: usize = 10;
const STOCKSY_MAX_KEYWORDS: usize = 50;
/// Alamy Image Manager field limits, in characters.
const ALAMY_CAPTION: usize = 128;
const ALAMY_TIERS: [usize; 3] = [50, 300, 856];
const ALAMY_DESCRIPTION: usize = 2000;
const ALAMY_LOCATION: usize = 100;

/// A photo and what is wrong with it for the file being written.
struct Warning {
    file: String,
    problem: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Profile {
    Adobe,
    Alamy,
    Stocksy,
}

impl Profile {
    fn parse(s: &str) -> Option<Profile> {
        match s.trim().to_ascii_lowercase().as_str() {
            "adobestock" | "adobe" => Some(Profile::Adobe),
            "alamy" => Some(Profile::Alamy),
            "stocksy" => Some(Profile::Stocksy),
            _ => None,
        }
    }

    fn id(self) -> &'static str {
        match self {
            Profile::Adobe => "adobeStock",
            Profile::Alamy => "alamy",
            Profile::Stocksy => "stocksy",
        }
    }

    fn header(self) -> &'static [&'static str] {
        match self {
            // The header row must match Adobe's template exactly.
            Profile::Adobe => &["Filename", "Title", "Keywords", "Category", "Releases"],
            Profile::Alamy => &[
                "Filename",
                "Caption",
                "Essential keywords",
                "Main keywords",
                "Comprehensive keywords",
                "Description",
                "Location",
                "Date taken",
                "Model release",
                "Property release",
                "Editorial use only",
            ],
            Profile::Stocksy => &["Filename", "Title", "Description", "Keywords", "Model release", "Property release"],
        }
    }

    /// What the person should know about how the agency takes this file.
    fn note(self) -> &'static str {
        match self {
            Profile::Adobe => "Adobe Stock's CSV upload. Category and Releases are left empty: LightCraft keeps neither.",
            Profile::Alamy => {
                "Alamy has no CSV upload and no template. These columns follow its Image Manager fields. Alamy reads caption, \
                 keywords and date taken from the file's own metadata; or send a spreadsheet to its image management team."
            }
            Profile::Stocksy => {
                "Stocksy has no CSV upload; it reads title, description and keywords from the file's own metadata. \
                 This sheet is for checking them before upload."
            }
        }
    }
}

/// A CSV cell: quoted when it holds a comma, quote or line break; a leading `=`, `+`, `-` or `@` (which a
/// spreadsheet would run as a formula) gets a `'` in front.
fn cell(text: &str) -> String {
    let t = text.trim();
    let formula = match t.chars().next() {
        Some('=' | '+' | '@' | '\t' | '\r') => true,
        Some('-') => t.parse::<f64>().is_err(),
        _ => false,
    };
    let t = if formula { format!("'{t}") } else { t.to_string() };
    if t.contains([',', '"', '\n', '\r']) { format!("\"{}\"", t.replace('"', "\"\"")) } else { t }
}

fn row(cells: &[String]) -> String {
    let mut out = cells.iter().map(|c| cell(c)).collect::<Vec<_>>().join(",");
    out.push_str("\r\n");
    out
}

fn header_row(h: &[&str]) -> String {
    row(&h.iter().map(|s| s.to_string()).collect::<Vec<_>>())
}

/// The last level of a hierarchical keyword (`Places|Seattle|Pike Place` → `Pike Place`).
fn leaf(keyword: &str) -> &str {
    keyword.rsplit(lightcraft_catalog::keywords::SEP).next().unwrap_or(keyword).trim()
}

/// The photo's keywords by leaf name, in the photo's order, each once.
fn keywords(m: &Meta) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for k in &m.keywords {
        let k = leaf(k);
        if !k.is_empty() && !out.iter().any(|o| o.eq_ignore_ascii_case(k)) {
            out.push(k.to_string());
        }
    }
    out
}

fn len(s: &str) -> usize {
    s.chars().count()
}

fn cut(s: &str, max: usize) -> String {
    s.chars().take(max).collect()
}

fn one_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The photos a call names: `album` (an album id, smart albums included), else `ids`, else the selection.
fn photos<'a>(s: &'a Session, p: &Value, c: &str) -> Result<Vec<&'a Photo>> {
    let ids = match p.get("album") {
        None | Some(Value::Null) => s.targets(p)?,
        Some(v) => {
            let id = lightcraft_catalog::AlbumId(v.as_u64().ok_or_else(|| bad(c, "`album` must be an album id"))?);
            if s.catalog.album(id).is_none() {
                return Err(bad(c, format!("no album with id {}", id.0)));
            }
            s.catalog.album_photos(id)
        }
    };
    let out: Vec<&Photo> = ids.iter().filter_map(|id| s.catalog.photo(*id).map(|p| &**p)).collect();
    if out.is_empty() {
        return Err(bad(c, "no photos: select some, or give `ids` or `album`"));
    }
    Ok(out)
}

fn model_label(m: &Meta) -> String {
    match m.licensing.model_release {
        lightcraft_meta::ModelRelease::NotSet => String::new(),
        r => r.label().to_string(),
    }
}

fn property_label(m: &Meta) -> String {
    match m.licensing.property_release {
        lightcraft_meta::PropertyRelease::NotSet => String::new(),
        r => r.label().to_string(),
    }
}

/// `Some(true)` when a person or property lacks clearance, `Some(false)` when both are cleared or not applicable,
/// `None` while a status is still not set.
fn editorial_only(m: &Meta) -> Option<bool> {
    use lightcraft_meta::{ModelRelease as M, PropertyRelease as P};
    let (mr, pr) = (m.licensing.model_release, m.licensing.property_release);
    if matches!(mr, M::None | M::Limited) || matches!(pr, P::None | P::Limited) {
        return Some(true);
    }
    if mr == M::NotSet || pr == P::NotSet {
        return None;
    }
    Some(false)
}

fn adobe_row(ph: &Photo, warn: &mut Vec<Warning>) -> String {
    let m = &ph.meta;
    let mut w = |problem: String| warn.push(Warning { file: ph.file_name.clone(), problem });
    let title = one_line(if m.title.trim().is_empty() { &m.caption } else { &m.title });
    if len(&ph.file_name) > ADOBE_FILENAME {
        w(format!("file name is {} characters; Adobe Stock takes {ADOBE_FILENAME}", len(&ph.file_name)));
    }
    if title.is_empty() {
        w("no title or caption".into());
    } else if len(&title) > ADOBE_TITLE {
        w(format!("title is {} characters; Adobe Stock takes {ADOBE_TITLE}, the rest was cut", len(&title)));
    }
    if title.contains(',') {
        w("title has a comma; Adobe Stock wants plain text without commas".into());
    }
    let mut kw = keywords(m);
    if kw.is_empty() {
        w("no keywords".into());
    }
    if kw.len() > ADOBE_KEYWORDS {
        w(format!("{} keywords; Adobe Stock takes {ADOBE_KEYWORDS}, the last {} were left out", kw.len(), kw.len() - ADOBE_KEYWORDS));
        kw.truncate(ADOBE_KEYWORDS);
    }
    row(&[ph.file_name.clone(), cut(&title, ADOBE_TITLE), kw.join(","), String::new(), String::new()])
}

fn stocksy_row(ph: &Photo, warn: &mut Vec<Warning>) -> String {
    let m = &ph.meta;
    let mut w = |problem: String| warn.push(Warning { file: ph.file_name.clone(), problem });
    let mut kw = keywords(m);
    if kw.len() < STOCKSY_MIN_KEYWORDS {
        w(format!("{} keywords; Stocksy wants at least {STOCKSY_MIN_KEYWORDS}", kw.len()));
    }
    if kw.len() > STOCKSY_MAX_KEYWORDS {
        w(format!("{} keywords; Stocksy takes {STOCKSY_MAX_KEYWORDS}, the last {} were left out", kw.len(), kw.len() - STOCKSY_MAX_KEYWORDS));
        kw.truncate(STOCKSY_MAX_KEYWORDS);
    }
    if m.title.trim().is_empty() {
        w("no title".into());
    }
    if m.caption.trim().is_empty() {
        w("no description".into());
    }
    row(&[ph.file_name.clone(), one_line(&m.title), one_line(&m.caption), kw.join(","), model_label(m), property_label(m)])
}

/// Split keywords into Alamy's three tiers, each limited in characters (a comma and space between keywords counts).
/// Keywords that fit no tier come back as the second value.
fn alamy_tiers(kw: &[String]) -> ([String; 3], usize) {
    let mut tiers: [String; 3] = Default::default();
    let mut tier = 0;
    let mut left_out = 0;
    for k in kw {
        loop {
            let Some(limit) = ALAMY_TIERS.get(tier) else {
                left_out += 1;
                break;
            };
            let used = len(&tiers[tier]);
            let need = if used == 0 { len(k) } else { used + 2 + len(k) };
            if need <= *limit {
                if used > 0 {
                    tiers[tier].push_str(", ");
                }
                tiers[tier].push_str(k);
                break;
            }
            tier += 1;
        }
    }
    (tiers, left_out)
}

fn alamy_row(ph: &Photo, warn: &mut Vec<Warning>) -> String {
    let m = &ph.meta;
    let mut w = |problem: String| warn.push(Warning { file: ph.file_name.clone(), problem });
    let caption = one_line(if m.caption.trim().is_empty() { &m.title } else { &m.caption });
    if caption.is_empty() {
        w("no caption (Alamy requires one)".into());
    } else if len(&caption) > ALAMY_CAPTION {
        w(format!("caption is {} characters; Alamy takes {ALAMY_CAPTION}, the rest was cut", len(&caption)));
    }
    let kw = keywords(m);
    if kw.is_empty() {
        w("no keywords (Alamy requires essential keywords)".into());
    }
    let (tiers, left_out) = alamy_tiers(&kw);
    if left_out > 0 {
        let room: usize = ALAMY_TIERS.iter().sum();
        w(format!(
            "{left_out} keyword{} did not fit Alamy's {room} characters and {} left out",
            if left_out == 1 { "" } else { "s" },
            if left_out == 1 { "was" } else { "were" }
        ));
    }
    let description = one_line(&m.extended_description);
    if len(&description) > ALAMY_DESCRIPTION {
        w(format!("description is {} characters; Alamy takes {ALAMY_DESCRIPTION}, the rest was cut", len(&description)));
    }
    let location = [&m.location, &m.city, &m.state, &m.country].iter().map(|x| x.trim()).filter(|x| !x.is_empty()).collect::<Vec<_>>().join(", ");
    if len(&location) > ALAMY_LOCATION {
        w(format!("location is {} characters; Alamy takes {ALAMY_LOCATION}, the rest was cut", len(&location)));
    }
    let date = ph.captured.as_deref().and_then(|c| c.get(..10)).unwrap_or_default().to_string();
    let editorial = match editorial_only(m) {
        Some(true) => "Yes",
        Some(false) => "No",
        None => {
            w("model or property release status is not set, so editorial use is not decided".into());
            ""
        }
    };
    let [essential, main, comprehensive] = tiers;
    row(&[
        ph.file_name.clone(),
        cut(&caption, ALAMY_CAPTION),
        essential,
        main,
        comprehensive,
        cut(&description, ALAMY_DESCRIPTION),
        cut(&location, ALAMY_LOCATION),
        date,
        model_label(m),
        property_label(m),
        editorial.to_string(),
    ])
}

/// What the file is, as a media type.
fn media_type(format: &str) -> String {
    match format.trim().trim_start_matches('.').to_ascii_lowercase().as_str() {
        "jpg" | "jpeg" => "image/jpeg".into(),
        "tif" | "tiff" => "image/tiff".into(),
        "dng" => "image/x-adobe-dng".into(),
        "" => String::new(),
        other => format!("image/{other}"),
    }
}

/// The 15 Dublin Core elements, then the archive fields. The last column names the file so a row can be matched back.
const ARCHIVE_HEADER: [&str; 26] = [
    "Title",
    "Creator",
    "Subject",
    "Description",
    "Publisher",
    "Contributor",
    "Date",
    "Type",
    "Format",
    "Identifier",
    "Source",
    "Language",
    "Relation",
    "Coverage",
    "Rights",
    "Accession number",
    "Date certainty",
    "Rights label URI",
    "Credit line",
    "Object name",
    "Earliest date",
    "Latest date",
    "Measurements",
    "Location of original",
    "Condition",
    "File name",
];

fn archive_row(ph: &Photo, warn: &mut Vec<Warning>) -> String {
    let m = &ph.meta;
    let l = &m.licensing;
    if l.accession.trim().is_empty() {
        warn.push(Warning { file: ph.file_name.clone(), problem: "no accession number; the file name stands in as Identifier".into() });
    }
    let description = [m.caption.trim(), m.extended_description.trim()].iter().filter(|x| !x.is_empty()).copied().collect::<Vec<_>>().join(" ");
    let date = ph.captured.as_deref().and_then(|c| c.get(..10)).filter(|d| !d.is_empty()).unwrap_or(l.date_earliest.trim()).to_string();
    let coverage = [&m.location, &m.city, &m.state, &m.country].iter().map(|x| x.trim()).filter(|x| !x.is_empty()).collect::<Vec<_>>().join(", ");
    let identifier = if l.accession.trim().is_empty() { ph.file_name.clone() } else { l.accession.trim().to_string() };
    let certainty = match l.date_certainty {
        lightcraft_meta::DateCertainty::Unset => String::new(),
        c => c.label().to_string(),
    };
    row(&[
        one_line(&m.title),
        m.creator.trim().to_string(),
        keywords(m).join("; "),
        one_line(&description),
        l.licensor_name.trim().to_string(),
        String::new(),
        date,
        "StillImage".into(),
        media_type(&ph.format),
        identifier,
        l.source.trim().to_string(),
        String::new(),
        String::new(),
        coverage,
        m.copyright.trim().to_string(),
        l.accession.trim().to_string(),
        certainty,
        m.copyright_url.trim().to_string(),
        lightcraft_meta::credit_line(l, &m.creator),
        l.object_name.trim().to_string(),
        l.date_earliest.trim().to_string(),
        l.date_latest.trim().to_string(),
        l.measurements.trim().to_string(),
        l.original_location.trim().to_string(),
        l.condition.trim().to_string(),
        ph.file_name.clone(),
    ])
}

/// Write `text` to `path` when one is given (the folder must exist; no photo's original or sidecar is replaced),
/// else return it. The reply is `base` plus `path` or `text`.
fn deliver(s: &Session, p: &Value, c: &str, text: String, mut base: Value) -> Result<Value> {
    match str_param(p, "path").map(str::trim).filter(|x| !x.is_empty()) {
        Some(path) => {
            s.check_write_target(path).map_err(|e| bad(c, e))?;
            lightcraft_catalog::safe_file::write_atomic(std::path::Path::new(path), text.as_bytes())
                .map_err(|e| EngineError::Other(format!("{path}: {e}")))?;
            base["path"] = json!(path);
        }
        None => base["text"] = json!(text),
    }
    Ok(base)
}

fn warnings_json(w: &[Warning]) -> Value {
    Value::Array(w.iter().map(|w| json!({"file": w.file, "problem": w.problem})).collect())
}

fn agency_csv(s: &mut Session, p: &Value) -> Result<Value> {
    let name = str_param(p, "profile").ok_or_else(|| bad(AGENCY, "missing `profile`: adobeStock, alamy or stocksy"))?;
    let profile = Profile::parse(name).ok_or_else(|| bad(AGENCY, format!("profile `{name}`: unknown, use one of adobeStock, alamy, stocksy")))?;
    let list = photos(s, p, AGENCY)?;
    if profile == Profile::Adobe && list.len() > ADOBE_MAX_ROWS {
        return Err(bad(
            AGENCY,
            format!("{} photos; Adobe Stock takes at most {ADOBE_MAX_ROWS} rows in one CSV. Export in smaller groups", list.len()),
        ));
    }
    let mut warn = Vec::new();
    let mut text = String::from('\u{feff}');
    text.push_str(&header_row(profile.header()));
    for ph in &list {
        text.push_str(&match profile {
            Profile::Adobe => adobe_row(ph, &mut warn),
            Profile::Alamy => alamy_row(ph, &mut warn),
            Profile::Stocksy => stocksy_row(ph, &mut warn),
        });
    }
    if profile == Profile::Adobe && text.len() > ADOBE_MAX_BYTES {
        warn.push(Warning { file: String::new(), problem: "the file is over 1 MB, which Adobe Stock refuses; export in smaller groups".into() });
    }
    let base = json!({"profile": profile.id(), "rows": list.len(), "warnings": warnings_json(&warn), "note": profile.note()});
    deliver(s, p, AGENCY, text, base)
}

fn archive_csv(s: &mut Session, p: &Value) -> Result<Value> {
    let list = photos(s, p, ARCHIVE)?;
    let mut warn = Vec::new();
    let mut text = String::from('\u{feff}');
    text.push_str(&header_row(&ARCHIVE_HEADER));
    for ph in &list {
        text.push_str(&archive_row(ph, &mut warn));
    }
    let base = json!({"rows": list.len(), "columns": ARCHIVE_HEADER, "warnings": warnings_json(&warn)});
    deliver(s, p, ARCHIVE, text, base)
}

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            explicit_targets: true,
            ..cmd!(
                query "export.agencyCsv",
                "Export Agency CSV",
                [],
                None,
                "{profile: adobeStock|alamy|stocksy, ids?, album?: album id, path?} — one row per photo (the selection, `ids`, or an album) with file name, title or caption, keywords cut at the agency's limit and release status; a limit a photo exceeds is cut and named in `warnings` → {profile, rows, warnings: [{file, problem}], note, path | text}",
                has_selection,
                agency_csv
            )
        },
        CommandSpec {
            explicit_targets: true,
            ..cmd!(
                query "export.archiveCsv",
                "Export Archive CSV",
                [],
                None,
                "{ids?, album?: album id, path?} — the 15 Dublin Core elements, then accession number, date certainty, rights label URI, credit line, object name, earliest and latest date, measurements, location of original, condition and file name → {rows, columns, warnings: [{file, problem}], path | text}",
                has_selection,
                archive_csv
            )
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use lightcraft_meta::{DateCertainty, ModelRelease, PropertyRelease};

    fn session_with(f: impl Fn(usize, &mut Meta)) -> (Session, Vec<u64>) {
        let mut s = Session::with_demo();
        let ids: Vec<u64> = s.catalog.photos().take(3).map(|p| p.id.0).collect();
        for (i, id) in ids.iter().enumerate() {
            let mut m = s.catalog.photo(lightcraft_catalog::PhotoId(*id)).map(|p| p.meta.clone()).unwrap_or_default();
            f(i, &mut m);
            let op = lightcraft_catalog::Op::SetMeta { id: lightcraft_catalog::PhotoId(*id), meta: Box::new(m) };
            assert!(s.catalog.apply(op).is_ok());
        }
        (s, ids)
    }

    fn text(r: &Value) -> String {
        r["text"].as_str().unwrap_or_default().trim_start_matches('\u{feff}').to_string()
    }

    /// Split CSV text into rows of cells, understanding quotes.
    fn parse(t: &str) -> Vec<Vec<String>> {
        let (mut rows, mut cur, mut field, mut quoted) = (Vec::new(), Vec::new(), String::new(), false);
        let mut chars = t.chars().peekable();
        while let Some(c) = chars.next() {
            match (c, quoted) {
                ('"', true) if chars.peek() == Some(&'"') => {
                    chars.next();
                    field.push('"');
                }
                ('"', _) => quoted = !quoted,
                (',', false) => cur.push(std::mem::take(&mut field)),
                ('\r', false) => {}
                ('\n', false) => {
                    cur.push(std::mem::take(&mut field));
                    rows.push(std::mem::take(&mut cur));
                }
                (c, _) => field.push(c),
            }
        }
        rows
    }

    #[test]
    fn adobe_header_is_the_templates_and_a_row_per_photo() {
        let (mut s, ids) = session_with(|i, m| {
            m.title = format!("Title {i}");
            m.keywords = vec!["Places|Seattle|Pike Place".into(), "market".into()];
        });
        let r = s.execute("export.agencyCsv", &json!({"profile": "adobeStock", "ids": ids})).unwrap();
        let rows = parse(&text(&r));
        assert_eq!(rows[0], ["Filename", "Title", "Keywords", "Category", "Releases"]);
        assert_eq!(rows.len(), 4);
        assert_eq!(rows[1][2], "Pike Place,market", "a keyword is its last level");
        assert_eq!(rows[1][3], "");
    }

    #[test]
    fn keywords_over_the_limit_are_cut_and_named() {
        let (mut s, ids) = session_with(|i, m| {
            m.title = "T".into();
            m.keywords = if i == 0 { (0..60).map(|n| format!("kw{n}")).collect() } else { vec!["one".into()] };
        });
        let r = s.execute("export.agencyCsv", &json!({"profile": "adobe", "ids": ids})).unwrap();
        let rows = parse(&text(&r));
        assert_eq!(rows[1][2].split(',').count(), ADOBE_KEYWORDS);
        assert!(rows[1][2].ends_with("kw49"), "order is kept, the tail is cut");
        let w = r["warnings"].as_array().unwrap();
        assert!(w.iter().any(|w| w["problem"].as_str().unwrap_or_default().contains("60 keywords")), "{w:?}");
        assert_eq!(rows[2][2], "one");
    }

    #[test]
    fn commas_and_quotes_in_text_stay_in_one_cell() {
        let (mut s, ids) = session_with(|_, m| {
            m.title = "Rain, \"again\"".into();
            m.keywords = vec!["wet".into()];
        });
        let r = s.execute("export.agencyCsv", &json!({"profile": "adobeStock", "ids": [ids[0]]})).unwrap();
        let rows = parse(&text(&r));
        assert_eq!(rows[1].len(), 5);
        assert_eq!(rows[1][1], "Rain, \"again\"");
        assert!(r["warnings"].as_array().unwrap().iter().any(|w| w["problem"].as_str().unwrap_or_default().contains("comma")));
    }

    #[test]
    fn a_formula_typed_as_a_title_is_not_left_live() {
        assert_eq!(cell("=SUM(A1)"), "'=SUM(A1)");
        assert_eq!(cell("-5"), "-5");
        assert_eq!(cell("-x"), "'-x");
    }

    #[test]
    fn alamy_keywords_fill_the_tiers_in_order_and_overflow_is_named() {
        let kw: Vec<String> = (0..200).map(|n| format!("keyword{n}")).collect();
        let (tiers, left) = alamy_tiers(&kw);
        assert!(len(&tiers[0]) <= ALAMY_TIERS[0] && len(&tiers[1]) <= ALAMY_TIERS[1] && len(&tiers[2]) <= ALAMY_TIERS[2]);
        assert!(tiers[0].starts_with("keyword0, keyword1"));
        assert!(left > 0 && tiers.iter().all(|t| !t.is_empty()));
        let (tiers, left) = alamy_tiers(&kw[..3]);
        assert_eq!((left, tiers[1].is_empty()), (0, true));
    }

    #[test]
    fn alamy_editorial_follows_the_releases() {
        let (mut s, ids) = session_with(|i, m| match i {
            0 => {
                m.licensing.model_release = ModelRelease::None;
                m.licensing.property_release = PropertyRelease::NotApplicable;
            }
            1 => {
                m.licensing.model_release = ModelRelease::Unlimited;
                m.licensing.property_release = PropertyRelease::NotApplicable;
            }
            _ => {}
        });
        let r = s.execute("export.agencyCsv", &json!({"profile": "alamy", "ids": ids})).unwrap();
        let rows = parse(&text(&r));
        assert_eq!((rows[1][10].as_str(), rows[2][10].as_str(), rows[3][10].as_str()), ("Yes", "No", ""));
        assert!(r["warnings"].as_array().unwrap().iter().any(|w| w["problem"].as_str().unwrap_or_default().contains("not set")));
    }

    #[test]
    fn stocksy_wants_ten_keywords() {
        let (mut s, ids) = session_with(|_, m| {
            m.title = "T".into();
            m.caption = "C".into();
            m.keywords = vec!["a".into(), "b".into()];
        });
        let r = s.execute("export.agencyCsv", &json!({"profile": "stocksy", "ids": [ids[0]]})).unwrap();
        assert!(r["warnings"].as_array().unwrap().iter().any(|w| w["problem"].as_str().unwrap_or_default().contains("at least 10")));
        assert!(r["note"].as_str().unwrap_or_default().contains("no CSV upload"));
    }

    #[test]
    fn an_unknown_profile_is_refused_with_the_choices() {
        let (mut s, ids) = session_with(|_, _| {});
        let err = s.execute("export.agencyCsv", &json!({"profile": "getty", "ids": ids})).unwrap_err();
        assert!(err.to_string().contains("adobeStock"), "{err}");
    }

    #[test]
    fn archive_csv_has_the_dublin_core_then_the_museum_fields() {
        let (mut s, ids) = session_with(|i, m| {
            m.title = "Pike Place, 1987".into();
            m.creator = "M. B.".into();
            m.copyright_url = "https://rightsstatements.org/vocab/InC/1.0/".into();
            m.keywords = vec!["market".into(), "Places|Seattle".into()];
            if i == 0 {
                m.licensing.active = true;
                m.licensing.accession = "2026.1.1".into();
                m.licensing.date_certainty = DateCertainty::Circa;
                m.licensing.object_name = "Print".into();
                m.licensing.measurements = "5 x 7 in".into();
                m.licensing.condition = "Good".into();
                m.licensing.original_location = "Box 4".into();
                m.licensing.date_earliest = "1986".into();
                m.licensing.date_latest = "1988".into();
            }
        });
        let r = s.execute("export.archiveCsv", &json!({"ids": ids})).unwrap();
        let rows = parse(&text(&r));
        assert_eq!(rows[0].len(), 26);
        assert_eq!(
            &rows[0][..15],
            [
                "Title",
                "Creator",
                "Subject",
                "Description",
                "Publisher",
                "Contributor",
                "Date",
                "Type",
                "Format",
                "Identifier",
                "Source",
                "Language",
                "Relation",
                "Coverage",
                "Rights"
            ]
        );
        let col = |name: &str| rows[0].iter().position(|h| h == name).unwrap_or(usize::MAX);
        assert_eq!(rows[1][col("Identifier")], "2026.1.1");
        assert_eq!(rows[1][col("Accession number")], "2026.1.1");
        assert_eq!(rows[1][col("Date certainty")], "Circa");
        assert_eq!(rows[1][col("Subject")], "market; Seattle");
        assert_eq!(rows[1][col("Rights label URI")], "https://rightsstatements.org/vocab/InC/1.0/");
        assert_eq!(rows[1][col("Measurements")], "5 x 7 in");
        assert_eq!(rows[1][col("Title")], "Pike Place, 1987");
        // a photo with no accession number stands in with its file name and is named in the warnings
        assert_ne!(rows[2][col("Identifier")], "");
        assert_eq!(rows[2][col("Accession number")], "");
        assert_eq!(r["warnings"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn an_album_is_exported_whole_and_a_file_is_written() {
        let mut s = Session::with_demo();
        let ids: Vec<u64> = s.catalog.photos().take(4).map(|p| p.id.0).collect();
        let album = s.execute("album.create", &json!({"name": "Test", "addSelected": false})).unwrap()["id"].as_u64().unwrap();
        s.execute("album.addPhotos", &json!({"id": album, "ids": ids})).unwrap();
        let n = ids.len();
        let dir = std::env::temp_dir().join(format!("lc-l3-{}", std::process::id()));
        assert!(std::fs::create_dir_all(&dir).is_ok());
        let path = dir.join("out.csv");
        let r = s.execute("export.archiveCsv", &json!({"album": album, "path": path.to_string_lossy()})).unwrap();
        assert_eq!(r["rows"], n);
        let written = std::fs::read_to_string(&path).unwrap_or_default();
        assert_eq!(parse(written.trim_start_matches('\u{feff}')).len(), n + 1);
        assert!(std::fs::remove_dir_all(&dir).is_ok());
    }
}
