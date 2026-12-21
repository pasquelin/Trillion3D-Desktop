//! The search of the catalogue (`command.search`, docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md §3.12.2): a
//! lexical score, BM25F over four fields (the name, the summary, the details, the
//! examples), weighted per field before the saturation (Robertson, Zaragoza and Taylor,
//! CIKM 2004). Words are cut into runs of letters and digits, lowered, the stop words
//! dropped; each word gives its candidate forms (itself and what its English plural may come
//! from), and two words meet when they share one. The table of synonyms widens the query,
//! never the index. Built once, when the catalogue is frozen.

use std::borrow::Cow;

use t3dd_collections::FastMap;

use crate::settings::{SearchSettings, Stemming, bounds};

/// Fixed (structure): the four fields of a command the search reads, in the order of
/// `command.search.field_weights`: its name, its summary, its details, its examples.
pub const FIELDS: usize = 4;

/// Fixed (standard): what the inverse frequency of BM25 adds to the counts of the documents
/// that hold a term and of those that do not (Robertson and Spärck Jones), so that a term in
/// every document or in none keeps a finite weight.
const BM25_IDF_SMOOTHING: f64 = 0.5;

/// The table of synonyms shipped with the engine: the default of `command.search.synonyms`,
/// written by its own lot from the real catalogue.
pub const SHIPPED_SYNONYMS: &str = include_str!("../data/search_synonyms.tsv");

/// What is wrong with a table of synonyms.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum SynonymError {
    /// A line that is not two words separated by a tab.
    Line(usize),
    /// More pairs than the bound.
    TooMany(usize),
}

/// Reads a table of synonyms: one pair per line, `common word<TAB>word of the catalogue`;
/// a line starting with `#` and an empty line are skipped. At most
/// `bounds::SEARCH_SYNONYMS_MOST` pairs.
pub fn parse_synonyms(text: &str) -> Result<Vec<(String, String)>, SynonymError> {
    let mut pairs = Vec::new();
    let most = usize::try_from(bounds::SEARCH_SYNONYMS_MOST).unwrap_or(usize::MAX);
    for (number, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (from, to) = line
            .split_once('\t')
            .ok_or(SynonymError::Line(number + 1))?;
        let (from, to) = (from.trim(), to.trim());
        if from.is_empty() || to.is_empty() {
            return Err(SynonymError::Line(number + 1));
        }
        pairs.push((from.to_lowercase(), to.to_lowercase()));
        if pairs.len() > most {
            return Err(SynonymError::TooMany(pairs.len()));
        }
    }
    Ok(pairs)
}

/// The words of a text: runs of letters and digits, lowered, the stop words dropped.
fn words<'a>(text: &'a str, settings: &'a Rules) -> impl Iterator<Item = String> + 'a {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .filter(|word| !settings.stop_words.iter().any(|stop| stop == word))
}

/// The candidate forms of a word, each once: the word itself; without its final `s`,
/// unless it ends in `ss` (`cameras` → `camera`, `pauses` → `pause`); without its final
/// `es` after `s`, `x`, `ch` or `sh` (`statuses` → `status`, `boxes` → `box`); `-ies` as
/// `-y` (`entities` → `entity`). Two words meet when they share a form: `aliases` and
/// `alias`, `cases` and `case`, a singular and its plural whatever its ending. A word of
/// `command.search.short_word_letters` letters or fewer (shorter, a plural would fold to too
/// little to tell words apart), or with the plural not folded, is its only form.
fn forms(word: &str, rules: &Rules) -> Vec<String> {
    let mut forms = vec![word.to_owned()];
    if rules.stemming == Stemming::None || word.len() <= rules.short_word_letters {
        return forms;
    }
    let mut add = |form: String| {
        if !forms.contains(&form) {
            forms.push(form);
        }
    };
    if let Some(stem) = word.strip_suffix("ies") {
        add(format!("{stem}y"));
    }
    if let Some(stem) = word.strip_suffix('s')
        && !stem.ends_with('s')
    {
        add(stem.to_owned());
    }
    if let Some(stem) = word.strip_suffix("es")
        && ["s", "x", "ch", "sh"]
            .iter()
            .any(|ending| stem.ends_with(ending))
    {
        add(stem.to_owned());
    }
    forms
}

/// Whether one of `forms` is already held by one of `terms`: two words that share a form
/// meet the same commands, so the second would count them twice.
fn held<T: AsRef<[String]>>(terms: &[T], forms: &[String]) -> bool {
    terms
        .iter()
        .any(|term| term.as_ref().iter().any(|form| forms.contains(form)))
}

/// The rules of a search, from its settings.
struct Rules {
    stemming: Stemming,
    stop_words: Vec<String>,
    /// `command.search.short_word_letters`.
    short_word_letters: usize,
}

impl Rules {
    /// The rules of `settings`.
    fn of(settings: &SearchSettings) -> Self {
        Self {
            stemming: settings.stemming,
            stop_words: settings.stop_words.clone(),
            short_word_letters: usize::try_from(settings.short_word_letters).unwrap_or(usize::MAX),
        }
    }
}

/// One document of the index: the counts of its words, per field.
struct Document {
    counts: Vec<FastMap<String, u32>>,
    lengths: [f64; FIELDS],
}

/// The index of the catalogue.
pub struct SearchIndex {
    documents: Vec<Document>,
    averages: [f64; FIELDS],
    /// The words of each field, summed over the documents: what the averages of an index with
    /// more documents read (`search_with`).
    totals: [f64; FIELDS],
    frequencies: FastMap<String, u32>,
    rules: Rules,
    weights: [f64; FIELDS],
    k1: f64,
    b: f64,
    /// The table of synonyms by left word: the words its right words cut into, each with
    /// its forms, each once. Cut once, at the build; a search only looks words up.
    synonyms: FastMap<String, Vec<Vec<String>>>,
    /// The stop words that are left words of the table, found once at the build: a search
    /// looks up only these, most often none.
    stop_lefts: Vec<String>,
}

/// One hit of a search.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Hit {
    /// The rank of the command in the catalogue.
    pub rank: usize,
    /// Its score.
    pub score: f64,
}

impl SearchIndex {
    /// The index of `documents`, each the four fields of a command.
    pub fn build(documents: &[[&str; FIELDS]], settings: &SearchSettings) -> Self {
        let rules = Rules::of(settings);
        let (index_documents, totals, frequencies) = count_documents(documents, &rules);
        let averages = averages_of(totals, index_documents.len());
        let mut synonyms: FastMap<String, Vec<Vec<String>>> = FastMap::default();
        for (from, to) in &settings.synonyms {
            let widened = synonyms.entry(from.clone()).or_default();
            for word in words(to, &rules) {
                widened.push(forms(&word, &rules));
            }
        }
        for widened in synonyms.values_mut() {
            // Sorted first, so the word kept among those that share a form does not depend
            // on the order of the lines of the table.
            widened.sort();
            let mut kept: Vec<Vec<String>> = Vec::with_capacity(widened.len());
            for forms in widened.drain(..) {
                if !held(kept.as_slice(), &forms) {
                    kept.push(forms);
                }
            }
            *widened = kept;
        }
        // A left word whose right words are all stop words widens nothing.
        synonyms.retain(|_, widened| !widened.is_empty());
        let stop_lefts = rules
            .stop_words
            .iter()
            .filter(|stop| synonyms.contains_key(stop.as_str()))
            .cloned()
            .collect();
        Self {
            documents: index_documents,
            averages,
            totals,
            frequencies,
            rules,
            weights: settings.field_weights,
            k1: settings.bm25_k1,
            b: settings.bm25_b,
            synonyms,
            stop_lefts,
        }
    }

    /// The documents `documents` counted under the rules of this index: what a search reads
    /// after the documents of this one (`search_with`), the index itself never counted again
    /// (the commands a provider outside the host inscribed after those of the host,
    /// docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md §3.14.1).
    #[cfg(feature = "federation")]
    pub(crate) fn more_documents(&self, documents: &[[&str; FIELDS]]) -> MoreDocuments {
        let (documents, totals, frequencies) = count_documents(documents, &self.rules);
        MoreDocuments {
            documents,
            totals,
            frequencies,
        }
    }

    /// The commands that match `query` among the documents of this index then `more`, best
    /// first, at most `limit`, ranked as one index of both: the rank of a document of `more` is
    /// the number of documents of this index plus its rank in `more`.
    #[cfg(feature = "federation")]
    pub(crate) fn search_with(&self, more: &MoreDocuments, query: &str, limit: usize) -> Vec<Hit> {
        self.search_in(
            &Extra {
                documents: &more.documents,
                totals: more.totals,
                frequencies: Some(&more.frequencies),
            },
            query,
            limit,
        )
    }

    /// The commands that match `query`, best first, at most `limit`; equal scores keep the
    /// order of the catalogue, so the ranks are deterministic.
    pub fn search(&self, query: &str, limit: usize) -> Vec<Hit> {
        self.search_in(&Extra::NONE, query, limit)
    }

    /// The search of `query` among the documents of this index, then those of `more`.
    fn search_in(&self, more: &Extra<'_>, query: &str, limit: usize) -> Vec<Hit> {
        // Each word of the query once, with its forms: a word one of whose forms a term
        // already holds adds nothing.
        let mut terms: Vec<Cow<'_, [String]>> = Vec::new();
        for word in words(query, &self.rules) {
            // A word repeated as written is held already: no forms to make for it.
            if terms.iter().any(|term| term[0] == word) {
                continue;
            }
            let forms = forms(&word, &self.rules);
            if !held(terms.as_slice(), &forms) {
                terms.push(Cow::Owned(forms));
            }
        }
        if !self.synonyms.is_empty() {
            self.widen(query, &mut terms);
        }
        let count = self.documents.len() + more.documents.len();
        let total = count as f64;
        let averages = if more.documents.is_empty() {
            self.averages
        } else {
            let mut totals = self.totals;
            for (total, more) in totals.iter_mut().zip(more.totals) {
                *total += more;
            }
            averages_of(totals, count)
        };
        // Per word, its forms some document holds, each with its inverse frequency.
        let terms: Vec<Vec<(&str, f64)>> = terms
            .iter()
            .map(|forms| {
                forms
                    .iter()
                    .filter_map(|form| {
                        let idf = self.idf(form, more, total)?;
                        Some((form.as_str(), idf))
                    })
                    .collect::<Vec<_>>()
            })
            .filter(|forms| !forms.is_empty())
            .collect();
        let mut hits: Vec<Hit> = self
            .documents
            .iter()
            .chain(more.documents)
            .enumerate()
            .filter_map(|(rank, document)| {
                // A word scores by the best of its forms: met by one, never counted twice.
                let score: f64 = terms
                    .iter()
                    .map(|forms| {
                        forms
                            .iter()
                            .map(|(form, idf)| self.term_score(document, &averages, form, *idf))
                            .fold(0.0, f64::max)
                    })
                    .sum();
                (score > 0.0).then_some(Hit { rank, score })
            })
            .collect();
        hits.sort_by(|a, b| b.score.total_cmp(&a.score).then(a.rank.cmp(&b.rank)));
        hits.truncate(limit);
        hits
    }

    /// Widens `terms`, the words of `query`, by the right words of the synonyms whose left
    /// word the query holds: as one of its words or one of their forms, or as a stop word
    /// written in it. Only the words of the query are looked up, never the words a synonym
    /// brings: the result does not depend on the order of the table, and no pair chains to
    /// another. The right words are borrowed from the index, already cut.
    fn widen<'a>(&'a self, query: &str, terms: &mut Vec<Cow<'a, [String]>>) {
        let add = |terms: &mut Vec<Cow<'a, [String]>>, widened: &'a [Vec<String>]| {
            for forms in widened {
                if !held(terms.as_slice(), forms) {
                    terms.push(Cow::Borrowed(forms.as_slice()));
                }
            }
        };
        let asked = terms.len();
        for rank in 0..asked {
            for form in 0..terms[rank].len() {
                if let Some(widened) = self.synonyms.get(terms[rank][form].as_str()) {
                    add(terms, widened);
                }
            }
        }
        // A stop word is no term of the query, but it may be a left word.
        for stop in &self.stop_lefts {
            let written = query
                .split(|c: char| !c.is_alphanumeric())
                .any(|word| word.chars().flat_map(char::to_lowercase).eq(stop.chars()));
            if written && let Some(widened) = self.synonyms.get(stop.as_str()) {
                add(terms, widened);
            }
        }
    }

    /// The inverse frequency of `term` among the `total` documents; `None` when none holds it.
    fn idf(&self, term: &str, more: &Extra<'_>, total: f64) -> Option<f64> {
        let here = self.frequencies.get(term).copied();
        let there = more
            .frequencies
            .and_then(|frequencies| frequencies.get(term).copied());
        if here.is_none() && there.is_none() {
            return None;
        }
        let frequency = f64::from(here.unwrap_or(0).saturating_add(there.unwrap_or(0)));
        Some(
            (1.0 + (total - frequency + BM25_IDF_SMOOTHING) / (frequency + BM25_IDF_SMOOTHING))
                .ln(),
        )
    }

    /// The BM25F score of one term, of inverse frequency `idf`, in one document.
    fn term_score(
        &self,
        document: &Document,
        averages: &[f64; FIELDS],
        term: &str,
        idf: f64,
    ) -> f64 {
        let mut weighted = 0.0;
        for field in 0..FIELDS {
            let count = f64::from(document.counts[field].get(term).copied().unwrap_or(0));
            if count == 0.0 {
                continue;
            }
            let norm = 1.0 - self.b + self.b * document.lengths[field] / averages[field];
            weighted += self.weights[field] * count / norm;
        }
        if weighted == 0.0 {
            return 0.0;
        }
        idf * weighted * (self.k1 + 1.0) / (weighted + self.k1)
    }
}

/// Documents counted under the rules of an index, read after its own (`SearchIndex::search_with`).
#[cfg(feature = "federation")]
pub(crate) struct MoreDocuments {
    documents: Vec<Document>,
    totals: [f64; FIELDS],
    /// Words read from a catalogue another program wrote: a table seeded for the process.
    frequencies: t3dd_collections::SeededMap<String, u32>,
}

/// The documents a search reads after those of its index, borrowed: none for a search of the
/// index alone.
struct Extra<'a> {
    documents: &'a [Document],
    totals: [f64; FIELDS],
    frequencies: Option<&'a t3dd_collections::SeededMap<String, u32>>,
}

impl Extra<'_> {
    /// No document more.
    const NONE: Extra<'static> = Extra {
        documents: &[],
        totals: [0.0; FIELDS],
        frequencies: None,
    };
}

/// The number of documents each word appears in: a table whose keys the engine chooses, for the
/// frozen index; a table seeded for the process, for words read from a catalogue another program
/// wrote.
trait WordCounts: Default {
    /// One document more holds `word`.
    fn count(&mut self, word: &str);
}

impl WordCounts for FastMap<String, u32> {
    fn count(&mut self, word: &str) {
        *self.entry_ref(word).or_insert(0) += 1;
    }
}

#[cfg(feature = "federation")]
impl WordCounts for t3dd_collections::SeededMap<String, u32> {
    fn count(&mut self, word: &str) {
        *self.entry_ref(word).or_insert(0) += 1;
    }
}

/// The average length of each field of `count` documents whose fields hold `totals` words.
fn averages_of(totals: [f64; FIELDS], count: usize) -> [f64; FIELDS] {
    let count = count.max(1) as f64;
    totals.map(|total| (total / count).max(f64::MIN_POSITIVE))
}

/// The counts of the words of `documents` under `rules`: each document, the words of each field
/// summed over them, and the number of documents each word appears in.
fn count_documents<C: WordCounts>(
    documents: &[[&str; FIELDS]],
    rules: &Rules,
) -> (Vec<Document>, [f64; FIELDS], C) {
    let mut index_documents = Vec::with_capacity(documents.len());
    let mut frequencies = C::default();
    let mut totals = [0.0; FIELDS];
    for fields in documents {
        let mut counts: Vec<FastMap<String, u32>> = Vec::with_capacity(FIELDS);
        let mut lengths = [0.0; FIELDS];
        for (field, text) in fields.iter().enumerate() {
            let mut count: FastMap<String, u32> = FastMap::default();
            for word in words(text, rules) {
                lengths[field] += 1.0;
                // Counted under each of its forms: a query word meets it by any.
                for form in forms(&word, rules) {
                    *count.entry(form).or_insert(0) += 1;
                }
            }
            totals[field] += lengths[field];
            counts.push(count);
        }
        // The words of the document, each once: the keys of its tables of counts, a word
        // counted in the first field that holds it.
        for (field, count) in counts.iter().enumerate() {
            for word in count.keys() {
                if !counts[..field]
                    .iter()
                    .any(|before| before.contains_key(word))
                {
                    frequencies.count(word);
                }
            }
        }
        index_documents.push(Document { counts, lengths });
    }
    (index_documents, totals, frequencies)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn catalogue() -> Vec<[&'static str; FIELDS]> {
        vec![
            ["entity.list", "List the entities of a world.", "", ""],
            ["setting.set", "Set the value of one setting.", "", ""],
            ["scene.save", "Write the open scene to its file.", "", ""],
            [
                "frame.step",
                "Advance the simulation by fixed steps.",
                "",
                "{\"steps\":1}",
            ],
        ]
    }

    /// The default settings without the shipped table: the tests of the score do not move
    /// with it.
    fn plain() -> SearchSettings {
        SearchSettings {
            synonyms: Vec::new(),
            ..SearchSettings::default()
        }
    }

    #[test]
    fn search_plural_folded() {
        let index = SearchIndex::build(&catalogue(), &plain());
        assert_eq!(index.search("entities", 3)[0].rank, 0);
        assert_eq!(index.search("settings", 3)[0].rank, 1);
        let none = SearchIndex::build(
            &catalogue(),
            &SearchSettings {
                stemming: Stemming::None,
                ..plain()
            },
        );
        assert!(none.search("entities", 3).iter().all(|hit| hit.rank != 1));
    }

    /// The rules of the default settings, the plural folded.
    fn plural() -> Rules {
        Rules::of(&SearchSettings {
            stemming: Stemming::Plural,
            ..plain()
        })
    }

    /// Whether two words share a form.
    fn meet(first: &str, second: &str) -> bool {
        let second = forms(second, &plural());
        forms(first, &plural())
            .iter()
            .any(|form| second.contains(form))
    }

    #[test]
    fn a_plural_meets_its_singular_whatever_its_ending() {
        for (plural, singular) in [
            ("pauses", "pause"),
            ("causes", "cause"),
            ("houses", "house"),
            ("aliases", "alias"),
            ("atlases", "atlas"),
            ("cameras", "camera"),
            ("schemas", "schema"),
            ("areas", "area"),
            ("cases", "case"),
            ("phases", "phase"),
            ("statuses", "status"),
            ("releases", "release"),
            ("databases", "database"),
            ("classes", "class"),
            ("boxes", "box"),
            ("entities", "entity"),
        ] {
            assert!(meet(plural, singular), "{plural} / {singular}");
            assert!(meet(singular, plural), "{singular} / {plural}");
        }
        // A singular in `ss` keeps its `s`.
        assert_eq!(forms("class", &plural()), ["class"]);
        assert!(!meet("pause", "phase"));
        let documents = vec![
            ["scene.camera", "Give the camera of a scene.", "", ""],
            ["job.pause", "Pause a job.", "", ""],
            ["job.status", "Give the status of a job.", "", ""],
        ];
        let index = SearchIndex::build(&documents, &plain());
        assert_eq!(index.search("cameras", 1)[0].rank, 0);
        assert_eq!(index.search("pauses", 1)[0].rank, 1);
        assert_eq!(index.search("statuses", 1)[0].rank, 2);
    }

    #[test]
    fn short_words_follow_their_setting() {
        // `ids` is of three letters: by default its only form, so it does not meet `id`; a
        // word of two letters or fewer kept whole, it folds to `id`.
        let documents = vec![["entity.get", "Give the entity of an id.", "", ""]];
        let by_default = SearchIndex::build(&documents, &plain());
        assert!(by_default.search("ids", 1).is_empty());
        let shorter = SearchIndex::build(
            &documents,
            &SearchSettings {
                short_word_letters: 2,
                ..plain()
            },
        );
        assert_eq!(shorter.search("ids", 1)[0].rank, 0);
    }

    #[test]
    fn search_stop_words_ignored() {
        let index = SearchIndex::build(&catalogue(), &plain());
        assert!(index.search("the of a", 3).is_empty());
        assert_eq!(index.search("the scene", 3)[0].rank, 2);
    }

    #[test]
    fn search_field_weights_applied() {
        let documents = vec![
            ["alpha.get", "Read beta.", "", ""],
            ["beta.get", "Read alpha.", "", ""],
        ];
        let by_name = SearchIndex::build(&documents, &plain());
        assert_eq!(by_name.search("beta", 2)[0].rank, 1);
        let by_summary = SearchIndex::build(
            &documents,
            &SearchSettings {
                field_weights: [0.5, 3.0, 1.0, 1.0],
                ..plain()
            },
        );
        assert_eq!(by_summary.search("beta", 2)[0].rank, 0);
    }

    #[test]
    fn synonyms_widen_the_query() {
        // `progress` is in no command: only the pair finds the command that holds `step`,
        // and the plural of the query meets the left word.
        assert!(
            SearchIndex::build(&catalogue(), &plain())
                .search("progresses", 3)
                .is_empty()
        );
        let index = SearchIndex::build(
            &catalogue(),
            &SearchSettings {
                synonyms: vec![("progress".to_owned(), "step".to_owned())],
                ..plain()
            },
        );
        assert_eq!(index.search("progresses", 3)[0].rank, 3);
    }

    #[test]
    fn synonyms_never_chain_whatever_their_order() {
        // `progress` → `step` and `step` → `entity`: the query `progresses` brings `step`
        // only, in both orders of the table; `entity` would bring the first command, and a
        // dead widening nothing, as `progress` is in no command.
        let pairs = [
            ("progress".to_owned(), "step".to_owned()),
            ("step".to_owned(), "entity".to_owned()),
        ];
        let mut found = Vec::new();
        for synonyms in [pairs.to_vec(), pairs.iter().rev().cloned().collect()] {
            let index = SearchIndex::build(
                &catalogue(),
                &SearchSettings {
                    synonyms,
                    ..plain()
                },
            );
            let hits = index.search("progresses", 4);
            assert_eq!(
                hits.iter().map(|hit| hit.rank).collect::<Vec<_>>(),
                [3],
                "only the command that holds `step`"
            );
            found.push(hits);
        }
        assert_eq!(found[0], found[1]);
    }

    #[test]
    fn a_word_whose_form_is_held_counts_once() {
        // `lists` holds the form `list`: the right word `list` of `view` adds nothing, and
        // `steps` adds nothing after `step`.
        let index = SearchIndex::build(
            &catalogue(),
            &SearchSettings {
                synonyms: vec![("view".to_owned(), "list".to_owned())],
                ..plain()
            },
        );
        assert_eq!(index.search("view lists", 4), index.search("lists", 4));
        assert_eq!(index.search("step steps", 4), index.search("step", 4));
        assert_eq!(index.search("steps step", 4), index.search("steps", 4));
    }

    #[test]
    fn right_word_kept_whatever_the_order_of_the_lines() {
        // `list` and `lists` share a form, so one of them is kept for `view`; `lists` alone
        // would score the second command higher, by its rarer form.
        let documents = vec![
            ["entity.list", "Give the entities.", "", ""],
            ["frame.read", "Read the lists of the frame.", "", ""],
            ["scene.read", "Read the scene.", "", ""],
        ];
        let pairs = [
            ("view".to_owned(), "list".to_owned()),
            ("view".to_owned(), "lists".to_owned()),
        ];
        let [first, second] =
            [pairs.to_vec(), pairs.iter().rev().cloned().collect()].map(|synonyms| {
                SearchIndex::build(
                    &documents,
                    &SearchSettings {
                        synonyms,
                        ..plain()
                    },
                )
                .search("view", 3)
            });
        assert!(!first.is_empty());
        assert_eq!(first, second);
    }

    #[test]
    fn shipped_synonyms_read_and_bounded() -> Result<(), SynonymError> {
        let pairs = parse_synonyms(SHIPPED_SYNONYMS)?;
        assert!(
            u32::try_from(pairs.len()).is_ok_and(|count| count <= bounds::SEARCH_SYNONYMS_MOST)
        );
        assert_eq!(
            parse_synonyms("move\tset\n# note\n\n")?,
            [("move".to_owned(), "set".to_owned())]
        );
        assert_eq!(parse_synonyms("one word"), Err(SynonymError::Line(1)));
        let many: String = (0..=bounds::SEARCH_SYNONYMS_MOST)
            .map(|rank| format!("a{rank}\tb\n"))
            .collect();
        assert!(matches!(
            parse_synonyms(&many),
            Err(SynonymError::TooMany(_))
        ));
        Ok(())
    }
}
