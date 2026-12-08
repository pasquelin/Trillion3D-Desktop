//! Q-SC1 (reading on one thread, every candidate) and the single reading that Q-SC3 runs
//! under the system's measure of peak memory.

use crate::checksum::Checksum;
use crate::events::{self, Blocks, Form};
use crate::{serde_forms, trees};
use bench_runner::timing::{self, Protocol, Timed};
use memchr::memmem;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// The file forms, by extension.
pub const FORMS: [&str; 4] = ["toml", "jsonl", "ron", "kdl"];

/// One candidate reading: its id, the form it reads, and how.
pub struct Case {
    pub id: &'static str,
    pub form: &'static str,
    how: How,
}

#[derive(Clone, Copy)]
enum How {
    Whole(Form),
    Blocks(Form),
    TomlTree,
    Jsonl,
    Ron,
    KdlTree,
}

pub const CASES: [Case; 8] = [
    Case {
        id: "toml_parser/direct/whole",
        form: "toml",
        how: How::Whole(Form::Direct),
    },
    Case {
        id: "toml_parser/direct/blocks",
        form: "toml",
        how: How::Blocks(Form::Direct),
    },
    Case {
        id: "toml_parser/value-events/whole",
        form: "toml",
        how: How::Whole(Form::ValueEvents),
    },
    Case {
        id: "toml_parser/value-events/blocks",
        form: "toml",
        how: How::Blocks(Form::ValueEvents),
    },
    Case {
        id: "toml/tree",
        form: "toml",
        how: How::TomlTree,
    },
    Case {
        id: "serde_json/jsonl",
        form: "jsonl",
        how: How::Jsonl,
    },
    Case {
        id: "ron/serde",
        form: "ron",
        how: How::Ron,
    },
    Case {
        id: "kdl/tree",
        form: "kdl",
        how: How::KdlTree,
    },
];

pub fn case(id: &str) -> Option<&'static Case> {
    CASES.iter().find(|c| c.id == id)
}

impl Case {
    /// One reading of `text`.
    pub fn read(
        &self,
        text: &str,
        chunk: usize,
        blocks: &mut Blocks,
        finder: &memmem::Finder,
    ) -> Checksum {
        match self.how {
            How::Whole(form) => events::read_whole(text, form),
            How::Blocks(form) => blocks.read(text, form, chunk, finder),
            How::TomlTree => trees::read_toml(text),
            How::Jsonl => serde_forms::read_jsonl(text),
            How::Ron => serde_forms::read_ron(text),
            How::KdlTree => trees::read_kdl(text),
        }
    }
}

pub fn file(dir: &Path, objects: usize, form: &str) -> PathBuf {
    dir.join(format!("scene-{objects}.{form}"))
}

pub fn expected_file(dir: &Path, objects: usize) -> PathBuf {
    dir.join(format!("expected-{objects}.json"))
}

pub fn load(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
}

/// The expected checksum written by the generation.
pub fn expected(dir: &Path, objects: usize) -> Result<Checksum, String> {
    let path = expected_file(dir, objects);
    let value: Value = serde_json::from_str(&load(&path)?).map_err(|e| e.to_string())?;
    let whole = |key: &str| {
        value[key]
            .as_u64()
            .ok_or(format!("{}: no {key}", path.display()))
    };
    Ok(Checksum {
        objects: whole("objects")?,
        blocks: whole("blocks")?,
        numbers: whole("numbers")?,
        number_bits: value["number_bits"]
            .as_str()
            .and_then(|t| t.parse().ok())
            .ok_or("no number_bits")?,
        texts: whole("texts")?,
        text_bytes: whole("text_bytes")?,
        errors: whole("errors")?,
    })
}

/// Q-SC1 at each size: the cases given, those to skip (`id@objects`) left out.
pub fn read(
    dir: &Path,
    sizes: &[usize],
    ids: &[String],
    skip: &[String],
    chunk: usize,
    p: Protocol,
) -> Result<Value, String> {
    let finder = events::finder();
    let mut out = Vec::new();
    for &n in sizes {
        let expected = expected(dir, n)?;
        let chosen: Vec<&Case> = ids
            .iter()
            .map(|id| case(id).ok_or(format!("unknown case {id}")))
            .collect::<Result<Vec<_>, _>>()?
            .into_iter()
            .filter(|c| !skip.contains(&format!("{}@{n}", c.id)))
            .collect();
        let mut texts: Vec<(&str, String)> = Vec::new();
        for form in FORMS {
            if chosen.iter().any(|c| c.form == form) {
                texts.push((form, load(&file(dir, n, form))?));
            }
        }
        let text_of = |form: &str| {
            texts
                .iter()
                .find(|(f, _)| *f == form)
                .map(|(_, t)| t.as_str())
                .unwrap_or("")
        };
        let mut cases = Vec::new();
        for c in &chosen {
            let text = text_of(c.form);
            let mut blocks = Blocks::default();
            let finder = &finder;
            let expected = &expected;
            cases.push(Timed::new(c.id, move || {
                let sum = c.read(text, chunk, &mut blocks, finder);
                sum.differs(expected, c.id).map_or(Ok(()), Err)
            }));
        }
        let timings = timing::measure(crate::PROGRAM, &mut cases, p, &format!("read {n}"))?;
        drop(cases);
        let bytes: serde_json::Map<String, Value> = texts
            .iter()
            .map(|(f, t)| ((*f).to_owned(), json!(t.len())))
            .collect();
        out.push(json!({ "objects": n, "bytes": bytes, "timings": timings }));
    }
    Ok(json!({ "protocol": p.to_json(), "block_chunk_bytes": chunk, "sizes": out }))
}

/// One reading of `id` (or, for `baseline/<form>`, the file loaded and nothing read): the
/// process's peak memory is read around it by the bench's command. Prints the checksum.
pub fn peak(dir: &Path, n: usize, id: &str, chunk: usize) -> Result<Value, String> {
    if let Some(form) = id.strip_prefix("baseline/") {
        let text = load(&file(dir, n, form))?;
        return Ok(json!({ "case": id, "bytes": std::hint::black_box(text).len() }));
    }
    let c = case(id).ok_or(format!("unknown case {id}"))?;
    let text = load(&file(dir, n, c.form))?;
    let expected = expected(dir, n)?;
    let sum = c.read(&text, chunk, &mut Blocks::default(), &events::finder());
    if let Some(problem) = sum.differs(&expected, id) {
        return Err(problem);
    }
    Ok(json!({ "case": id, "bytes": text.len(), "checksum": sum.to_json() }))
}
