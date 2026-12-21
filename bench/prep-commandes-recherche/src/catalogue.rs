//! What the bench searches and with what: the real catalogue, drawn from the command tables of
//! the designs; the English summaries of its commands; the intentions; the synthetic catalogue
//! of a seeded grammar that holds the real one.

use crate::fields;
use bench_runner::SplitMix64;
use prep_commandes_recherche_ranking::{Document, Fingerprint, data_lines, words_of};
use std::collections::{HashMap, HashSet};

/// The head of the command table of a design: its first cell.
const TABLE_HEAD: &str = "| Commande ou requête";

/// The longest summary of a command, in characters: the contract of the catalogue of
/// `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/` (§9.4, « longueur de `summary` », a constant of the design, not a
/// setting).
pub const SUMMARY_MOST_CHARS: usize = 100;

/// The most segments of a command's name (`setting.platform.match.set`), and the most
/// characters (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/` §9.3).
const NAME_MOST_SEGMENTS: usize = 4;
const NAME_MOST_CHARS: usize = 64;

/// One command of the real catalogue, as the designs write it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Command {
    /// Its name.
    pub name: String,
    /// The design whose table names it first: its provenance, written in the result.
    pub design: String,
    /// The other cells of its rows, as written, joined: what the designs say of it.
    pub text: String,
}

/// Whether `name` follows the grammar of `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/` §9.3: two to four segments of
/// lowercase ASCII letters, digits and `_`, each starting with a letter, at most 64 characters.
pub fn is_command_name(name: &str) -> bool {
    let segments: Vec<&str> = name.split('.').collect();
    (2..=NAME_MOST_SEGMENTS).contains(&segments.len())
        && name.len() <= NAME_MOST_CHARS
        && segments.iter().all(|s| {
            s.starts_with(|c: char| c.is_ascii_lowercase())
                && s.chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
        })
}

/// The cells of a row of a table: split on the bars that are not escaped (`\|` stays in its
/// cell), the empty edges before the first bar and after the last dropped.
fn cells(row: &str) -> Vec<&str> {
    let mut cells = Vec::new();
    let mut start = 0;
    let mut escaped = false;
    for (at, c) in row.char_indices() {
        match c {
            '\\' => escaped = !escaped,
            '|' if !escaped => {
                cells.push(&row[start..at]);
                start = at + 1;
            }
            _ => escaped = false,
        }
    }
    cells.push(&row[start..]);
    if cells.first().is_some_and(|c| c.trim().is_empty()) {
        cells.remove(0);
    }
    if cells.last().is_some_and(|c| c.trim().is_empty()) {
        cells.pop();
    }
    cells
}

/// The names a first cell gives: the quoted names at its head, separated by spaces, commas or
/// slashes (`` `a` / `b` ``, `` `a`, `b` ``), up to the first other character (a note in
/// parentheses, `:` before an argument, `—` before a row of subjects). A quoted head that is not
/// a command's name is refused: a design changed, the bench says so instead of guessing.
fn names_of(cell: &str) -> Result<Vec<String>, String> {
    let mut names = Vec::new();
    let mut rest = cell.trim();
    loop {
        rest = rest.trim_start_matches(|c: char| c.is_whitespace() || c == ',' || c == '/');
        let Some(after) = rest.strip_prefix('`') else {
            break;
        };
        let Some(end) = after.find('`') else {
            return Err(format!("a quote is not closed in '{cell}'"));
        };
        let name = &after[..end];
        if !is_command_name(name) {
            return Err(format!(
                "`{name}` is not a command's name, in '{}'",
                cell.trim()
            ));
        }
        names.push(name.to_owned());
        rest = &after[end + 1..];
    }
    Ok(names)
}

/// Whether a row is the line under the head of a table (`|---|:---:|`).
fn is_rule_row(cells: &[&str]) -> bool {
    cells.iter().all(|c| {
        let c = c.trim();
        !c.is_empty() && c.chars().all(|ch| ch == '-' || ch == ':')
    })
}

/// Adds to `catalogue` the commands of the command table of `design`, whose text is `markdown`:
/// the table whose head starts with « Commande ou requête », its rows to the first line that is
/// not one. A row gives each name of its first cell the other cells as written; a name already
/// in the catalogue (a later row, or the table of another design) gets them added to its text.
/// Rows that name no command (subjects, reserved sub-domains) give nothing. Returns the names this
/// design gives, in their order, and the last row read: a line that does not start with a bar
/// ends the table without a word, and that row says where. Refuses a design without that table,
/// or a table that gives none.
pub fn add_design(
    catalogue: &mut Vec<Command>,
    design: &str,
    markdown: &str,
) -> Result<Given, String> {
    let mut lines = markdown.lines();
    if !lines.any(|l| l.starts_with(TABLE_HEAD)) {
        return Err(format!("{design}: no table headed « Commande ou requête »"));
    }
    let mut given = Vec::new();
    let mut last_row = "";
    for row in lines.take_while(|l| l.starts_with('|')) {
        last_row = row;
        let cells = cells(row);
        if is_rule_row(&cells) {
            continue;
        }
        let Some((head, others)) = cells.split_first() else {
            continue;
        };
        let names = names_of(head).map_err(|e| format!("{design}: {e}"))?;
        let text = others
            .iter()
            .map(|c| c.trim())
            .collect::<Vec<_>>()
            .join(" ");
        for name in names {
            match catalogue.iter_mut().find(|c| c.name == name) {
                Some(known) => {
                    known.text.push(' ');
                    known.text.push_str(&text);
                }
                None => catalogue.push(Command {
                    name: name.clone(),
                    design: design.to_owned(),
                    text: text.clone(),
                }),
            }
            if !given.contains(&name) {
                given.push(name);
            }
        }
    }
    if given.is_empty() {
        return Err(format!("{design}: its command table names no command"));
    }
    Ok(Given {
        names: given,
        last_row: last_row.to_owned(),
    })
}

/// What one design gives the catalogue.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Given {
    /// The names of its command table, in their order.
    pub names: Vec<String>,
    /// The last row of that table that was read.
    pub last_row: String,
}

/// The first characters of a row a message cites. Not a setting: it sets the length of a
/// message only; the result writes the whole row.
const ROW_CITED_CHARS: usize = 80;

/// A row as a message cites it: its first [`ROW_CITED_CHARS`] characters.
pub fn row_cited(row: &str) -> String {
    match row.char_indices().nth(ROW_CITED_CHARS) {
        Some((cut, _)) => format!("{}…", &row[..cut]),
        None => row.to_owned(),
    }
}

/// The fingerprint of a catalogue: each name and its text, in order.
pub fn catalogue_fingerprint(documents: &[Document]) -> String {
    let mut fingerprint = Fingerprint::default();
    for document in documents {
        fingerprint.text(&document.name);
        fingerprint.text(&document.text);
    }
    fingerprint.hex()
}

/// Reads a file of summaries: one a line, a command's name, a tab, its summary in English, at
/// most [`SUMMARY_MOST_CHARS`] characters. A name twice, a name outside the grammar, an empty or
/// too long summary are refused, with their line.
pub fn read_summaries(text: &str) -> Result<HashMap<String, String>, String> {
    let mut summaries = HashMap::new();
    for (number, line) in data_lines(text) {
        let Some((name, summary)) = line.split_once('\t') else {
            return Err(format!("line {number}: no tab after the name"));
        };
        let summary = summary.trim();
        if !is_command_name(name) {
            return Err(format!("line {number}: '{name}' is not a command's name"));
        }
        let chars = summary.chars().count();
        if chars == 0 || chars > SUMMARY_MOST_CHARS {
            return Err(format!(
                "line {number}: the summary of {name} has {chars} characters, not 1 to {SUMMARY_MOST_CHARS}"
            ));
        }
        if summaries
            .insert(name.to_owned(), summary.to_owned())
            .is_some()
        {
            return Err(format!("line {number}: {name} has a summary already"));
        }
    }
    Ok(summaries)
}

/// What keeps the summaries from matching the catalogue: its commands without a summary, and the
/// summaries of commands it does not have (a name changed in a design, or a table cut short), each
/// list sorted. When either is there, the last row read of each table (`ends`, already cited)
/// follows: a table cut short by a malformed line shows there. Empty when they match.
pub fn summary_mismatch(
    catalogue: &[Command],
    summaries: &HashMap<String, String>,
    ends: &[String],
) -> String {
    let mut lacking: Vec<&str> = catalogue
        .iter()
        .map(|c| c.name.as_str())
        .filter(|n| !summaries.contains_key(*n))
        .collect();
    let names: HashSet<&str> = catalogue.iter().map(|c| c.name.as_str()).collect();
    let mut stray: Vec<&str> = summaries
        .keys()
        .map(String::as_str)
        .filter(|n| !names.contains(n))
        .collect();
    lacking.sort_unstable();
    stray.sort_unstable();
    let mut problems = Vec::new();
    if !lacking.is_empty() {
        problems.push(format!(
            "commands without a summary: {}",
            lacking.join(", ")
        ));
    }
    if !stray.is_empty() {
        problems.push(format!(
            "summaries of commands the designs do not have: {}",
            stray.join(", ")
        ));
    }
    // A table cut short by a malformed line loses commands, whose summaries then look stray.
    if !problems.is_empty() {
        problems.push(format!(
            "the command tables were read to these rows: {}",
            ends.join(" ; ")
        ));
    }
    problems.join("; ")
}

/// One intention: what is typed, and the commands that are right for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Intention {
    /// Its line in the file.
    pub line: usize,
    /// The words typed.
    pub query: String,
    /// The right commands, one at least.
    pub expected: Vec<String>,
}

/// Reads a file of intentions: one a line, the words typed, a tab, the right commands separated by
/// commas. An empty query, a name outside the grammar, a line without its two columns are
/// refused, with their line.
pub fn read_intentions(text: &str) -> Result<Vec<Intention>, String> {
    let mut intentions = Vec::new();
    for (number, line) in data_lines(text) {
        let Some((query, expected)) = line.split_once('\t') else {
            return Err(format!("line {number}: no tab after the words typed"));
        };
        let query = query.trim();
        if query.is_empty() {
            return Err(format!("line {number}: no words typed"));
        }
        let expected: Vec<String> = expected.split(',').map(|n| n.trim().to_owned()).collect();
        if let Some(bad) = expected.iter().find(|n| !is_command_name(n)) {
            return Err(format!("line {number}: '{bad}' is not a command's name"));
        }
        intentions.push(Intention {
            line: number,
            query: query.to_owned(),
            expected,
        });
    }
    Ok(intentions)
}

/// The documents of the real catalogue as the designs write it: each name, and the text of its
/// rows.
pub fn as_written(catalogue: &[Command]) -> Vec<Document> {
    catalogue
        .iter()
        .map(|c| Document {
            name: c.name.clone(),
            text: c.text.clone(),
        })
        .collect()
}

/// The documents of the real catalogue with their summaries: each name and its English summary
/// alone, as the registry will hold them (it will not hold the French cells of the designs).
/// Every command has its summary ([`summary_mismatch`] checked it).
pub fn summarised(catalogue: &[Command], summaries: &HashMap<String, String>) -> Vec<Document> {
    catalogue
        .iter()
        .map(|c| Document {
            name: c.name.clone(),
            text: summaries.get(&c.name).cloned().unwrap_or_default(),
        })
        .collect()
}

/// The mean number of words of the documents, name and text (the words of the ranking: runs of
/// letters and digits); 0 for none.
pub fn mean_words(documents: &[Document]) -> f64 {
    if documents.is_empty() {
        return 0.0;
    }
    let words: usize = documents
        .iter()
        .map(|d| words_of(&d.name).len() + words_of(&d.text).len())
        .sum();
    words as f64 / documents.len() as f64
}

/// The domains of the synthetic commands: first the 18 domains that `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/`
/// §9.3 reserves for modules to come, in its order; then 22 areas of the later chantiers of the
/// plan (`docs/regles/15-plan-d-action.md`), in plain English words; none a domain of the real
/// catalogue. Data of the grammar, fixed before any measure (its domains were changed after the
/// trials, before any measure, by the conformity review); the result writes the catalogue's
/// fingerprint.
const DOMAINS: [&str; 40] = [
    "anim",
    "audio",
    "npc",
    "nav",
    "crowd",
    "debug",
    "inspect",
    "trace",
    "replay",
    "console",
    "render",
    "net",
    "ui",
    "effects",
    "input",
    "water",
    "traffic",
    "editor",
    "physics",
    "terrain",
    "vegetation",
    "particle",
    "camera",
    "light",
    "material",
    "texture",
    "mesh",
    "asset",
    "sequence",
    "vehicle",
    "weather",
    "dialogue",
    "inventory",
    "quest",
    "save",
    "cook",
    "shader",
    "capture",
    "streaming",
    "localization",
];

/// The objects of the synthetic commands: things such modules hold. Data of the grammar.
const OBJECTS: [&str; 60] = [
    "clip", "bus", "voice", "mixer", "listener", "body", "joint", "collider", "contact", "pass",
    "target", "probe", "volume", "layer", "tile", "brush", "splat", "wave", "path", "agent",
    "group", "bone", "pose", "curve", "emitter", "widget", "binding", "action", "rig", "lens",
    "source", "channel", "graph", "node", "port", "sample", "bake", "cache", "pack", "peer",
    "lobby", "marker", "cue", "zone", "lane", "signal", "sensor", "door", "wheel", "seat", "cloud",
    "fog", "sky", "sun", "budget", "atlas", "font", "string", "slot", "recipe",
];

/// The verbs of `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/` §9.3, each with the summary it gives a synthetic
/// command, written from the sense the design gives the verb (`{d}` the domain, `{o}` the
/// object). Data of the grammar.
const VERBS: [(&str, &str); 52] = [
    ("get", "Get one {o} of the {d} module, with its fields"),
    (
        "list",
        "List the {o} entries of the {d} module, page by page",
    ),
    ("search", "Search the {o} entries of the {d} module by text"),
    (
        fields::DESCRIBE,
        "Describe a {d} {o}: its metadata and schema",
    ),
    ("read", "Read the content or the stream of a {d} {o}"),
    ("set", "Set a value of a {d} {o}"),
    ("create", "Create a new {d} {o}"),
    ("destroy", "Destroy a {d} {o} for good"),
    ("add", "Add a {o} to a collection of the {d} module"),
    ("remove", "Remove a {o} from a collection of the {d} module"),
    ("open", "Open a {d} {o}"),
    ("close", "Close an open {d} {o}"),
    ("save", "Save a {d} {o} to its file"),
    ("save_as", "Save a {d} {o} under another path"),
    (fields::RUN, "Run a {d} {o}"),
    ("stop", "Stop a running {d} {o}"),
    ("pause", "Pause a {d} {o}"),
    ("resume", "Resume a paused {d} {o}"),
    ("step", "Advance a paused {d} {o} by a number of steps"),
    (
        "wait",
        "Wait until a {d} {o} reaches a state, or a delay ends",
    ),
    ("cancel", "Cancel a pending {d} {o}"),
    ("enable", "Turn a {d} {o} on"),
    ("disable", "Turn a {d} {o} off"),
    ("export", "Export a {d} {o} to a file"),
    ("import", "Import a {d} {o} from a file"),
    ("generate", "Write the file derived from a {d} {o}"),
    ("reload", "Read a {d} {o} again from disk and apply it"),
    ("undo", "Undo a step of a {d} {o}"),
    ("redo", "Redo an undone step of a {d} {o}"),
    ("reread", "Read the {d} {o} facts of the system again"),
    ("restore", "Restore a kept copy of a {d} {o}"),
    ("call", "Call a {d} {o} by its name"),
    ("launch", "Launch the process of a {d} {o}"),
    ("diff", "Compare two versions of a {d} {o}"),
    ("migrate", "Upgrade a {d} {o} to the current version"),
    ("validate", "Validate a {d} {o} and report its errors"),
    ("check", "Check a {d} {o} for problems"),
    ("measure", "Measure a {d} {o}"),
    ("trim", "Give back the memory a {d} {o} keeps"),
    ("clear", "Clear a {d} {o}"),
    ("simulate", "Simulate a {d} {o} for a test"),
    ("suggest", "Suggest changes to a {d} {o}"),
    ("subscribe", "Subscribe to the events of a {d} {o}"),
    ("unsubscribe", "Unsubscribe from the events of a {d} {o}"),
    ("approve", "Approve a pending {d} {o}"),
    ("reject", "Reject a pending {d} {o}"),
    ("status", "The status of the {d} {o}"),
    ("info", "Information about the {d} {o}"),
    ("merge", "Merge three versions of a {d} {o} into one"),
    ("move", "Move a {d} {o} from one place to another"),
    ("load", "Load a {d} {o} into the memory of a track"),
    ("unload", "Unload a {d} {o} from the memory of a track"),
];

/// In ten synthetic names, how many take a sub-domain (`domain.object.verb`); the others take a
/// verb and its object (`domain.verb_object`): the two forms of `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §9.3 for a thing
/// with several verbs, and for one with a single verb. Data of the grammar.
const SUB_DOMAIN_IN_TEN: u64 = 7;

/// Draws of the grammar, at most, for each synthetic command asked: past them, the run ends with
/// an error instead of drawing on. Not a setting: it changes no catalogue (the draws are one
/// sequence by the seed; this only says when to give up), and 64 draws a command reach every name
/// of the grammar with room to spare: all of them in about 20 draws each, by the collector's
/// count, the rare form (`domain.verb_object`, 124 800 names) being drawn only 3 times in 10.
const DRAWS_PER_COMMAND: usize = 64;

/// The distinct names the grammar gives: every domain, object and verb, in each of the two forms.
pub const GRAMMAR_NAMES: usize = DOMAINS.len() * OBJECTS.len() * VERBS.len() * 2;

/// One of `count` choices, drawn on the generator every bench shares: the same sequence for a
/// seed on every machine.
fn one_of(draws: &mut SplitMix64, count: usize) -> usize {
    // The remainder's bias over 2^64 for at most 60 choices is under 10^-17: nothing a
    // catalogue of thousands shows.
    draws.below(count as u64) as usize
}

/// The synthetic catalogue: `real` first, as given, then commands drawn from the grammar
/// (domains, objects, verbs, by `seed`) until `size` commands, each name new. Refused when `size`
/// is under the real catalogue or past what it can hold (the real catalogue and the
/// [`GRAMMAR_NAMES`] names of the grammar), or when the draws do not reach it.
pub fn synthetic(real: &[Document], size: usize, seed: u64) -> Result<Vec<Document>, String> {
    let capacity = real.len() + GRAMMAR_NAMES;
    if size < real.len() || size > capacity {
        return Err(format!(
            "a synthetic catalogue holds from the {} commands of the real one to {capacity} (the \
             real ones and the {GRAMMAR_NAMES} names of the grammar), not {size}",
            real.len()
        ));
    }
    let mut names: HashSet<String> = real.iter().map(|d| d.name.clone()).collect();
    let mut catalogue = real.to_vec();
    let mut draws = SplitMix64::new(seed);
    // At most the grammar's names times 64: no overflow.
    let budget = (size - real.len()) * DRAWS_PER_COMMAND;
    let mut left = budget;
    while catalogue.len() < size {
        if left == 0 {
            return Err(format!(
                "the grammar gave {} distinct commands in {budget} draws, not {size}",
                catalogue.len()
            ));
        }
        left -= 1;
        let domain = DOMAINS[one_of(&mut draws, DOMAINS.len())];
        let object = OBJECTS[one_of(&mut draws, OBJECTS.len())];
        let (verb, summary) = VERBS[one_of(&mut draws, VERBS.len())];
        let name = if draws.next_u64() % 10 < SUB_DOMAIN_IN_TEN {
            format!("{domain}.{object}.{verb}")
        } else {
            format!("{domain}.{verb}_{object}")
        };
        if names.insert(name.clone()) {
            catalogue.push(Document {
                name,
                text: summary.replace("{d}", domain).replace("{o}", object),
            });
        }
    }
    Ok(catalogue)
}

/// The sizes of the grammar, as the result writes them.
pub fn grammar_sizes() -> (usize, usize, usize) {
    (DOMAINS.len(), OBJECTS.len(), VERBS.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_follow_the_grammar() {
        assert!(is_command_name("command.search"));
        assert!(is_command_name("setting.platform.match.set"));
        assert!(is_command_name("scene.object.field_state"));
        assert!(!is_command_name("scene"));
        assert!(!is_command_name("a.b.c.d.e"));
        assert!(!is_command_name("world.cell.*"));
        assert!(!is_command_name("Scene.open"));
        assert!(!is_command_name("scene.2d"));
    }

    #[test]
    fn a_table_gives_its_names_and_their_text() {
        let design = "intro\n\
            | Commande ou requête | Arguments | Résultat |\n\
            |---|---|:---:|\n\
            | `a.list` | `cursor?` | page `x\\|y` |\n\
            | `a.open` / `a.close` (seconde passe, `b.md`) | `path` | ouvert |\n\
            | `a.list` : argument `more?` | — | encore |\n\
            | — sujets | — | `a.changed` |\n\
            | (réservé) `a.cell.*` | — | rien |\n\
            \n\
            | `z.after` | not | in the table |\n";
        let mut catalogue = Vec::new();
        let given = add_design(&mut catalogue, "a.md", design);
        assert_eq!(
            given.as_ref().map(|g| g.names.clone()),
            Ok(vec![
                "a.list".to_owned(),
                "a.open".to_owned(),
                "a.close".to_owned()
            ])
        );
        assert_eq!(
            given.map(|g| g.last_row),
            Ok("| (réservé) `a.cell.*` | — | rien |".to_owned())
        );
        let names: Vec<&str> = catalogue.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["a.list", "a.open", "a.close"]);
        assert_eq!(catalogue[0].text, "`cursor?` page `x\\|y` — encore");
        assert_eq!(catalogue[1].text, "`path` ouvert");
        // A second design that names a known command adds to its text.
        let other = "| Commande ou requête | R |\n|---|---|\n| `a.open` | aussi |\n";
        assert_eq!(
            add_design(&mut catalogue, "b.md", other).map(|g| g.names),
            Ok(vec!["a.open".to_owned()])
        );
        assert_eq!(catalogue[1].text, "`path` ouvert aussi");
        assert_eq!(catalogue[1].design, "a.md");
        assert!(add_design(&mut catalogue, "c.md", "no table").is_err());
        let bad = "| Commande ou requête | R |\n| `Not.a.name` | x |\n";
        assert!(add_design(&mut catalogue, "d.md", bad).is_err());
    }

    #[test]
    fn summaries_and_intentions_are_read_or_refused() {
        let summaries = read_summaries("# head\na.list\tList the a things\n\nb.open\tOpen b\n");
        assert_eq!(summaries.as_ref().map(HashMap::len), Ok(2));
        assert!(read_summaries("a.list\tone\na.list\ttwo\n").is_err());
        assert!(read_summaries("a.list\t\n").is_err());
        let long = format!("a.list\t{}\n", "x".repeat(SUMMARY_MOST_CHARS + 1));
        assert!(read_summaries(&long).is_err());
        let fits = format!("a.list\t{}\n", "é".repeat(SUMMARY_MOST_CHARS));
        assert!(read_summaries(&fits).is_ok());
        let catalogue = vec![Command {
            name: "a.list".into(),
            design: "a.md".into(),
            text: String::new(),
        }];
        let summaries = summaries.unwrap_or_default();
        assert_eq!(
            summary_mismatch(
                &catalogue,
                &summaries,
                &["a.md: «| `a.list` | x |»".to_owned()]
            ),
            "summaries of commands the designs do not have: b.open; the command tables were read \
             to these rows: a.md: «| `a.list` | x |»"
        );
        let mut more = catalogue.clone();
        more.push(Command {
            name: "c.cut".into(),
            design: "a.md".into(),
            text: String::new(),
        });
        let mut both = summaries.clone();
        both.remove("b.open");
        assert!(
            summary_mismatch(&more, &both, &["end".to_owned()])
                .starts_with("commands without a summary: c.cut; the command tables were read")
        );
        both.insert("c.cut".into(), "Cut c".into());
        assert_eq!(summary_mismatch(&more, &both, &["end".to_owned()]), "");
        assert_eq!(
            row_cited(&"x".repeat(ROW_CITED_CHARS)).chars().count(),
            ROW_CITED_CHARS
        );
        assert!(row_cited(&"x".repeat(ROW_CITED_CHARS + 1)).ends_with('…'));
        let intentions = read_intentions("# x\nopen the thing\ta.open, b.open\n");
        assert_eq!(
            intentions,
            Ok(vec![Intention {
                line: 2,
                query: "open the thing".into(),
                expected: vec!["a.open".into(), "b.open".into()],
            }])
        );
        assert!(read_intentions("no tab").is_err());
        assert!(read_intentions("\ta.open").is_err());
        assert!(read_intentions("words\tnot a name").is_err());
    }

    #[test]
    fn the_synthetic_catalogue_holds_the_real_one_and_repeats_by_its_seed() {
        let real = vec![Document {
            name: "a.list".into(),
            text: "x".into(),
        }];
        let first = synthetic(&real, 500, 7);
        let again = synthetic(&real, 500, 7);
        let other = synthetic(&real, 500, 8);
        assert!(first.is_ok());
        let first = first.unwrap_or_default();
        assert_eq!(first.len(), 500);
        assert_eq!(first[0], real[0]);
        assert_eq!(Ok(&first), again.as_ref());
        assert_ne!(Ok(&first), other.as_ref());
        let distinct: HashSet<&str> = first.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(distinct.len(), 500);
        assert!(first.iter().all(|d| is_command_name(&d.name)));
        assert!(
            first
                .iter()
                .all(|d| d.text.chars().count() <= SUMMARY_MOST_CHARS)
        );
        assert!(synthetic(&real, 0, 7).is_err());
        assert!(synthetic(&real, real.len() + GRAMMAR_NAMES + 1, 7).is_err());
        assert!(synthetic(&real, usize::MAX, 7).is_err());
        assert_ne!(catalogue_fingerprint(&first), catalogue_fingerprint(&real));
    }

    #[test]
    fn the_mean_length_counts_the_words_of_name_and_text() {
        let docs = [
            Document {
                name: "a.list".into(),
                text: "one two".into(),
            },
            Document {
                name: "b.get".into(),
                text: String::new(),
            },
        ];
        assert_eq!(mean_words(&docs), 3.0);
        assert_eq!(mean_words(&[]), 0.0);
    }

    #[test]
    fn every_summary_of_the_grammar_fits_and_every_verb_is_one() {
        let longest_domain = DOMAINS.iter().map(|d| d.len()).max().unwrap_or(0);
        let longest_object = OBJECTS.iter().map(|o| o.len()).max().unwrap_or(0);
        for (verb, summary) in VERBS {
            let filled = summary
                .replace("{d}", &"d".repeat(longest_domain))
                .replace("{o}", &"o".repeat(longest_object));
            assert!(filled.chars().count() <= SUMMARY_MOST_CHARS, "{verb}");
            assert!(summary.contains("{o}") && summary.contains("{d}"), "{verb}");
        }
        let verbs: HashSet<&str> = VERBS.iter().map(|(v, _)| *v).collect();
        assert_eq!(verbs.len(), VERBS.len());
        let (domains, objects) = (
            DOMAINS.iter().collect::<HashSet<_>>(),
            OBJECTS.iter().collect::<HashSet<_>>(),
        );
        assert_eq!(
            (domains.len(), objects.len()),
            (DOMAINS.len(), OBJECTS.len())
        );
    }
}
