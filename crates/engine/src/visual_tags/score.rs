//! Which of the user's words a picture's embedding is close enough to. The words come first (each embedded from
//! prompts such as "a photo of a bridge"); a picture is then one dot product with each. Only the user's own words
//! can ever be offered.

/// How many suggestions, and how sure each must be.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Params {
    /// The least cosine similarity a word may have (CLIP's matches sit around 0.25 to 0.32, the rest lower).
    pub min_cosine: f32,
    /// A word must be within this of the best one's score, so a photo of one thing doesn't get ten.
    pub band: f32,
    /// The most words offered for one photo.
    pub max: usize,
}

/// How much to offer: the three settings the app shows. These numbers are a starting point, to be tuned on real
/// photos (see `docs/personal/visual-tags.md`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sensitivity {
    Fewer,
    #[default]
    Balanced,
    More,
}

impl Sensitivity {
    pub const ALL: [Sensitivity; 3] = [Sensitivity::Fewer, Sensitivity::Balanced, Sensitivity::More];

    pub fn params(self) -> Params {
        match self {
            Sensitivity::Fewer => Params { min_cosine: 0.23, band: 0.03, max: 4 },
            Sensitivity::Balanced => Params { min_cosine: 0.21, band: 0.05, max: 6 },
            Sensitivity::More => Params { min_cosine: 0.19, band: 0.07, max: 10 },
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Sensitivity::Fewer => "fewer",
            Sensitivity::Balanced => "balanced",
            Sensitivity::More => "more",
        }
    }

    pub fn parse(id: &str) -> Option<Sensitivity> {
        Self::ALL.into_iter().find(|s| s.id() == id)
    }
}

/// The words, as unit vectors. A word can have several vectors (its synonyms): a picture's score for the word is its
/// best one.
#[derive(Clone, Debug, Default)]
pub struct Vocabulary {
    dim: usize,
    /// `rows × dim` values.
    rows: Vec<f32>,
    /// The word each row belongs to.
    owner: Vec<usize>,
    words: usize,
}

impl Vocabulary {
    /// `words` words, and for each row the word it belongs to and its unit vector. Rows of another length than the
    /// first, or naming a word out of range, are left out.
    pub fn new(words: usize, rows: impl IntoIterator<Item = (usize, Vec<f32>)>) -> Self {
        let mut v = Vocabulary { words, ..Default::default() };
        for (word, vector) in rows {
            if word >= words || vector.is_empty() || (v.dim != 0 && vector.len() != v.dim) {
                continue;
            }
            v.dim = vector.len();
            v.rows.extend(vector);
            v.owner.push(word);
        }
        v
    }

    /// How many words there are.
    pub fn words(&self) -> usize {
        self.words
    }

    pub fn is_empty(&self) -> bool {
        self.owner.is_empty()
    }

    /// Each word's best cosine with `picture` (`None` for a word with no vector).
    pub fn scores(&self, picture: &[f32]) -> Vec<Option<f32>> {
        let mut best: Vec<Option<f32>> = vec![None; self.words];
        if picture.len() != self.dim || self.dim == 0 {
            return best;
        }
        for (row, word) in self.rows.chunks_exact(self.dim).zip(&self.owner) {
            let cos: f32 = row.iter().zip(picture).map(|(a, b)| a * b).sum();
            if let Some(slot) = best.get_mut(*word)
                && cos.is_finite()
                && slot.is_none_or(|s| cos > s)
            {
                *slot = Some(cos);
            }
        }
        best
    }

    /// The words to offer for `picture`, best first, with their cosines: at least `min_cosine`, within `band` of the
    /// best word's, at most `max`, leaving out the words `skip` says no to (ones the photo has, or the user never wants).
    /// The band is measured from the best word of all, skipped or not: a photo of a bridge that already has "bridge"
    /// is not offered the next-best words as if they were close.
    pub fn suggest(&self, picture: &[f32], params: Params, skip: &dyn Fn(usize) -> bool) -> Vec<(usize, f32)> {
        let mut scored: Vec<(usize, f32)> = self.scores(picture).into_iter().enumerate().filter_map(|(w, s)| s.map(|s| (w, s))).collect();
        scored.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        let Some(&(_, top)) = scored.first() else { return Vec::new() };
        let floor = params.min_cosine.max(top - params.band);
        scored.into_iter().take_while(|(_, s)| *s >= floor).filter(|(w, _)| !skip(*w)).take(params.max).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unit(v: &[f32]) -> Vec<f32> {
        let n = v.iter().map(|a| a * a).sum::<f32>().sqrt();
        v.iter().map(|a| a / n).collect()
    }

    /// Words along the axes of a 4-d space; a picture is a mix.
    fn vocab() -> Vocabulary {
        Vocabulary::new(4, (0..4).map(|w| (w, (0..4).map(|i| if i == w { 1.0 } else { 0.0 }).collect())))
    }

    #[test]
    fn the_closest_word_comes_first_and_a_far_one_is_left_out() {
        let v = vocab();
        let picture = unit(&[0.9, 0.3, 0.05, 0.05]);
        let got = v.suggest(&picture, Params { min_cosine: 0.2, band: 1.0, max: 10 }, &|_| false);
        assert_eq!(got.iter().map(|g| g.0).collect::<Vec<_>>(), [0, 1], "word 0 then 1; 2 and 3 are below the floor");
        assert!(got[0].1 > got[1].1);
    }

    #[test]
    fn the_band_keeps_a_photo_of_one_thing_from_getting_many_words() {
        let v = vocab();
        let picture = unit(&[0.9, 0.5, 0.45, 0.4]);
        let wide = v.suggest(&picture, Params { min_cosine: 0.1, band: 1.0, max: 10 }, &|_| false).len();
        let tight = v.suggest(&picture, Params { min_cosine: 0.1, band: 0.05, max: 10 }, &|_| false).len();
        assert!(tight < wide, "{tight} < {wide}");
    }

    #[test]
    fn at_most_max_and_never_a_skipped_word() {
        let v = vocab();
        let picture = unit(&[1.0, 1.0, 1.0, 1.0]);
        let p = Params { min_cosine: 0.0, band: 1.0, max: 2 };
        assert_eq!(v.suggest(&picture, p, &|_| false).len(), 2);
        let got = v.suggest(&picture, p, &|w| w == 0 || w == 1);
        assert!(got.iter().all(|g| g.0 >= 2), "{got:?}");
    }

    #[test]
    fn a_word_with_synonyms_scores_by_its_best_vector() {
        // word 0 has a second vector along axis 1
        let v = Vocabulary::new(2, [(0, vec![1.0, 0.0]), (0, vec![0.0, 1.0]), (1, unit(&[1.0, 1.0]))]);
        let s = v.scores(&[0.0, 1.0]);
        assert!((s[0].unwrap() - 1.0).abs() < 1e-6, "its synonym matched exactly");
        assert!(s[1].unwrap() < 0.75);
    }

    #[test]
    fn a_picture_that_doesnt_fit_or_an_empty_vocabulary_offers_nothing() {
        assert!(vocab().suggest(&[1.0, 0.0], Sensitivity::More.params(), &|_| false).is_empty(), "wrong length");
        assert!(Vocabulary::default().suggest(&[], Sensitivity::More.params(), &|_| false).is_empty());
        let odd = Vocabulary::new(1, [(0, vec![1.0, 0.0]), (0, vec![1.0]), (5, vec![1.0, 0.0])]);
        assert_eq!(odd.words(), 1);
        assert_eq!(odd.scores(&[1.0, 0.0]), [Some(1.0)], "the rows that don't belong are left out");
    }

    #[test]
    fn more_sensitivity_offers_at_least_as_many() {
        let v = vocab();
        let picture = unit(&[0.5, 0.45, 0.4, 0.35]);
        let n = |s: Sensitivity| v.suggest(&picture, s.params(), &|_| false).len();
        assert!(n(Sensitivity::Fewer) <= n(Sensitivity::Balanced) && n(Sensitivity::Balanced) <= n(Sensitivity::More));
        assert_eq!(Sensitivity::parse("more"), Some(Sensitivity::More));
        assert_eq!(Sensitivity::parse("loud"), None);
    }
}
