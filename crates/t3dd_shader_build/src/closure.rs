//! The closure of a source: the source, and every file it takes in, step by step
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/002-architecture.md`
//! §3.7). It is read from the lines of the text, without a compiler, so that the hash of the
//! sources of a generated file is checked on every machine.
//!
//! The lines taken: `import a.b;`, `import "a.slang";`, `__include a;`, `implementing a;` and
//! `#include "a.slang"`, comments left out; one of another form is refused. A line under a condition of the preprocessor counts
//! all the same: the closure may hold one file more than a compilation reads, never one less.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use t3dd_collections::{ContentHash, ContentHasher};

use crate::BuildError;
use crate::codes::SOURCE_MISSING;

/// Fixed (structure): the name of the file of the engine that declares what a shader is bound to.
pub(crate) const BINDING_FILE: &str = "t3dd_binding.slang";

/// Fixed (structure): its folder, under the root of the repository of the engine: what the seal of the
/// test shaders puts on the path of their compilations.
pub const BINDING_FOLDER: &str = "crates/t3dd_shader_build/shaders";

/// Its text, held by the program: the chain writes it on the path of every compilation.
pub(crate) const BINDING_TEXT: &str = include_str!("../shaders/t3dd_binding.slang");

/// Fixed (format): the extension of a source of Slang.
const SLANG_EXTENSION: &str = ".slang";

/// A source with every file it takes in, by their names relative to the folder of the shaders.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Closure {
    /// The files, in the order of their names.
    files: BTreeMap<String, String>,
    /// The hash of the files, reckoned once: each job of a source takes it.
    hash: ContentHash,
}

impl Closure {
    /// The closure of `sources`, in the folder `folder`; a refusal says the file by `shown`, what
    /// the folder is called.
    ///
    /// # Errors
    ///
    /// `shader_build.source_missing`, with the line that takes a file that is not there.
    pub fn read<'s>(
        folder: &Path,
        shown: &str,
        sources: impl IntoIterator<Item = &'s str>,
    ) -> Result<Self, BuildError> {
        let mut files = BTreeMap::new();
        let mut waiting: Vec<String> = sources.into_iter().map(str::to_owned).collect();
        while let Some(name) = waiting.pop() {
            if files.contains_key(&name) {
                continue;
            }
            let text = if name == BINDING_FILE && !folder.join(&name).is_file() {
                BINDING_TEXT.to_owned()
            } else {
                std::fs::read_to_string(folder.join(&name)).map_err(|error| {
                    BuildError::new(SOURCE_MISSING, format!("the source does not read: {error}"))
                        .at(format!("{shown}/{name}"), 0)
                })?
            };
            let taken = taken_files(&text).map_err(|line| {
                BuildError::new(
                    SOURCE_MISSING,
                    "the file taken here is not read: name it between quotes, or a module up to \
                     its `;`, without a macro",
                )
                .at(format!("{shown}/{name}"), line)
            })?;
            for (line, taken) in taken {
                let found = resolve(folder, &name, &taken).ok_or_else(|| {
                    BuildError::new(
                        SOURCE_MISSING,
                        format!("`{}` is not in the folder of the shaders", taken.said),
                    )
                    .at(format!("{shown}/{name}"), line)
                })?;
                waiting.push(found);
            }
            files.insert(name, text);
        }
        let mut hasher = ContentHasher::new();
        for (name, text) in &files {
            hash_text(&mut hasher, name);
            hash_text(&mut hasher, text);
        }
        Ok(Self {
            files,
            hash: hasher.finish(),
        })
    }

    /// The hash of its files: each name and each text behind its length, in the order of the
    /// names.
    pub fn hash(&self) -> ContentHash {
        self.hash
    }

    /// The name of each of its files.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.files.keys().map(String::as_str)
    }

    /// The text of each of its files.
    pub fn texts(&self) -> impl Iterator<Item = &str> {
        self.files.values().map(String::as_str)
    }
}

/// Adds `text` to `hasher`, behind its length: two texts put end to end never hash as others.
pub(crate) fn hash_text(hasher: &mut ContentHasher, text: &str) {
    hash_bytes(hasher, text.as_bytes());
}

/// Adds `bytes` to `hasher`, behind their length.
pub(crate) fn hash_bytes(hasher: &mut ContentHasher, bytes: &[u8]) {
    let length = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    hasher.update(&length.to_le_bytes());
    hasher.update(bytes);
}

/// A file a line takes in: what the line says, and the paths it may mean.
struct Taken {
    said: String,
    paths: Vec<String>,
}

/// The files the text `text` takes in, each with its line, from 1; or the line of a word that takes
/// one in a way this reading does not follow (a macro): it is refused, because a file left out of
/// the closure would change without a new compilation.
fn taken_files(text: &str) -> Result<Vec<(u32, Taken)>, u32> {
    let is_word = |character: char| character.is_ascii_alphanumeric() || character == '_';
    // Between a word and what it names: the blanks, and the mark of a line that goes on.
    let is_blank = |character: char| character.is_whitespace() || character == '\\';
    let text = without_comments(text);
    let mut rest = text.as_str();
    let mut taken = Vec::new();
    let (mut line, mut quoted, mut directive) = (1_u32, false, false);
    while let Some(first) = rest.chars().next() {
        let length = if is_word(first) && !quoted {
            rest.find(|character| !is_word(character))
                .unwrap_or(rest.len())
        } else {
            let next = rest[first.len_utf8()..].chars().next();
            first.len_utf8()
                + next
                    .filter(|next| is_quote_alone(first, *next))
                    .map_or(0, char::len_utf8)
        };
        let (word, after) = rest.split_at(length);
        rest = after;
        match first {
            '\n' => {
                line = line.saturating_add(1);
                quoted = false;
            }
            '"' => quoted = !quoted,
            _ => {}
        }
        // The rest of these lines is a text, not a source.
        if directive && matches!(word, "error" | "warning" | "pragma") {
            rest = rest.find('\n').map_or("", |end| &rest[end..]);
            directive = false;
            continue;
        }
        let named = after.trim_start_matches(is_blank);
        let file = match word {
            "include" if directive => Some(taken_file(named).filter(|_| named.starts_with('"'))),
            "import" | "__import" | "__include" | "implementing" => Some(taken_file(named)),
            _ => None,
        };
        if let Some(file) = file {
            taken.push((line, file.ok_or(line)?));
        }
        if !word.contains(is_blank) {
            directive = word == "#";
        }
    }
    Ok(taken)
}

/// The file named at the start of `named`: a path in quotes as it is, or a name of module, up to its
/// `;`, by its parts, whose `_` the compiler also reads as `-`.
fn taken_file(named: &str) -> Option<Taken> {
    if let Some(quoted) = named.strip_prefix('"') {
        let path = quoted.split('"').next()?.to_owned();
        return Some(Taken {
            said: path.clone(),
            paths: vec![path],
        });
    }
    let named = named.split(';').next()?.trim_end();
    let is_module = !named.is_empty()
        && named
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || matches!(character, '_' | '.'));
    is_module.then(|| {
        let path = format!("{}{SLANG_EXTENSION}", named.replace('.', "/"));
        let dashed = path.replace('_', "-");
        Taken {
            said: named.to_owned(),
            paths: vec![path, dashed],
        }
    })
}

/// The name, relative to `folder`, of the file `taken` by the file `by`: beside `by`, then from
/// the folder of the shaders, then the file of the engine.
fn resolve(folder: &Path, by: &str, taken: &Taken) -> Option<String> {
    let beside = Path::new(by).parent().unwrap_or(Path::new(""));
    let candidates = taken
        .paths
        .iter()
        .flat_map(|path| [beside.join(path), PathBuf::from(path)]);
    candidates
        .filter_map(|path| normal(&path))
        .find(|name| folder.join(name).is_file())
        .or_else(|| {
            taken
                .paths
                .iter()
                .any(|path| path == BINDING_FILE)
                .then(|| BINDING_FILE.to_owned())
        })
}

/// The path `path`, relative, its `.` and `..` followed, its parts separated by `/`; `None` when it
/// climbs out of the folder of the shaders.
fn normal(path: &Path) -> Option<String> {
    let mut parts: Vec<&str> = Vec::new();
    for part in path.components() {
        match part {
            std::path::Component::Normal(name) => parts.push(name.to_str()?),
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                parts.pop()?;
            }
            _ => return None,
        }
    }
    Some(parts.join("/"))
}

/// Whether the mark `next`, which follows `mark`, opens and closes no text: `\"`, `\\` and `'"'`.
fn is_quote_alone(mark: char, next: char) -> bool {
    matches!((mark, next), ('\\', '"' | '\\') | ('\'', '"'))
}

/// The text with every comment made blank, its lines kept.
pub(crate) fn without_comments(text: &str) -> String {
    let mut kept = String::with_capacity(text.len());
    let mut characters = text.chars().peekable();
    let mut quoted = false;
    while let Some(character) = characters.next() {
        match (character, characters.peek()) {
            (_, Some(&next)) if is_quote_alone(character, next) => {
                kept.push(character);
                kept.extend(characters.next());
            }
            ('"', _) => {
                quoted = !quoted;
                kept.push(character);
            }
            ('\n', _) => {
                quoted = false;
                kept.push(character);
            }
            ('/', Some('/')) if !quoted => {
                while characters.next_if(|next| *next != '\n').is_some() {}
            }
            ('/', Some('*')) if !quoted => {
                characters.next();
                let mut before = ' ';
                for inside in characters.by_ref() {
                    if inside == '\n' {
                        kept.push(inside);
                    }
                    if before == '*' && inside == '/' {
                        break;
                    }
                    before = inside;
                }
                kept.push(' ');
            }
            _ => kept.push(character),
        }
    }
    kept
}
