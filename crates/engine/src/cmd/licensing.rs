//! Licensing and archive fields (milestone L1): the keys `photo.setMeta` and metadata presets take beside the
//! descriptive ones, the accession numbers, and the check of what a photo still lacks before it is licensed.
//!
//! The record itself is [`lightcraft_meta::Licensing`] in `Meta::licensing`; the rights label, copyright notice,
//! copyright status and usage terms stay the photo's existing fields.

use lightcraft_catalog::{Meta, Op};
use lightcraft_meta::{DEFAULT_RIGHTS_LABEL, DataMining, DateCertainty, ModelRelease, PropertyRelease, SourceType};
use serde_json::{Value, json};

use super::{CommandSpec, bad, cmd, has_selection};
use crate::{Result, Session};

/// The `photo.setMeta` keys that edit the licensing record (and the rights label, which sets the copyright URL).
pub const KEYS: &[&str] = &[
    "rightsLabel",
    "creditLine",
    "licensorName",
    "licensorEmail",
    "licensorUrl",
    "modelRelease",
    "propertyRelease",
    "dataMining",
    "sourceType",
    "accession",
    "dateCertainty",
    "objectName",
    "dateEarliest",
    "dateLatest",
    "measurements",
    "originalLocation",
    "condition",
    "source",
    "accessDate",
];

/// A parsed edit of the licensing keys in a parameter object: only the keys given are set.
#[derive(Clone, Debug, Default)]
pub struct LicensingEdit {
    values: Vec<(&'static str, Value)>,
    label: Option<&'static lightcraft_meta::RightsLabel>,
    model_release: Option<ModelRelease>,
    property_release: Option<PropertyRelease>,
    data_mining: Option<DataMining>,
    source_type: Option<SourceType>,
    date_certainty: Option<DateCertainty>,
}

fn id_list<T: Copy>(all: &[T], id: fn(T) -> &'static str) -> String {
    all.iter().map(|v| id(*v)).collect::<Vec<_>>().join(", ")
}

impl LicensingEdit {
    /// The licensing keys of `p`, checked, or `None` when it names none. `cmd` names the command in an error.
    pub fn from_params(p: &Value, cmd: &str) -> Result<Option<LicensingEdit>> {
        let mut edit = LicensingEdit::default();
        let mut any = false;
        for key in KEYS {
            let Some(v) = p.get(*key) else { continue };
            any = true;
            let text = match v {
                Value::String(t) => t.trim().to_string(),
                Value::Null => String::new(),
                _ => return Err(bad(cmd, format!("`{key}` must be text"))),
            };
            let unknown = |options: String| bad(cmd, format!("{key} `{text}`: unknown, use one of {options}"));
            match *key {
                "rightsLabel" => {
                    if !text.is_empty() {
                        let ids = lightcraft_meta::RIGHTS_LABELS.iter().map(|l| l.id).collect::<Vec<_>>().join(", ");
                        edit.label = Some(lightcraft_meta::rights_label(&text).ok_or_else(|| unknown(ids))?);
                    }
                }
                "modelRelease" => {
                    edit.model_release = Some(ModelRelease::parse(&text).ok_or_else(|| unknown(id_list(ModelRelease::ALL, ModelRelease::id)))?)
                }
                "propertyRelease" => {
                    edit.property_release =
                        Some(PropertyRelease::parse(&text).ok_or_else(|| unknown(id_list(PropertyRelease::ALL, PropertyRelease::id)))?)
                }
                "dataMining" => edit.data_mining = Some(DataMining::parse(&text).ok_or_else(|| unknown(id_list(DataMining::ALL, DataMining::id)))?),
                "sourceType" => edit.source_type = Some(SourceType::parse(&text).ok_or_else(|| unknown(id_list(SourceType::ALL, SourceType::id)))?),
                "dateCertainty" => {
                    edit.date_certainty = Some(DateCertainty::parse(&text).ok_or_else(|| unknown(id_list(DateCertainty::ALL, DateCertainty::id)))?)
                }
                _ => edit.values.push((key, Value::String(text))),
            }
        }
        Ok(any.then_some(edit))
    }

    /// Apply the edit to `m`. The first edit of a photo's licensing record switches it on and fills what has a default
    /// (the rights label Copyright Not Evaluated, data mining prohibited for AI training) unless this edit sets it.
    /// An accession number already set is never changed.
    pub fn apply(&self, m: &mut Meta) -> std::result::Result<(), String> {
        let first = !m.licensing.active;
        m.licensing.active = true;
        if first {
            if m.copyright_url.trim().is_empty() && self.label.is_none() {
                self.set_label(m, DEFAULT_RIGHTS_LABEL);
            }
            if m.licensing.data_mining == DataMining::Unset && self.data_mining.is_none() {
                m.licensing.data_mining = DataMining::AiTrainingProhibited;
            }
        }
        if let Some(l) = self.label {
            self.set_label(m, l.id);
        }
        let l = &mut m.licensing;
        if let Some(v) = self.model_release {
            l.model_release = v;
        }
        if let Some(v) = self.property_release {
            l.property_release = v;
        }
        if let Some(v) = self.data_mining {
            l.data_mining = v;
        }
        if let Some(v) = self.source_type {
            l.source_type = v;
        }
        if let Some(v) = self.date_certainty {
            l.date_certainty = v;
        }
        for (key, v) in &self.values {
            let text = v.as_str().unwrap_or_default().to_string();
            match *key {
                "creditLine" => l.credit_line = text,
                "licensorName" => l.licensor_name = text,
                "licensorEmail" => l.licensor_email = text,
                "licensorUrl" => l.licensor_url = text,
                "objectName" => l.object_name = text,
                "dateEarliest" => l.date_earliest = text,
                "dateLatest" => l.date_latest = text,
                "measurements" => l.measurements = text,
                "originalLocation" => l.original_location = text,
                "condition" => l.condition = text,
                "source" => l.source = text,
                "accessDate" => l.access_date = text,
                "accession" => {
                    if !l.accession.is_empty() && l.accession != text {
                        return Err(format!("accession number {} is already set and never changes", l.accession));
                    }
                    l.accession = text;
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// The label's URI goes to `copyright_url`; its text to the copyright notice while that is empty or another label's text.
    fn set_label(&self, m: &mut Meta, id: &str) {
        let Some(label) = lightcraft_meta::rights_label(id) else { return };
        m.copyright_url = label.uri.to_string();
        let notice = m.copyright.trim();
        if notice.is_empty() || lightcraft_meta::RIGHTS_LABELS.iter().any(|l| l.text == notice) {
            m.copyright = label.text.to_string();
        }
    }
}

/// What a photo still lacks before it can be licensed (a gap never blocks anything).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gap {
    ModelRelease,
    PropertyRelease,
    Caption,
    Keywords,
}

impl Gap {
    pub const ALL: [Gap; 4] = [Gap::ModelRelease, Gap::PropertyRelease, Gap::Caption, Gap::Keywords];

    pub fn id(self) -> &'static str {
        match self {
            Gap::ModelRelease => "modelRelease",
            Gap::PropertyRelease => "propertyRelease",
            Gap::Caption => "caption",
            Gap::Keywords => "keywords",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Gap::ModelRelease => "model release status",
            Gap::PropertyRelease => "property release status",
            Gap::Caption => "caption",
            Gap::Keywords => "keywords",
        }
    }
}

/// The gaps in a photo's metadata.
pub fn gaps(m: &Meta) -> Vec<Gap> {
    Gap::ALL
        .into_iter()
        .filter(|g| match g {
            Gap::ModelRelease => m.licensing.model_release == ModelRelease::NotSet,
            Gap::PropertyRelease => m.licensing.property_release == PropertyRelease::NotSet,
            Gap::Caption => m.caption.trim().is_empty(),
            Gap::Keywords => m.keywords.is_empty(),
        })
        .collect()
}

/// The next free item number of accession `year.group.`: one more than the highest in the library.
fn next_item(s: &Session, year: &str, group: u32) -> u32 {
    let prefix = format!("{year}.{group}.");
    s.catalog
        .photos()
        .filter_map(|p| p.meta.licensing.accession.strip_prefix(&prefix).and_then(|n| n.parse::<u32>().ok()))
        .max()
        .map_or(1, |n| n.saturating_add(1))
}

fn assign_accession(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "licensing.assignAccession";
    let group = match p.get("group") {
        None | Some(Value::Null) => 1,
        Some(v) => v.as_u64().filter(|g| (1..=9999).contains(g)).ok_or_else(|| bad(C, "`group` must be a whole number from 1 to 9999"))? as u32,
    };
    let year: String = (s.clock)().chars().take(4).collect();
    if year.len() != 4 || !year.chars().all(|c| c.is_ascii_digit()) {
        return Err(bad(C, "the clock gave no year"));
    }
    let targets = s.targets(p)?;
    let mut item = next_item(s, &year, group);
    let mut ops = Vec::new();
    let mut assigned = Vec::new();
    for id in targets {
        let Some(ph) = s.catalog.photo(id) else { continue };
        if !ph.meta.licensing.accession.is_empty() {
            continue;
        }
        let mut m = ph.meta.clone();
        m.licensing.active = true;
        m.licensing.accession = format!("{year}.{group}.{item}");
        assigned.push(json!({"id": id.0, "accession": m.licensing.accession}));
        item = item.saturating_add(1);
        ops.push(Op::SetMeta { id, meta: Box::new(m) });
    }
    if !ops.is_empty() {
        s.commit("Assign Accession Numbers", Op::Batch { ops })?;
    }
    Ok(json!({"assigned": assigned}))
}

fn ready_check(s: &mut Session, p: &Value) -> Result<Value> {
    let targets = s.targets(p)?;
    let mut counts = [0usize; 4];
    let mut photos = 0usize;
    let mut ready = 0usize;
    for id in &targets {
        let Some(ph) = s.catalog.photo(*id) else { continue };
        photos += 1;
        let missing = gaps(&ph.meta);
        if missing.is_empty() {
            ready += 1;
        }
        for g in missing {
            if let Some(i) = Gap::ALL.iter().position(|a| *a == g) {
                counts[i] += 1;
            }
        }
    }
    let missing: serde_json::Map<String, Value> =
        Gap::ALL.iter().zip(counts).filter(|(_, n)| *n > 0).map(|(g, n)| (g.id().to_string(), json!(n))).collect();
    Ok(json!({"photos": photos, "ready": ready, "missing": missing}))
}

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            explicit_targets: true,
            ..cmd!(
                "licensing.assignAccession",
                "Assign Accession Numbers",
                [],
                None,
                "{ids?, group?: 1..9999 (default 1)} — gives each photo without one the next year.group.item number, in the order of `ids`; a number already set is never changed → {assigned: [{id, accession}]}",
                has_selection,
                assign_accession
            )
        },
        CommandSpec {
            explicit_targets: true,
            ..cmd!(
                read "licensing.readyCheck",
                "Ready to License",
                [],
                None,
                "{ids?} → {photos, ready, missing: {modelRelease?, propertyRelease?, caption?, keywords?: photos lacking it}}",
                has_selection,
                ready_check
            )
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edit(p: Value) -> LicensingEdit {
        LicensingEdit::from_params(&p, "t").expect("valid").expect("has licensing keys")
    }

    #[test]
    fn the_first_edit_switches_the_record_on_with_the_defaults() {
        let mut m = Meta::default();
        edit(json!({"licensorName": "Studio"})).apply(&mut m).expect("applies");
        assert!(m.licensing.active);
        assert_eq!(m.licensing.data_mining, DataMining::AiTrainingProhibited);
        assert_eq!(lightcraft_meta::rights_label_for_uri(&m.copyright_url).map(|l| l.id), Some(DEFAULT_RIGHTS_LABEL));
        assert_eq!(m.copyright, "Copyright Not Evaluated");
    }

    #[test]
    fn a_label_picked_keeps_a_notice_the_photographer_wrote() {
        let mut m = Meta { copyright: "© Ann 2026".into(), ..Default::default() };
        edit(json!({"rightsLabel": "InC"})).apply(&mut m).expect("applies");
        assert_eq!(m.copyright, "© Ann 2026");
        assert_eq!(lightcraft_meta::rights_label_for_uri(&m.copyright_url).map(|l| l.id), Some("InC"));
        // a notice that is only a label's text follows the label
        let mut m = Meta::default();
        edit(json!({"rightsLabel": "CNE"})).apply(&mut m).expect("applies");
        edit(json!({"rightsLabel": "InC"})).apply(&mut m).expect("applies");
        assert_eq!(m.copyright, "In Copyright");
    }

    #[test]
    fn a_choice_made_beats_the_defaults_and_an_accession_never_changes() {
        let mut m = Meta::default();
        edit(json!({"dataMining": "allowed", "accession": "2026.1.1"})).apply(&mut m).expect("applies");
        assert_eq!(m.licensing.data_mining, DataMining::Allowed);
        edit(json!({"accession": "2026.1.1"})).apply(&mut m).expect("same number is fine");
        assert!(edit(json!({"accession": "2026.1.2"})).apply(&mut m).is_err());
        assert_eq!(m.licensing.accession, "2026.1.1");
    }

    #[test]
    fn a_bad_value_is_refused_with_the_choices() {
        let err = LicensingEdit::from_params(&json!({"dataMining": "sometimes"}), "photo.setMeta").expect_err("unknown value");
        assert!(err.to_string().contains("aiTrainingProhibited"), "{err}");
        assert!(LicensingEdit::from_params(&json!({"title": "x"}), "t").expect("fine").is_none());
    }

    #[test]
    fn gaps_list_what_is_missing() {
        let mut m = Meta::default();
        assert_eq!(gaps(&m).len(), 4);
        m.caption = "A bridge".into();
        m.keywords.push("bridge".into());
        m.licensing.model_release = ModelRelease::NotApplicable;
        m.licensing.property_release = PropertyRelease::Unlimited;
        assert!(gaps(&m).is_empty());
    }
}
