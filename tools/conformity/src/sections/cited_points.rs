//! The points and the lines of a spec cited by their number, right after the name of its file
//! (« point 4 »): each must be there. The pass gathers what each file cites and what each spec
//! numbers; they are joined once every file is read.

use std::collections::{BTreeMap, BTreeSet};

use super::Found;
use crate::layout::SPECS_FOLDER;
use crate::repository::{File, Repository};
use crate::text::numbered_lines;

/// The words that open the number of a point, in the two languages of the texts, and whether a
/// list of numbers may follow: after a word in the singular, a second number counts something else
/// (« point 3, 16 bytes »).
const POINT_WORDS: &[(&str, bool)] = &[("points", true), ("point", false)];
/// The same for a line. In a parenthesis, the number of a line is the one of the file
/// (« `a.md` (line 68) »), not the one of a row: only a point is read there.
const LINE_WORDS: &[(&str, bool)] = &[
    ("lines", true),
    ("line", false),
    ("lignes", true),
    ("ligne", false),
];
/// What may stand between two numbers of one list.
const NUMBER_JOINTS: &[&str] = &[", and ", ", ", " and ", " et ", " to ", " à ", "-", "–"];
/// Fixed (format): the least number, followed by a dash, that is the year of a date (`2026-12-31`)
/// and not the start of a range: a year is written with four digits.
const LEAST_YEAR: u32 = 1000;
/// What follows the number of a point at the start of its line.
const NUMBER_ENDS: &[&str] = &[".", ")", "|", "**", "—", ":"];

/// What the pass gives the check of the points.
#[derive(Default)]
pub struct Gathered {
    /// Each citation, in the order of the files.
    cited: Vec<Cited>,
    /// The numbers of the points each spec holds, by its path.
    held: BTreeMap<String, BTreeSet<u32>>,
}

/// The points one line cites after one name.
struct Cited {
    file: String,
    line: u32,
    name: String,
    /// The places of the files the name may name.
    places: Vec<usize>,
    numbers: Vec<u32>,
}

impl Gathered {
    /// Adds what a later run of files gave.
    pub fn merge(&mut self, later: Self) {
        self.cited.extend(later.cited);
        self.held.extend(later.held);
    }

    /// Keeps the numbers of the points `text` holds, when `file` is a text of the specs.
    pub fn read(&mut self, file: &File, text: &str) {
        if file.under(SPECS_FOLDER) {
            let numbers = numbered_lines(text)
                .filter_map(|(_, line)| number_that_opens(line))
                .collect();
            self.held.insert(file.path.clone(), numbers);
        }
    }

    /// Keeps the points `numbers`, cited on `line` of `file` after `name`.
    pub fn cite(
        &mut self,
        file: &File,
        line: u32,
        name: &str,
        places: Vec<usize>,
        numbers: Vec<u32>,
    ) {
        self.cited.push(Cited {
            file: file.path.clone(),
            line,
            name: name.to_owned(),
            places,
            numbers,
        });
    }
}

/// Refuses each point cited that no file of its name holds. A name that leads outside the specs
/// is not judged.
pub fn conclude(repository: &Repository, gathered: &Gathered, found: &mut Found) {
    for cited in &gathered.cited {
        // One file outside the specs is enough: the name may mean it.
        let specs: Option<Vec<_>> = cited
            .places
            .iter()
            .map(|place| gathered.held.get(&repository.files.get(*place)?.path))
            .collect();
        let Some(specs) = specs.filter(|specs| !specs.is_empty()) else {
            continue;
        };
        for number in &cited.numbers {
            if !specs.iter().any(|held| held.contains(number)) {
                found.error(
                    "dead-reference",
                    &cited.file,
                    cited.line,
                    format!("a point the spec does not hold ({}, {number})", cited.name),
                );
            }
        }
    }
}

/// The numbers of the points cited right after a name: `after` is the end of its line, `next` the
/// line that follows, where a citation cut by the width of the text goes on.
pub fn after_a_name(after: &str, next: &str) -> Vec<u32> {
    let next = next.trim_start().trim_start_matches(['/', '!', '#']);
    let text = format!("{} {}", after.trim_end(), next.trim_start());
    let text = text.trim_start_matches(['`', ')', ']']);
    let text = text.strip_prefix(',').unwrap_or(text).trim_start();
    let (text, line_words) = match text.strip_prefix('(') {
        Some(inside) => (inside, &[][..]),
        None => (text, LINE_WORDS),
    };
    let Some((mut rest, listed)) = POINT_WORDS
        .iter()
        .chain(line_words)
        .find_map(|(word, listed)| Some((text.strip_prefix(word)?.strip_prefix(' ')?, *listed)))
    else {
        return Vec::new();
    };
    let mut numbers = Vec::new();
    while let Some((number, after)) = leading_number(rest) {
        // A date, or a number with a point of its own (`8, 13 point 4`), ends the list.
        if (number >= LEAST_YEAR && after.starts_with('-')) || after.starts_with(" point") {
            break;
        }
        numbers.push(number);
        if !listed {
            break;
        }
        // A letter of the point (`4 (b)`) changes nothing to its number.
        let after = after
            .strip_prefix(" (")
            .and_then(|letter| letter.split_once(')'))
            .map_or(after, |(_, after)| after);
        let Some(joined) = NUMBER_JOINTS
            .iter()
            .find_map(|joint| after.strip_prefix(joint))
        else {
            break;
        };
        rest = joined;
    }
    numbers
}

/// The number of the point that opens `line`: in a list (`4.`, `(4)`), a row of a table
/// (`| 4 |`) or a bold start (`**Point 4 —`).
fn number_that_opens(line: &str) -> Option<u32> {
    // The number of a title is the one of a section (`## 3.`), cited as `§3`: no point.
    if line.starts_with('#') {
        return None;
    }
    let line = line.trim_start_matches([' ', '\t', '-', '*', '>', '|']);
    let line = line
        .strip_prefix("Point ")
        .or_else(|| line.strip_prefix("point "))
        .unwrap_or(line);
    let (number, after) = leading_number(line.strip_prefix('(').unwrap_or(line))?;
    let after = after.trim_start();
    NUMBER_ENDS
        .iter()
        .any(|end| after.starts_with(end))
        .then_some(number)
}

/// The number `text` starts with, and what follows it.
fn leading_number(text: &str) -> Option<(u32, &str)> {
    let end = text
        .find(|character: char| !character.is_ascii_digit())
        .unwrap_or(text.len());
    let (digits, after) = text.split_at_checked(end)?;
    Some((digits.parse().ok()?, after))
}
