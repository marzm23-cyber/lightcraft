//! Licensing and archive fields: PLUS licensing data, IPTC rights and source fields, and an archive record.
//!
//! The standard fields are written to their standard XMP properties so other readers (exiftool, an
//! agency's uploader) see them; the archive fields have no standard home and go to the `lc:` namespace.
//! Rights label, copyright notice, copyright status and usage terms are the photo's existing
//! `copyright_url`, `copyright`, `copyright_status` and `usage_terms` fields: this module only names
//! the labels ([`RIGHTS_LABELS`]).
//!
//! Property names and vocabulary URIs follow the PLUS XMP namespace (`plus:`) and the IPTC Photo
//! Metadata Standard (`Iptc4xmpExt:DigitalSourceType`, the IPTC digital source type vocabulary).

use crate::XmpData;
use serde::{Deserialize, Serialize};

/// The PLUS XMP namespace URI (prefix `plus`).
pub const PLUS_NS: &str = "http://ns.useplus.org/ldf/xmp/1.0/";
const PLUS_VOCAB: &str = "http://ns.useplus.org/ldf/vocab/";
const IPTC_SOURCE_VOCAB: &str = "http://cv.iptc.org/newscodes/digitalsourcetype/";

/// A rights statement the photo can carry: its URI goes in `xmpRights:WebStatement`, its text in `dc:rights`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RightsLabel {
    pub id: &'static str,
    pub label: &'static str,
    pub uri: &'static str,
    pub text: &'static str,
}

/// The id of the label a photo gets until one is picked: Copyright Not Evaluated.
pub const DEFAULT_RIGHTS_LABEL: &str = "CNE";

/// RightsStatements.org statements, then Creative Commons licences and the public domain tools.
pub const RIGHTS_LABELS: &[RightsLabel] = &[
    RightsLabel {
        id: "CNE",
        label: "Not yet checked (Copyright Not Evaluated)",
        uri: "http://rightsstatements.org/vocab/CNE/1.0/",
        text: "Copyright Not Evaluated",
    },
    RightsLabel { id: "InC", label: "In copyright", uri: "http://rightsstatements.org/vocab/InC/1.0/", text: "In Copyright" },
    RightsLabel {
        id: "InC-EDU",
        label: "In copyright, educational use permitted",
        uri: "http://rightsstatements.org/vocab/InC-EDU/1.0/",
        text: "In Copyright - Educational Use Permitted",
    },
    RightsLabel {
        id: "InC-NC",
        label: "In copyright, non-commercial use permitted",
        uri: "http://rightsstatements.org/vocab/InC-NC/1.0/",
        text: "In Copyright - Non-Commercial Use Permitted",
    },
    RightsLabel {
        id: "InC-RUU",
        label: "In copyright, rights-holder unlocatable",
        uri: "http://rightsstatements.org/vocab/InC-RUU/1.0/",
        text: "In Copyright - Rights-holder(s) Unlocatable or Unidentifiable",
    },
    RightsLabel { id: "UND", label: "Copyright undetermined", uri: "http://rightsstatements.org/vocab/UND/1.0/", text: "Copyright Undetermined" },
    RightsLabel { id: "NKC", label: "No known copyright", uri: "http://rightsstatements.org/vocab/NKC/1.0/", text: "No Known Copyright" },
    RightsLabel {
        id: "NoC-US",
        label: "No copyright, United States",
        uri: "http://rightsstatements.org/vocab/NoC-US/1.0/",
        text: "No Copyright - United States",
    },
    RightsLabel { id: "CC-BY", label: "CC BY 4.0", uri: "https://creativecommons.org/licenses/by/4.0/", text: "CC BY 4.0" },
    RightsLabel { id: "CC-BY-SA", label: "CC BY-SA 4.0", uri: "https://creativecommons.org/licenses/by-sa/4.0/", text: "CC BY-SA 4.0" },
    RightsLabel { id: "CC-BY-NC", label: "CC BY-NC 4.0", uri: "https://creativecommons.org/licenses/by-nc/4.0/", text: "CC BY-NC 4.0" },
    RightsLabel { id: "CC-BY-NC-SA", label: "CC BY-NC-SA 4.0", uri: "https://creativecommons.org/licenses/by-nc-sa/4.0/", text: "CC BY-NC-SA 4.0" },
    RightsLabel { id: "CC-BY-ND", label: "CC BY-ND 4.0", uri: "https://creativecommons.org/licenses/by-nd/4.0/", text: "CC BY-ND 4.0" },
    RightsLabel { id: "CC-BY-NC-ND", label: "CC BY-NC-ND 4.0", uri: "https://creativecommons.org/licenses/by-nc-nd/4.0/", text: "CC BY-NC-ND 4.0" },
    RightsLabel { id: "CC0", label: "CC0 1.0 public domain dedication", uri: "https://creativecommons.org/publicdomain/zero/1.0/", text: "CC0 1.0" },
    RightsLabel {
        id: "PDM",
        label: "Public Domain Mark 1.0",
        uri: "https://creativecommons.org/publicdomain/mark/1.0/",
        text: "Public Domain Mark 1.0",
    },
];

/// The label with this id (`CNE`, `InC`, `CC-BY`…).
pub fn rights_label(id: &str) -> Option<&'static RightsLabel> {
    RIGHTS_LABELS.iter().find(|l| l.id.eq_ignore_ascii_case(id.trim()))
}

/// The label whose URI this is (a trailing slash and the scheme's `http`/`https` do not matter).
pub fn rights_label_for_uri(uri: &str) -> Option<&'static RightsLabel> {
    let key = |u: &str| u.trim().trim_end_matches('/').trim_start_matches("https://").trim_start_matches("http://").to_ascii_lowercase();
    let want = key(uri);
    (!want.is_empty()).then(|| RIGHTS_LABELS.iter().find(|l| key(l.uri) == want)).flatten()
}

macro_rules! vocab {
    ($(#[$m:meta])* $name:ident { $($var:ident = $id:literal, $label:literal, $uri:expr;)+ }) => {
        $(#[$m])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(rename_all = "camelCase")]
        pub enum $name {
            #[default]
            $($var,)+
        }
        impl $name {
            pub const ALL: &'static [$name] = &[$($name::$var,)+];
            /// The id used in commands and the catalog.
            pub fn id(self) -> &'static str {
                match self { $($name::$var => $id,)+ }
            }
            /// The name shown to people.
            pub fn label(self) -> &'static str {
                match self { $($name::$var => $label,)+ }
            }
            /// The vocabulary URI written to XMP; `None` for a value that is not written.
            pub fn uri(self) -> Option<String> {
                match self { $($name::$var => $uri,)+ }
            }
            /// An id as [`id`](Self::id) gives it.
            pub fn parse(s: &str) -> Option<Self> {
                let s = s.trim();
                Self::ALL.iter().copied().find(|v| v.id().eq_ignore_ascii_case(s))
            }
            /// The value a URI from the XMP names.
            pub fn from_uri(uri: &str) -> Option<Self> {
                let uri = uri.trim();
                Self::ALL.iter().copied().find(|v| v.uri().is_some_and(|u| u.eq_ignore_ascii_case(uri)))
            }
        }
    };
}

fn plus(code: &str) -> Option<String> {
    Some(format!("{PLUS_VOCAB}{code}"))
}

fn iptc(code: &str) -> Option<String> {
    Some(format!("{IPTC_SOURCE_VOCAB}{code}"))
}

vocab! {
    /// Model release status (`plus:ModelReleaseStatus`). `NotSet` is the gap: nothing is written.
    ModelRelease {
        NotSet = "notSet", "Not set", None;
        None = "none", "None", plus("MR-NON");
        NotApplicable = "notApplicable", "Not applicable", plus("MR-NAP");
        Unlimited = "unlimited", "Unlimited model releases", plus("MR-UMR");
        Limited = "limited", "Limited or incomplete model releases", plus("MR-LMR");
    }
}

vocab! {
    /// Property release status (`plus:PropertyReleaseStatus`). `NotSet` is the gap: nothing is written.
    PropertyRelease {
        NotSet = "notSet", "Not set", None;
        None = "none", "None", plus("PR-NON");
        NotApplicable = "notApplicable", "Not applicable", plus("PR-NAP");
        Unlimited = "unlimited", "Unlimited property releases", plus("PR-UPR");
        Limited = "limited", "Limited or incomplete property releases", plus("PR-LPR");
    }
}

vocab! {
    /// Data mining permission (`plus:DataMining`). `Unset` writes nothing.
    DataMining {
        Unset = "unset", "Not stated", None;
        Unspecified = "unspecified", "Unspecified", plus("DMI-UNSPECIFIED");
        Allowed = "allowed", "Allowed", plus("DMI-ALLOWED");
        AiTrainingProhibited = "aiTrainingProhibited", "Prohibited for AI training", plus("DMI-PROHIBITED-AIMLTRAINING");
        GenAiTrainingProhibited = "genAiTrainingProhibited", "Prohibited for generative AI training", plus("DMI-PROHIBITED-GENAIMLTRAINING");
        Prohibited = "prohibited", "Prohibited", plus("DMI-PROHIBITED");
    }
}

vocab! {
    /// How the picture came to be (`Iptc4xmpExt:DigitalSourceType`). `Auto` is filled from the file at write time.
    SourceType {
        Auto = "auto", "From the file", None;
        DigitalCapture = "digitalCapture", "Digital capture", iptc("digitalCapture");
        NegativeFilm = "negativeFilm", "Scan of a negative film", iptc("negativeFilm");
        PositiveFilm = "positiveFilm", "Scan of a positive film", iptc("positiveFilm");
        Print = "print", "Scan of a print", iptc("print");
    }
}

vocab! {
    /// How sure the date of an archive item is.
    DateCertainty {
        Unset = "unset", "Not stated", None;
        Exact = "exact", "Exact", None;
        Month = "month", "Month", None;
        Year = "year", "Year", None;
        Circa = "circa", "Circa", None;
        Decade = "decade", "Decade", None;
        Unknown = "unknown", "Unknown", None;
    }
}

/// A photo's licensing and archive record. Everything is optional; an untouched photo has the default.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Licensing {
    /// Set once any licensing field was edited: only then does the record reach the sidecar.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub active: bool,
    /// Credit line (`photoshop:Credit`); built from the creator and the licensor's name while empty ([`credit_line`]).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub credit_line: String,
    /// PLUS licensor (`plus:Licensor`): name, email, URL.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub licensor_name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub licensor_email: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub licensor_url: String,
    pub model_release: ModelRelease,
    pub property_release: PropertyRelease,
    pub data_mining: DataMining,
    pub source_type: SourceType,
    /// Accession number `year.group.item` (`dc:identifier`); once set it never changes.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub accession: String,
    pub date_certainty: DateCertainty,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub object_name: String,
    /// Earliest and latest possible date, for an item dated only to a range.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub date_earliest: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub date_latest: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub measurements: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub original_location: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub condition: String,
    /// Where a copied item came from (`dc:source`) and when it was looked up.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub source: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub access_date: String,
}

/// The credit line: the one set, else the creator and the licensor's name (`Creator / Licensor`).
pub fn credit_line(l: &Licensing, creator: &str) -> String {
    let set = l.credit_line.trim();
    if !set.is_empty() {
        return set.to_string();
    }
    [creator.trim(), l.licensor_name.trim()].iter().filter(|s| !s.is_empty()).copied().collect::<Vec<_>>().join(" / ")
}

/// What the licensing fields of a photo write: XML for the packet's description and `lc:` properties.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LicensingXmp {
    /// Elements to put inside the packet's `rdf:Description` (needs `xmlns:plus`, see [`inject_licensing`]).
    pub xml: String,
    /// `lc:` properties, `(local name, text)`.
    pub lc: Vec<(&'static str, String)>,
}

fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\t' | '\n' | '\r' => out.push(c),
            c if (c as u32) < 0x20 || c == '\u{fffe}' || c == '\u{ffff}' => {}
            c => out.push(c),
        }
    }
    out
}

fn nz(s: &str) -> Option<&str> {
    let s = s.trim();
    (!s.is_empty()).then_some(s)
}

impl Licensing {
    /// Whether nothing is set.
    pub fn is_blank(&self) -> bool {
        *self == Licensing::default()
    }

    /// The XMP this record writes. `creator` builds the credit line; `auto_source` is the digital source type to
    /// write while `source_type` is [`SourceType::Auto`] (from the file's type), `None` writes nothing then.
    /// Nothing is written until the record is `active`.
    pub fn to_xmp(&self, creator: &str, auto_source: Option<SourceType>) -> LicensingXmp {
        let mut out = LicensingXmp::default();
        if !self.active {
            return out;
        }
        let mut el = |name: &str, text: &str| out.xml.push_str(&format!("   <{name}>{}</{name}>\n", esc(text)));
        if let Some(a) = nz(&self.accession) {
            el("dc:identifier", a);
        }
        if let Some(s) = nz(&self.source) {
            el("dc:source", s);
        }
        let credit = credit_line(self, creator);
        if let Some(c) = nz(&credit) {
            el("photoshop:Credit", c);
        }
        let source = if self.source_type == SourceType::Auto { auto_source } else { Some(self.source_type) };
        if let Some(u) = source.and_then(SourceType::uri) {
            el("Iptc4xmpExt:DigitalSourceType", &u);
        }
        if let Some(u) = self.model_release.uri() {
            el("plus:ModelReleaseStatus", &u);
        }
        if let Some(u) = self.property_release.uri() {
            el("plus:PropertyReleaseStatus", &u);
        }
        if let Some(u) = self.data_mining.uri() {
            el("plus:DataMining", &u);
        }
        let parts =
            [("plus:LicensorName", &self.licensor_name), ("plus:LicensorEmail", &self.licensor_email), ("plus:LicensorURL", &self.licensor_url)];
        if parts.iter().any(|(_, v)| nz(v).is_some()) {
            out.xml.push_str("   <plus:Licensor>\n    <rdf:Seq>\n     <rdf:li rdf:parseType=\"Resource\">\n");
            for (name, v) in parts {
                if let Some(v) = nz(v) {
                    out.xml.push_str(&format!("      <{name}>{}</{name}>\n", esc(v)));
                }
            }
            out.xml.push_str("     </rdf:li>\n    </rdf:Seq>\n   </plus:Licensor>\n");
        }
        out.lc.push(("licensing", "1".into()));
        if self.date_certainty != DateCertainty::Unset {
            out.lc.push(("dateCertainty", self.date_certainty.id().into()));
        }
        // a source type picked by hand is kept as picked, so `Auto` stays Auto when read back
        if self.source_type != SourceType::Auto {
            out.lc.push(("sourceType", self.source_type.id().into()));
        }
        for (k, v) in [
            ("creditLine", &self.credit_line),
            ("objectName", &self.object_name),
            ("dateEarliest", &self.date_earliest),
            ("dateLatest", &self.date_latest),
            ("measurements", &self.measurements),
            ("originalLocation", &self.original_location),
            ("condition", &self.condition),
            ("accessDate", &self.access_date),
        ] {
            if let Some(v) = nz(v) {
                out.lc.push((k, v.to_string()));
            }
        }
        out
    }

    /// The record a packet holds, or `None` when it holds none: the packet says `lc:licensing`, or states a PLUS
    /// licensor, release or data mining field, or an accession number.
    pub fn from_xmp(d: &XmpData) -> Option<Licensing> {
        let text = |k: &str| d.values.get(k).and_then(|v| v.text()).map(str::to_string).filter(|s| !s.is_empty());
        let lc = |k: &str| d.properties.get(&format!("lc:{k}")).and_then(|v| v.first()).map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        let licensor = d.values.get("plus:Licensor").and_then(|v| v.items().first());
        let part = |k: &str| licensor.and_then(|l| l.field(k)).and_then(|v| v.text()).unwrap_or_default().to_string();
        let mut l = Licensing {
            active: lc("licensing").as_deref() == Some("1"),
            credit_line: lc("creditLine").unwrap_or_default(),
            licensor_name: part("plus:LicensorName"),
            licensor_email: part("plus:LicensorEmail"),
            licensor_url: part("plus:LicensorURL"),
            model_release: text("plus:ModelReleaseStatus").and_then(|u| ModelRelease::from_uri(&u)).unwrap_or_default(),
            property_release: text("plus:PropertyReleaseStatus").and_then(|u| PropertyRelease::from_uri(&u)).unwrap_or_default(),
            data_mining: text("plus:DataMining").and_then(|u| DataMining::from_uri(&u)).unwrap_or_default(),
            source_type: lc("sourceType").and_then(|s| SourceType::parse(&s)).unwrap_or_default(),
            accession: text("dc:identifier").unwrap_or_default(),
            date_certainty: lc("dateCertainty").and_then(|s| DateCertainty::parse(&s)).unwrap_or_default(),
            object_name: lc("objectName").unwrap_or_default(),
            date_earliest: lc("dateEarliest").unwrap_or_default(),
            date_latest: lc("dateLatest").unwrap_or_default(),
            measurements: lc("measurements").unwrap_or_default(),
            original_location: lc("originalLocation").unwrap_or_default(),
            condition: lc("condition").unwrap_or_default(),
            source: text("dc:source").unwrap_or_default(),
            access_date: lc("accessDate").unwrap_or_default(),
        };
        // a packet that is not ours but states PLUS data is read as ours
        let stated = !l.licensor_name.is_empty()
            || !l.licensor_email.is_empty()
            || !l.licensor_url.is_empty()
            || l.model_release != ModelRelease::NotSet
            || l.property_release != PropertyRelease::NotSet
            || l.data_mining != DataMining::Unset
            || !l.accession.is_empty();
        if !l.active && !stated {
            return None;
        }
        l.active = true;
        Some(l)
    }
}

/// Puts `xml` (from [`Licensing::to_xmp`]) into the `rdf:Description` of a packet [`crate::write_xmp_lc`] wrote,
/// declaring the `plus` namespace there. A packet without the expected layout is returned unchanged.
pub fn inject_licensing(packet: &str, xml: &str) -> String {
    if xml.is_empty() {
        return packet.to_string();
    }
    let open = "<rdf:Description rdf:about=\"\"";
    let close = "  </rdf:Description>";
    let (Some(o), Some(c)) = (packet.find(open), packet.rfind(close)) else { return packet.to_string() };
    if c < o {
        return packet.to_string();
    }
    let mut out = String::with_capacity(packet.len() + xml.len() + 64);
    out.push_str(&packet[..o + open.len()]);
    out.push_str(&format!("\n    xmlns:plus=\"{PLUS_NS}\""));
    out.push_str(&packet[o + open.len()..c]);
    out.push_str(xml);
    out.push_str(&packet[c..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn full() -> Licensing {
        Licensing {
            active: true,
            credit_line: String::new(),
            licensor_name: "Studio & Co".into(),
            licensor_email: "hello@example.test".into(),
            licensor_url: "https://example.test/".into(),
            model_release: ModelRelease::Limited,
            property_release: PropertyRelease::NotApplicable,
            data_mining: DataMining::AiTrainingProhibited,
            source_type: SourceType::NegativeFilm,
            accession: "2026.3.17".into(),
            date_certainty: DateCertainty::Circa,
            object_name: "Corner of 1st".into(),
            date_earliest: "1978".into(),
            date_latest: "1982-06".into(),
            measurements: "4 x 5 in".into(),
            original_location: "Box 12".into(),
            condition: "Fair, curled".into(),
            source: "Municipal archive <found>".into(),
            access_date: "2026-12-01".into(),
        }
    }

    fn round_trip(l: &Licensing, creator: &str) -> Option<Licensing> {
        let w = l.to_xmp(creator, None);
        let lc: Vec<(&str, &str)> = w.lc.iter().map(|(k, v)| (*k, v.as_str())).collect();
        let packet = inject_licensing(&crate::write_xmp_lc(&crate::Metadata::default(), &lc), &w.xml);
        Licensing::from_xmp(&crate::parse_xmp(&packet).expect("packet parses"))
    }

    #[test]
    fn every_field_survives_a_packet() {
        let l = full();
        assert_eq!(round_trip(&l, "Someone"), Some(l));
    }

    #[test]
    fn credit_line_is_built_until_one_is_set() {
        let mut l = Licensing { active: true, licensor_name: "Studio".into(), ..Default::default() };
        assert_eq!(credit_line(&l, "Ann"), "Ann / Studio");
        assert_eq!(credit_line(&l, ""), "Studio");
        l.credit_line = "Photo: Ann".into();
        assert_eq!(credit_line(&l, "Ann"), "Photo: Ann");
        let w = Licensing { active: true, licensor_name: "Studio".into(), ..Default::default() }.to_xmp("Ann", None);
        assert!(w.xml.contains("<photoshop:Credit>Ann / Studio</photoshop:Credit>"));
    }

    #[test]
    fn a_record_never_touched_writes_nothing() {
        let l = Licensing { data_mining: DataMining::Prohibited, ..Default::default() };
        assert_eq!(l.to_xmp("Ann", Some(SourceType::DigitalCapture)), LicensingXmp::default());
    }

    #[test]
    fn auto_source_type_follows_the_file_and_a_pick_wins() {
        let auto = Licensing { active: true, ..Default::default() };
        assert!(auto.to_xmp("", Some(SourceType::DigitalCapture)).xml.contains("digitalsourcetype/digitalCapture"));
        assert!(!auto.to_xmp("", None).xml.contains("DigitalSourceType"));
        let picked = Licensing { active: true, source_type: SourceType::PositiveFilm, ..Default::default() };
        assert!(picked.to_xmp("", Some(SourceType::DigitalCapture)).xml.contains("digitalsourcetype/positiveFilm"));
    }

    #[test]
    fn released_gaps_write_nothing_and_read_back_as_gaps() {
        let l = Licensing { active: true, accession: "2026.1.1".into(), ..Default::default() };
        let w = l.to_xmp("", None);
        assert!(!w.xml.contains("plus:ModelReleaseStatus") && !w.xml.contains("plus:PropertyReleaseStatus"));
        assert_eq!(round_trip(&l, "").map(|r| r.model_release), Some(ModelRelease::NotSet));
    }

    #[test]
    fn rights_labels_are_found_by_uri_however_it_is_spelled() {
        assert_eq!(rights_label_for_uri("https://rightsstatements.org/vocab/InC/1.0").map(|l| l.id), Some("InC"));
        assert_eq!(rights_label_for_uri("http://creativecommons.org/licenses/by/4.0/").map(|l| l.id), Some("CC-BY"));
        assert_eq!(rights_label_for_uri(""), None);
        assert!(RIGHTS_LABELS.iter().all(|l| rights_label(l.id) == Some(l)));
    }

    #[test]
    fn a_packet_from_another_app_with_plus_fields_is_read() {
        let packet = inject_licensing(
            &crate::write_xmp_lc(&crate::Metadata::default(), &[]),
            "   <plus:DataMining>http://ns.useplus.org/ldf/vocab/DMI-PROHIBITED</plus:DataMining>\n",
        );
        let l = Licensing::from_xmp(&crate::parse_xmp(&packet).expect("packet parses")).expect("licensing found");
        assert_eq!(l.data_mining, DataMining::Prohibited);
        assert!(Licensing::from_xmp(&crate::parse_xmp(&crate::write_xmp_lc(&crate::Metadata::default(), &[])).expect("parses")).is_none());
    }
}
