//! The closure of a source: the source, and every file it takes in, step by step
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/002-architecture.md`
//! §3.7). It is read from the lines of the text, without a compiler, so that the hash of the
//! sources of a generated file is checked on every machine.
//!
//! The lines taken: `import a.b;`, `import "a.slang";`, `__include a;`, `implementing a;` and
//! `#include "a.slang"`, comments left out. A line under a condition of the preprocessor counts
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
            for (line, taken) in taken_files(&text) {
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
        Ok(Self { files })
    }

    /// The hash of its files: each name and each text behind its length, in the order of the
    /// names.
    pub fn hash(&self) -> ContentHash {
        let mut hasher = ContentHasher::new();
        for (name, text) in &self.files {
            hash_text(&mut hasher, name);
            hash_text(&mut hasher, text);
        }
        hasher.finish()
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

/// The files the text `text` takes in, each with its line, from 1.
fn taken_files(text: &str) -> Vec<(u32, Taken)> {
    let mut taken = Vec::new();
    for (number, line) in (1_u32..).zip(without_comments(text).lines()) {
        let line = line.trim();
        // Several statements may share one line.
        for statement in line.split(';').map(str::trim) {
            let named = ["import", "__include", "implementing"]
                .iter()
                .find_map(|word| argument_of(statement, word))
                .or_else(|| {
                    let directive = statement.strip_prefix('#')?.trim_start();
                    argument_of(directive, "include").filter(|path| path.starts_with('"'))
                });
            if let Some(file) = named.and_then(taken_file) {
                taken.push((number, file));
            }
        }
    }
    taken
}

/// What follows the word `word` at the start of `statement`; the marks before an import that gives
/// it on (`__exported`, `public`) are skipped.
fn argument_of<'t>(statement: &'t str, word: &str) -> Option<&'t str> {
    let statement = ["__exported", "public"]
        .iter()
        .find_map(|mark| statement.strip_prefix(mark))
        .map_or(statement, str::trim_start);
    let rest = statement.strip_prefix(word)?;
    rest.starts_with([' ', '\t', '"'])
        .then(|| rest.trim())
        .filter(|rest| !rest.is_empty())
}

/// The file the argument `named` of a line names: a path in quotes as it is, a name of module by
/// its parts, whose `_` the compiler also reads as `-`.
fn taken_file(named: &str) -> Option<Taken> {
    if let Some(quoted) = named.strip_prefix('"') {
        let path = quoted.split('"').next()?.to_owned();
        return Some(Taken {
            said: path.clone(),
            paths: vec![path],
        });
    }
    let is_module = named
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

/// The text with every comment made blank, its lines kept.
pub(crate) fn without_comments(text: &str) -> String {
    let mut kept = String::with_capacity(text.len());
    let mut characters = text.chars().peekable();
    let mut quoted = false;
    while let Some(character) = characters.next() {
        match (character, characters.peek()) {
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
