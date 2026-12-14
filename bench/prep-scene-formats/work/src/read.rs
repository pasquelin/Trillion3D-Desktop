//! Q-SC1 (reading on one thread, every candidate) and the single reading that Q-SC3 runs
//! under the system's measure of peak memory.

use crate::checksum::Checksum;
use crate::events::{self, Blocks, Form};
use crate::fields;
use crate::forms::{self, FORMS};
use crate::{serde_forms, trees};
use bench_runner::timing::{self, Protocol, Timed};
use memchr::memmem;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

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

/// The cases, each read by its place in [`forms::READ_CASES`], the one list of their ids.
pub const CASES: [Case; forms::READ_CASES.len()] = [
    Case {
        id: forms::READ_CASES[0],
        form: fields::TOML,
        how: How::Whole(Form::Direct),
    },
    Case {
        id: forms::READ_CASES[1],
        form: fields::TOML,
        how: How::Blocks(Form::Direct),
    },
    Case {
        id: forms::READ_CASES[2],
        form: fields::TOML,
        how: How::Whole(Form::ValueEvents),
    },
    Case {
        id: forms::READ_CASES[3],
        form: fields::TOML,
        how: How::Blocks(Form::ValueEvents),
    },
    Case {
        id: forms::READ_CASES[4],
        form: fields::TOML,
        how: How::TomlTree,
    },
    Case {
        id: forms::READ_CASES[5],
        form: fields::JSONL,
        how: How::Jsonl,
    },
    Case {
        id: forms::READ_CASES[6],
        form: fields::RON,
        how: How::Ron,
    },
    Case {
        id: forms::READ_CASES[7],
        form: fields::KDL,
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
    std::fs::read_to_string(path).map_err(bench_runner::io_failed_on(path))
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
        objects: whole(fields::OBJECTS)?,
        blocks: whole(fields::BLOCKS)?,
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
        out.push(json!({ fields::OBJECTS: n, fields::BYTES: bytes, fields::TIMINGS: timings }));
    }
    Ok(json!({ "protocol": p.to_json(), "block_chunk_bytes": chunk, fields::SIZES: out }))
}

/// One reading of `id` (or, for `baseline/<form>`, the file loaded and nothing read): the
/// process's peak memory is read around it by the bench's command. Prints the checksum.
pub fn peak(dir: &Path, n: usize, id: &str, chunk: usize) -> Result<Value, String> {
    if let Some(form) = id.strip_prefix("baseline/") {
        let text = load(&file(dir, n, form))?;
        return Ok(json!({ fields::CASE: id, fields::BYTES: std::hint::black_box(text).len() }));
    }
    let c = case(id).ok_or(format!("unknown case {id}"))?;
    let text = load(&file(dir, n, c.form))?;
    let expected = expected(dir, n)?;
    let sum = c.read(&text, chunk, &mut Blocks::default(), &events::finder());
    if let Some(problem) = sum.differs(&expected, id) {
        return Err(problem);
    }
    Ok(json!({ fields::CASE: id, fields::BYTES: text.len(), "checksum": sum.to_json() }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_case_is_read_in_the_order_of_the_one_list_of_ids() {
        assert_eq!(CASES.map(|c| c.id), forms::READ_CASES);
    }
}
