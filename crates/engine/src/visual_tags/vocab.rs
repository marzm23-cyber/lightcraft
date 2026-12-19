//! The user's own words: which keywords can be suggested, what text stands for each, and who gets offered what.
//!
//! Only keywords the library already has (on a photo, or on the keyword list) are ever offered, so the model never
//! invents a tag. A keyword that names a person (or sits under one), and any the user asked never to be suggested, are
//! left out. A keyword's words are its last level (`Animals|Dog` is "dog") and its synonyms.

use std::collections::{HashMap, HashSet};

use super::score::{Params, Vocabulary};
use lightcraft_catalog::Catalog;
use lightcraft_catalog::keywords::{clean, is_under, same};

/// One suggestible keyword and the words that stand for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// The keyword as the library spells it (`Animals|Dog`).
    pub path: String,
    /// Its last level and its synonyms, each at least two characters with a letter in it.
    pub words: Vec<String>,
}

/// A word worth embedding: at least two characters, one of them a letter (a year or `x` says nothing about a picture).
fn usable(w: &str) -> bool {
    w.chars().count() >= 2 && w.chars().any(char::is_alphabetic)
}

/// The prompts one word is embedded from; its vector is their mean.
pub fn prompts(word: &str) -> [String; 2] {
    [format!("a photo of {word}"), word.to_string()]
}

/// What is looked up by for a word (its lower case).
pub fn word_key(word: &str) -> String {
    word.trim().to_lowercase()
}

/// Whether the keyword at `path` is a person's, or under one.
fn names_a_person(catalog: &Catalog, path: &str) -> bool {
    let mut upto = String::new();
    for level in path.split('|') {
        if !upto.is_empty() {
            upto.push('|');
        }
        upto.push_str(level);
        if catalog.keyword_info(&upto).is_some_and(|i| i.person) {
            return true;
        }
    }
    false
}

/// The keywords that can be suggested: every one a library photo has or the keyword list holds, except people and the
/// ones `skip` names (and what is under them). In path order.
pub fn entries(catalog: &Catalog, skip: &[String]) -> Vec<Entry> {
    let mut paths: HashMap<String, String> = HashMap::new();
    for (path, _) in catalog.keywords() {
        paths.entry(path.to_lowercase()).or_insert(path);
    }
    for listed in catalog.listed_keywords() {
        paths.entry(listed.path.to_lowercase()).or_insert_with(|| listed.path.clone());
    }
    let mut out: Vec<Entry> = paths
        .into_values()
        .filter(|p| !skip.iter().any(|s| is_under(p, s)) && !names_a_person(catalog, p))
        .filter_map(|path| {
            let leaf = path.rsplit('|').next().unwrap_or(&path).trim().to_string();
            let synonyms = catalog.keyword_info(&path).map(|i| i.synonyms.clone()).unwrap_or_default();
            let mut seen = HashSet::new();
            let words: Vec<String> =
                std::iter::once(leaf).chain(synonyms).map(|w| w.trim().to_string()).filter(|w| usable(w) && seen.insert(word_key(w))).collect();
            (!words.is_empty()).then_some(Entry { path, words })
        })
        .collect();
    out.sort_by_key(|a| a.path.to_lowercase());
    out
}

/// The words of `entries` that `vectors` (by [`word_key`]) has no vector for yet, each once.
pub fn missing_words(entries: &[Entry], vectors: &HashMap<String, Vec<f32>>) -> Vec<String> {
    let mut seen = HashSet::new();
    entries.iter().flat_map(|e| &e.words).filter(|w| !vectors.contains_key(&word_key(w)) && seen.insert(word_key(w))).cloned().collect()
}

/// The entries as the scoring sees them: one row per word that has a vector.
pub fn vocabulary(entries: &[Entry], vectors: &HashMap<String, Vec<f32>>) -> Vocabulary {
    let rows = entries.iter().enumerate().flat_map(|(i, e)| e.words.iter().filter_map(move |w| vectors.get(&word_key(w)).map(|v| (i, v.clone()))));
    Vocabulary::new(entries.len(), rows)
}

/// One keyword offered for a photo.
#[derive(Clone, Debug, PartialEq)]
pub struct Suggestion {
    pub keyword: String,
    /// The cosine between the picture and the keyword's best word (about 0.2 to 0.35 for a match).
    pub score: f32,
}

/// What to offer for a picture with `embedding`: the words close enough, leaving out a keyword the photo has (or is
/// implied by one it has: `Animals` when it has `Animals|Dog`) and any `turned_down` says no to.
pub fn suggest(
    vocab: &Vocabulary,
    entries: &[Entry],
    embedding: &[f32],
    params: Params,
    has: &[String],
    turned_down: &dyn Fn(&str) -> bool,
) -> Vec<Suggestion> {
    let cleaned: Vec<String> = has.iter().map(|k| clean(k)).collect();
    let skip = |i: usize| entries.get(i).is_none_or(|e| cleaned.iter().any(|k| same(k, &e.path) || is_under(k, &e.path)) || turned_down(&e.path));
    vocab
        .suggest(embedding, params, &skip)
        .into_iter()
        .filter_map(|(i, score)| entries.get(i).map(|e| Suggestion { keyword: e.path.clone(), score }))
        .collect()
}

#[cfg(test)]
mod tests {
    use lightcraft_catalog::keywords::KeywordInfo;
    use lightcraft_catalog::{Op, Photo, PhotoId, Source};

    use super::*;

    fn catalog(keywords_on_photos: &[&[&str]], listed: &[(&str, KeywordInfo)]) -> Catalog {
        let mut c = Catalog::default();
        for (i, ks) in keywords_on_photos.iter().enumerate() {
            let mut p = Photo::new(
                PhotoId(i as u64 + 1),
                Source::File { path: format!("/p/{i}.jpg") },
                &format!("{i}.jpg"),
                "JPEG",
                8,
                8,
                "2026-01-01T00:00:00",
            );
            p.meta.keywords = ks.iter().map(|k| k.to_string()).collect();
            c.apply(Op::AddPhoto { photo: Box::new(p) }).unwrap();
        }
        for (path, info) in listed {
            c.apply(Op::SetKeyword { path: path.to_string(), info: Some(info.clone()) }).unwrap();
        }
        c
    }

    fn info() -> KeywordInfo {
        serde_json::from_str("{}").unwrap()
    }

    fn paths(e: &[Entry]) -> Vec<&str> {
        e.iter().map(|e| e.path.as_str()).collect()
    }

    #[test]
    fn the_words_are_the_keywords_last_level_and_its_synonyms() {
        let dog = KeywordInfo { synonyms: vec!["puppy".into(), "x".into(), "Dog".into()], ..info() };
        let c = catalog(&[&["Animals|Dog", "Bridge"]], &[("Animals|Dog", dog)]);
        let e = entries(&c, &[]);
        assert_eq!(paths(&e), ["Animals|Dog", "Bridge"]);
        assert_eq!(e[0].words, ["Dog", "puppy"], "the leaf, a synonym; not a one-letter word and not the leaf twice");
    }

    #[test]
    fn a_listed_keyword_no_photo_has_is_still_a_word_the_user_chose() {
        let c = catalog(&[&["Bridge"]], &[("Night", info())]);
        assert_eq!(paths(&entries(&c, &[])), ["Bridge", "Night"]);
    }

    #[test]
    fn people_and_what_the_user_skipped_are_never_offered() {
        let person = KeywordInfo { person: true, ..info() };
        let c = catalog(&[&["People|Ann", "Places|Seattle|Pike Place", "Bridge", "2019"]], &[("People", person)]);
        // "People" is a person keyword: it and what is under it go; a number says nothing about a picture
        assert_eq!(paths(&entries(&c, &["places".to_string()])), ["Bridge"]);
        let c = catalog(&[&["Ann", "Bridge"]], &[("Ann", KeywordInfo { person: true, ..info() })]);
        assert_eq!(paths(&entries(&c, &[])), ["Bridge"]);
    }

    #[test]
    fn what_has_no_vector_is_asked_for_once() {
        let c = catalog(&[&["Dog"], &["dog", "Cat"]], &[]);
        let e = entries(&c, &[]);
        let mut have = HashMap::new();
        assert_eq!(missing_words(&e, &have).len(), 2, "Dog and dog are one word");
        have.insert("cat".to_string(), vec![1.0, 0.0]);
        assert_eq!(missing_words(&e, &have), ["Dog"]);
    }

    #[test]
    fn a_keyword_the_photo_has_or_implies_is_not_offered_again() {
        let c = catalog(&[&["Animals|Dog", "Animals", "Bridge", "Night"]], &[]);
        let e = entries(&c, &[]);
        // every word is the same direction as the picture, so each one would be a perfect match
        let vectors: HashMap<String, Vec<f32>> = e.iter().flat_map(|e| e.words.iter()).map(|w| (word_key(w), vec![1.0, 0.0])).collect();
        let v = vocabulary(&e, &vectors);
        let p = Params { min_cosine: 0.1, band: 1.0, max: 10 };
        let got = suggest(&v, &e, &[1.0, 0.0], p, &["animals|dog".to_string()], &|_| false);
        let names: Vec<&str> = got.iter().map(|s| s.keyword.as_str()).collect();
        assert!(!names.contains(&"Animals|Dog") && !names.contains(&"Animals"), "{names:?}");
        assert!(names.contains(&"Bridge") && names.contains(&"Night"));
        let got = suggest(&v, &e, &[1.0, 0.0], p, &[], &|k| k == "Bridge");
        assert!(got.iter().all(|s| s.keyword != "Bridge"), "turned down");
    }
}
