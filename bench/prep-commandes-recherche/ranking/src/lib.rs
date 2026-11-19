//! The reference loop of the preparatory bench `prep-commandes-recherche`: BM25, the public
//! formula, over a catalogue of commands, a query expanded by a table of synonyms when there is
//! one. Nothing of the engine: the engine's `command.search` is its own code, judged later by
//! the same bench on the same intentions (README.md of the bench, the blocked part).
//!
//! - **Words.** The words of a text are its runs of letters and digits (Unicode), lowercased;
//!   every other character separates two words. A command's name gives its words the same way
//!   (`scene.object.set`: `scene`, `object`, `set`). No stemming, no word left out: the design
//!   asks for a lexical score and says no more (a question for its architect, README.md).
//! - **Score.** For each distinct word `t` of the query and each command `d` that has it:
//!   `idf(t) · tf · (k1 + 1) / (tf + k1 · (1 − b + b · len(d) / avglen))`, summed over the
//!   words, where `tf` is how many times `d` has `t`, `len(d)` its number of words, `avglen`
//!   the mean over the catalogue, and `idf(t) = ln(1 + (N − n + 0.5) / (n + 0.5))` for `N`
//!   commands of which `n` have `t` (the form that is never negative). The words are summed in
//!   one order, that of their numbers in the index: a score is the same from one run to the
//!   next on the same machine and the same system. Not beyond: `f64::ln` comes from the
//!   system's mathematics library, which may round its last bit otherwise elsewhere.
//! - **Order.** The highest score first; two equal scores, the name first in byte order. A
//!   command that has no word of the query is not a result.
//! - **Synonyms.** A couple of the table is everyday words and the words they stand for. When
//!   the words of the left side follow one another in the query, the words of the right side
//!   join the query (each word counted once).
//!
//! A search is written to allocate nothing once its buffers have grown to the largest query, so
//! that the timed loop of the bench measures the score, not the allocator; this is neither
//! counted nor proved here.

use std::cmp::Ordering;
use std::collections::HashMap;

/// The two parameters of BM25.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bm25 {
    /// How fast the weight of a repeated word saturates.
    pub k1: f64,
    /// How much a long description is held against a command, from 0 (not at all) to 1.
    pub b: f64,
}

/// One command of a catalogue: its name, and the text that describes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Document {
    /// The name, `domain.verb` and its forms.
    pub name: String,
    /// What describes it: a summary, the text of a table, or both.
    pub text: String,
}

/// Words of a text, kept in buffers that are reused from one text to the next.
#[derive(Default)]
pub struct Words {
    words: Vec<String>,
    used: usize,
}

impl Words {
    /// Reads the words of `text` in place of the previous ones.
    pub fn fill(&mut self, text: &str) {
        self.used = 0;
        let mut in_word = false;
        for c in text.chars() {
            if c.is_alphanumeric() {
                if !in_word {
                    if self.used == self.words.len() {
                        self.words.push(String::new());
                    }
                    self.words[self.used].clear();
                    self.used += 1;
                    in_word = true;
                }
                let word = &mut self.words[self.used - 1];
                word.extend(c.to_lowercase());
            } else {
                in_word = false;
            }
        }
    }

    /// The words read last.
    pub fn get(&self) -> &[String] {
        &self.words[..self.used]
    }
}

/// The words of `text`, each a new string: for the catalogue and the tables, never in a search.
pub fn words_of(text: &str) -> Vec<String> {
    let mut words = Words::default();
    words.fill(text);
    words.words.truncate(words.used);
    words.words
}

/// One command that has a word, and how many times.
#[derive(Clone, Copy, Debug)]
struct Posting {
    doc: u32,
    count: u32,
}

/// The index of a catalogue for BM25: built once, read by every search.
pub struct Index {
    names: Vec<String>,
    by_name: HashMap<String, u32>,
    /// The place of each command's name in byte order: two equal scores are ordered by it.
    name_order: Vec<u32>,
    terms: HashMap<String, u32>,
    postings: Vec<Vec<Posting>>,
    idf: Vec<f64>,
    /// `k1 · (1 − b + b · len(d) / avglen)`, for each command.
    norm: Vec<f64>,
    k1: f64,
}

impl Index {
    /// The index of `documents`, scored with `bm25`. Two commands of one name are refused.
    pub fn build(documents: &[Document], bm25: Bm25) -> Result<Self, String> {
        let count = u32::try_from(documents.len())
            .map_err(|_| format!("{} commands: too many", documents.len()))?;
        let mut by_name = HashMap::with_capacity(documents.len());
        let mut terms: HashMap<String, u32> = HashMap::new();
        let mut postings: Vec<Vec<Posting>> = Vec::new();
        let mut lengths = Vec::with_capacity(documents.len());
        let mut words = Words::default();
        for (doc, document) in (0..count).zip(documents) {
            if by_name.insert(document.name.clone(), doc).is_some() {
                return Err(format!("the command {} is there twice", document.name));
            }
            let mut length = 0u32;
            for part in [&document.name, &document.text] {
                words.fill(part);
                for word in words.get() {
                    length += 1;
                    let term = match terms.get(word.as_str()) {
                        Some(&term) => term,
                        None => {
                            let next = u32::try_from(postings.len())
                                .map_err(|_| "too many distinct words".to_owned())?;
                            terms.insert(word.clone(), next);
                            postings.push(Vec::new());
                            next
                        }
                    };
                    let list = &mut postings[term as usize];
                    match list.last_mut() {
                        Some(last) if last.doc == doc => last.count += 1,
                        _ => list.push(Posting { doc, count: 1 }),
                    }
                }
            }
            lengths.push(f64::from(length));
        }
        let n = f64::from(count);
        // Not a number for an empty catalogue, but then no command reads it.
        let mean = lengths.iter().sum::<f64>() / n;
        let norm = lengths
            .iter()
            .map(|&length| {
                let relative = if mean > 0.0 { length / mean } else { 0.0 };
                bm25.k1 * (1.0 - bm25.b + bm25.b * relative)
            })
            .collect();
        let idf = postings
            .iter()
            .map(|list| {
                let having = list.len() as f64;
                (1.0 + (n - having + 0.5) / (having + 0.5)).ln()
            })
            .collect();
        let mut sorted: Vec<u32> = (0..count).collect();
        sorted.sort_by(|&a, &b| documents[a as usize].name.cmp(&documents[b as usize].name));
        let mut name_order = vec![0; documents.len()];
        for (place, &doc) in (0..count).zip(&sorted) {
            name_order[doc as usize] = place;
        }
        Ok(Self {
            names: documents.iter().map(|d| d.name.clone()).collect(),
            by_name,
            name_order,
            terms,
            postings,
            idf,
            norm,
            k1: bm25.k1,
        })
    }

    /// The number of commands.
    pub fn len(&self) -> usize {
        self.names.len()
    }

    /// Whether the catalogue has no command.
    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }

    /// The name of command `doc`.
    pub fn name(&self, doc: u32) -> &str {
        &self.names[doc as usize]
    }

    /// The command named `name`.
    pub fn doc(&self, name: &str) -> Option<u32> {
        self.by_name.get(name).copied()
    }

    /// Whether `a` comes before `b` in the order of the results (highest score first, then the
    /// name).
    fn order(&self, a: Hit, b: Hit) -> Ordering {
        b.score
            .total_cmp(&a.score)
            .then(self.name_order[a.doc as usize].cmp(&self.name_order[b.doc as usize]))
    }
}

/// The lines of a file of the bench that are not comments (`#` first, after any spaces) nor
/// empty, with their numbers.
pub fn data_lines(text: &str) -> impl Iterator<Item = (usize, &str)> {
    (1..)
        .zip(text.lines())
        .filter(|(_, l)| !l.trim().is_empty() && !l.trim_start().starts_with('#'))
}

/// A table of synonyms: couples of everyday words and the words they stand for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Synonyms {
    couples: Vec<(Vec<String>, Vec<String>)>,
}

impl Synonyms {
    /// Reads a table: one couple a line, the everyday words, a tab, the words they stand for;
    /// lines whose first character that is not a space is `#`, and empty lines, are not
    /// couples. A side without a word is refused, with its line.
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut couples = Vec::new();
        for (number, line) in data_lines(text) {
            let Some((from, to)) = line.split_once('\t') else {
                return Err(format!("line {number}: no tab between the two sides"));
            };
            let (from, to) = (words_of(from), words_of(to));
            if from.is_empty() || to.is_empty() {
                return Err(format!("line {number}: a side without a word"));
            }
            couples.push((from, to));
        }
        Ok(Self { couples })
    }

    /// The number of couples.
    pub fn len(&self) -> usize {
        self.couples.len()
    }

    /// Whether the table has no couple.
    pub fn is_empty(&self) -> bool {
        self.couples.is_empty()
    }
}

/// One couple of a table, its right side read in an index: words the catalogue does not have
/// are dropped, as they could not score.
struct Expansion {
    from: Vec<String>,
    to: Vec<u32>,
}

/// One result: a command and its score.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    /// The command.
    pub doc: u32,
    /// Its score.
    pub score: f64,
}

/// Where a command stands in the results of the last search, from 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placement {
    /// Its place in the order of the results (equal scores ordered by name).
    pub named: usize,
    /// Its place if every command of the same score came after it.
    pub best: usize,
    /// Its place if every wrong command of the same score came before it (the other right
    /// commands of that score do not count against it).
    pub worst: usize,
}

/// Searches one index, again and again, in buffers kept from one search to the next.
pub struct Searcher<'a> {
    index: &'a Index,
    expansions: Vec<Expansion>,
    /// For each first word of a left side, the expansions that start with it: a search reads
    /// the couples its words can start, not the whole table.
    starts: HashMap<String, Vec<usize>>,
    depth: usize,
    scores: Vec<f64>,
    touched: Vec<u32>,
    words: Words,
    terms: Vec<u32>,
    hits: Vec<Hit>,
}

impl<'a> Searcher<'a> {
    /// A searcher of `index` that keeps `depth` results, the query expanded by `synonyms` when
    /// given.
    pub fn new(index: &'a Index, synonyms: Option<&Synonyms>, depth: usize) -> Self {
        let expansions: Vec<Expansion> = synonyms
            .map(|table| {
                table
                    .couples
                    .iter()
                    .map(|(from, to)| Expansion {
                        from: from.clone(),
                        to: to
                            .iter()
                            .filter_map(|word| index.terms.get(word.as_str()).copied())
                            .collect(),
                    })
                    .filter(|e| !e.to.is_empty())
                    .collect()
            })
            .unwrap_or_default();
        let mut starts: HashMap<String, Vec<usize>> = HashMap::new();
        for (at, expansion) in expansions.iter().enumerate() {
            if let Some(first) = expansion.from.first() {
                starts.entry(first.clone()).or_default().push(at);
            }
        }
        Self {
            index,
            expansions,
            starts,
            depth,
            scores: vec![0.0; index.len()],
            touched: Vec::new(),
            words: Words::default(),
            terms: Vec::new(),
            hits: Vec::new(),
        }
    }

    /// The first results for `query`, at most the depth of the searcher, best first.
    pub fn search(&mut self, query: &str) -> &[Hit] {
        for &doc in &self.touched {
            self.scores[doc as usize] = 0.0;
        }
        self.touched.clear();
        self.terms.clear();
        self.hits.clear();
        self.words.fill(query);
        let words = self.words.get();
        let index = self.index;
        self.terms.extend(
            words
                .iter()
                .filter_map(|word| index.terms.get(word.as_str()).copied()),
        );
        if !self.starts.is_empty() {
            // A phrase met twice adds its words twice: the dedup below counts them once.
            for (at, word) in words.iter().enumerate() {
                let Some(candidates) = self.starts.get(word.as_str()) else {
                    continue;
                };
                for &candidate in candidates {
                    let expansion = &self.expansions[candidate];
                    if words[at..].starts_with(&expansion.from) {
                        self.terms.extend_from_slice(&expansion.to);
                    }
                }
            }
        }
        self.terms.sort_unstable();
        self.terms.dedup();
        for &term in &self.terms {
            let idf = index.idf[term as usize];
            for posting in &index.postings[term as usize] {
                let doc = posting.doc as usize;
                if self.scores[doc] == 0.0 {
                    self.touched.push(posting.doc);
                }
                let count = f64::from(posting.count);
                self.scores[doc] += idf * count * (index.k1 + 1.0) / (count + index.norm[doc]);
            }
        }
        let scores = &self.scores;
        self.hits.extend(self.touched.iter().map(|&doc| Hit {
            doc,
            score: scores[doc as usize],
        }));
        if self.hits.len() > self.depth {
            if let Some(last) = self.depth.checked_sub(1) {
                self.hits
                    .select_nth_unstable_by(last, |&a, &b| index.order(a, b));
            }
            self.hits.truncate(self.depth);
        }
        self.hits.sort_unstable_by(|&a, &b| index.order(a, b));
        &self.hits
    }

    /// The index this searcher searches.
    pub fn index(&self) -> &'a Index {
        self.index
    }

    /// Where command `doc`, one of the right commands `right`, stands in the results of the last
    /// search, at any depth; `None` when it has no word of the query. Its worst place counts the
    /// commands above it and the wrong ones of its score: a right command tied with it is not a
    /// miss.
    pub fn placement(&self, doc: u32, right: &[u32]) -> Option<Placement> {
        let score = *self.scores.get(doc as usize)?;
        if score == 0.0 {
            return None;
        }
        let me = Hit { doc, score };
        let (mut above, mut equal, mut before) = (0, 0, 0);
        for &other in &self.touched {
            let theirs = self.scores[other as usize];
            if theirs > score {
                above += 1;
            } else if theirs == score && other != doc && !right.contains(&other) {
                equal += 1;
            }
            let them = Hit {
                doc: other,
                score: theirs,
            };
            if other != doc && self.index.order(them, me).is_lt() {
                before += 1;
            }
        }
        Some(Placement {
            named: before + 1,
            best: above + 1,
            worst: above + equal + 1,
        })
    }
}

/// FNV-1a over 64 bits: the fingerprint of the files and catalogues of the bench, and of the
/// results of its searches. It names a content; it does not guard against a forger.
#[derive(Clone, Copy, Debug)]
pub struct Fingerprint(u64);

impl Default for Fingerprint {
    fn default() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }
}

impl Fingerprint {
    /// Takes `bytes` in.
    pub fn bytes(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.0 ^= u64::from(byte);
            self.0 = self.0.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }

    /// Takes a text in, then a byte that no text has (`0xff`): `ab` then `c` is not `a` then
    /// `bc`.
    pub fn text(&mut self, text: &str) {
        self.bytes(text.as_bytes());
        self.bytes(&[0xff]);
    }

    /// Takes the results of one search in: each name, and its score to the bit.
    pub fn hits(&mut self, index: &Index, hits: &[Hit]) {
        for hit in hits {
            self.text(index.name(hit.doc));
            self.bytes(&hit.score.to_bits().to_le_bytes());
        }
        self.bytes(&[0xfe]);
    }

    /// The fingerprint, as sixteen hexadecimal digits.
    pub fn hex(&self) -> String {
        format!("{:016x}", self.0)
    }
}

/// The fingerprint of `bytes` alone.
pub fn fingerprint_of(bytes: &[u8]) -> String {
    let mut fingerprint = Fingerprint::default();
    fingerprint.bytes(bytes);
    fingerprint.hex()
}

#[cfg(test)]
mod tests {
    use super::*;

    const USUAL: Bm25 = Bm25 { k1: 1.2, b: 0.75 };

    fn doc(name: &str, text: &str) -> Document {
        Document {
            name: name.to_owned(),
            text: text.to_owned(),
        }
    }

    fn index(documents: &[Document]) -> Index {
        let built = Index::build(documents, USUAL);
        assert!(built.is_ok());
        built.unwrap_or_else(|_| unreachable!())
    }

    fn names(index: &Index, hits: &[Hit]) -> Vec<String> {
        hits.iter().map(|h| index.name(h.doc).to_owned()).collect()
    }

    #[test]
    fn words_are_runs_of_letters_and_digits_lowercased() {
        assert_eq!(
            words_of("scene.object.set `get_fingerprint` Écrit, 2 fois!"),
            [
                "scene",
                "object",
                "set",
                "get",
                "fingerprint",
                "écrit",
                "2",
                "fois"
            ]
        );
        let mut words = Words::default();
        words.fill("one two three");
        words.fill("Four");
        assert_eq!(words.get(), ["four"]);
        words.fill("");
        assert!(words.get().is_empty());
    }

    #[test]
    fn the_score_is_the_public_formula() {
        // Two commands of 3 words: the mean length is 3, so len / avglen is 1 for both.
        let catalogue = [doc("a.b", "apple"), doc("c.d", "pear")];
        let index = index(&catalogue);
        let mut searcher = Searcher::new(&index, None, 10);
        let hits = searcher.search("apple").to_vec();
        let idf = (1.0f64 + (2.0 - 1.0 + 0.5) / (1.0 + 0.5)).ln();
        let expected = idf * 1.0 * (USUAL.k1 + 1.0) / (1.0 + USUAL.k1);
        assert_eq!(hits.len(), 1);
        assert!((hits[0].score - expected).abs() < 1e-12);
        assert_eq!(index.name(hits[0].doc), "a.b");
    }

    #[test]
    fn results_are_ordered_by_score_then_by_name_and_cut_at_the_depth() {
        let catalogue = [
            doc("z.two", "red red apple"),
            doc("b.one", "red"),
            doc("a.one", "red"),
            doc("m.none", "green"),
        ];
        let index = index(&catalogue);
        let mut searcher = Searcher::new(&index, None, 10);
        let hits = searcher.search("red").to_vec();
        // `z.two` has the word twice: its count outweighs its longer text (5 words against 3,
        // a mean of 3.5), so it comes first; the two of one word, same length, tie and go by
        // name; `m.none` has no word of the query and is no result.
        let order = names(&index, &hits);
        assert_eq!(order, ["z.two", "a.one", "b.one"]);
        let mut shallow = Searcher::new(&index, None, 2);
        let cut = names(&index, shallow.search("red"));
        assert_eq!(cut, order[..2]);
        let mut none = Searcher::new(&index, None, 0);
        assert!(none.search("red").is_empty());
        assert!(searcher.search("blue").is_empty());
    }

    #[test]
    fn a_placement_tells_the_ties() {
        let catalogue = [
            doc("b.one", "red"),
            doc("a.one", "red"),
            doc("c.two", "red red"),
        ];
        let index = index(&catalogue);
        let mut searcher = Searcher::new(&index, None, 10);
        let hits = searcher.search("red").to_vec();
        let first = hits[0];
        assert_eq!(index.name(first.doc), "c.two");
        let place = |searcher: &Searcher, name: &str| {
            index.doc(name).and_then(|d| searcher.placement(d, &[d]))
        };
        assert_eq!(
            place(&searcher, "a.one"),
            Some(Placement {
                named: 2,
                best: 2,
                worst: 3
            })
        );
        assert_eq!(
            place(&searcher, "b.one"),
            Some(Placement {
                named: 3,
                best: 2,
                worst: 3
            })
        );
        // Both tied commands right: neither counts against the other; a wrong one tied does.
        let doc_of = |index: &Index, name: &str| index.doc(name).unwrap_or(u32::MAX);
        let (a, b) = (doc_of(&index, "a.one"), doc_of(&index, "b.one"));
        searcher.search("red");
        assert_eq!(
            searcher.placement(a, &[a, b]),
            Some(Placement {
                named: 2,
                best: 2,
                worst: 2
            })
        );
        let tied = [
            doc("b.one", "red"),
            doc("a.one", "red"),
            doc("c.one", "red"),
        ];
        let three = self::index(&tied);
        let mut search_three = Searcher::new(&three, None, 10);
        search_three.search("red");
        let right = [doc_of(&three, "a.one"), doc_of(&three, "b.one")];
        assert_eq!(
            search_three.placement(right[0], &right),
            Some(Placement {
                named: 1,
                best: 1,
                worst: 2
            })
        );
        searcher.search("green");
        assert_eq!(place(&searcher, "a.one"), None);
    }

    #[test]
    fn a_search_forgets_the_previous_one() {
        let catalogue = [doc("a.one", "red"), doc("b.two", "blue")];
        let index = index(&catalogue);
        let mut searcher = Searcher::new(&index, None, 10);
        let first = searcher.search("red").to_vec();
        searcher.search("blue");
        assert_eq!(searcher.search("red").to_vec(), first);
    }

    #[test]
    fn synonyms_add_their_words_when_the_phrase_is_in_the_query() {
        let catalogue = [
            doc("scene.save_as", "write under a new path"),
            doc("x.y", "other"),
        ];
        let index = index(&catalogue);
        let table = Synonyms::parse(
            "# comment\n\n  # indented\trename\nrename file\tsave as\nunknown\tnowhere\n",
        );
        assert!(table.is_ok());
        let table = table.unwrap_or_default();
        assert_eq!(table.len(), 2);
        let mut plain = Searcher::new(&index, None, 10);
        assert!(plain.search("rename file").is_empty());
        let mut expanded = Searcher::new(&index, Some(&table), 10);
        assert_eq!(
            names(&index, expanded.search("please rename file")),
            ["scene.save_as"]
        );
        // The words of the phrase apart: no expansion.
        assert!(expanded.search("rename the file").is_empty());
        assert!(Synonyms::parse("no tab here").is_err());
        assert!(Synonyms::parse("left\t...").is_err());
    }

    #[test]
    fn a_name_is_there_once() {
        assert!(Index::build(&[doc("a.b", ""), doc("a.b", "")], USUAL).is_err());
    }

    #[test]
    fn the_fingerprint_is_fnv_1a() {
        // The published test values of FNV-1a over 64 bits.
        assert_eq!(fingerprint_of(b""), "cbf29ce484222325");
        assert_eq!(fingerprint_of(b"a"), "af63dc4c8601ec8c");
        let (mut ab_c, mut a_bc) = (Fingerprint::default(), Fingerprint::default());
        ab_c.text("ab");
        ab_c.text("c");
        a_bc.text("a");
        a_bc.text("bc");
        assert_ne!(ab_c.hex(), a_bc.hex());
    }
}
