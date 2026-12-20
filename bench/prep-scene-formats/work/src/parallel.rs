//! Q-SC2: reading in parallel. The cutting into blocks timed alone (a loop over the lines, and
//! `memchr::memmem`), then the slices of `chunk` bytes read on 1 to 8 threads
//! (`std::thread::scope`), by toml_parser in the value-events form and, to compare, JSON Lines
//! by serde_json. Both parallel readings find their slices in their own pass, on one thread
//! before the others start, by the same work: a search from `chunk` bytes past each slice's
//! start, of the next block (`\n[[object]]` by `memmem`, its comments with it) for
//! toml_parser, of the next line end for JSON Lines.

use crate::checksum::Checksum;
use crate::events::{self, Cut, Form};
use crate::fields;
use crate::forms;
use crate::read::{expected, file, load};
use crate::serde_forms;
use bench_runner::timing::{self, Protocol, Timed};
use serde_json::{Value, json};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use toml_parser::lexer::Token;

/// Reads `slices` on one thread per worker, each slice taken by the next free thread (one
/// shared counter, no lock); the sums added. A thread that panics counts as one error.
pub fn over_threads<W: Send>(
    slices: &[(usize, usize)],
    workers: &mut [W],
    read: &(dyn Fn(&mut W, usize, usize, &mut Checksum) + Sync),
) -> Checksum {
    let next = AtomicUsize::new(0);
    let mut sum = Checksum::default();
    std::thread::scope(|scope| {
        let handles: Vec<_> = workers
            .iter_mut()
            .map(|worker| {
                let next = &next;
                scope.spawn(move || {
                    let mut own = Checksum::default();
                    while let Some(&(from, to)) = slices.get(next.fetch_add(1, Ordering::Relaxed)) {
                        read(worker, from, to, &mut own);
                    }
                    own
                })
            })
            .collect();
        for handle in handles {
            match handle.join() {
                Ok(own) => sum.add(&own),
                Err(_) => sum.errors += 1,
            }
        }
    });
    sum
}

/// The slices of a JSON Lines text after its head line: each ends at the first line end at or
/// past `chunk` bytes from its start.
fn line_slices(text: &[u8], from: usize, chunk: usize, out: &mut Vec<(usize, usize)>) {
    out.clear();
    let mut start = from;
    while start < text.len() {
        let probe = start.saturating_add(chunk).min(text.len());
        let end = memchr::memchr(b'\n', &text[probe..]).map_or(text.len(), |p| probe + p + 1);
        out.push((start, end));
        start = end;
    }
}

pub fn parallel(
    dir: &Path,
    n: usize,
    chunks: &[usize],
    threads: &[usize],
    p: Protocol,
) -> Result<Value, String> {
    let expected = expected(dir, n)?;
    let toml = load(&file(dir, n, fields::TOML))?;
    let jsonl = load(&file(dir, n, fields::JSONL))?;
    let finder = events::finder();
    // The blocks counted once, for the result; the parallel passes find their slices by probing.
    let mut starts = Vec::new();
    events::cut(toml.as_bytes(), Cut::Memmem, &finder, &mut starts);
    let blocks = starts.len();
    let jsonl_head = jsonl.find('\n').map_or(jsonl.len(), |p| p + 1);
    let (toml, jsonl, expected, finder) = (&toml, &jsonl, &expected, &finder);
    let mut cases = Vec::new();
    for how in [Cut::Lines, Cut::Memmem] {
        let mut found = Vec::with_capacity(blocks);
        let objects = expected.objects;
        cases.push(Timed::new(format!("cut/{}", how.name()), move || {
            events::cut(toml.as_bytes(), how, finder, &mut found);
            if found.len() as u64 == objects {
                Ok(())
            } else {
                Err(format!("the cut found {} blocks", found.len()))
            }
        }));
    }
    for &chunk in chunks {
        for &count in threads {
            let mut workers: Vec<Vec<Token>> = vec![Vec::new(); count];
            let mut head_tokens = Vec::new();
            let mut slices = Vec::new();
            let id = forms::parallel_case(chunk, count);
            let label = id.clone();
            cases.push(Timed::new(id, move || {
                let head = events::probe_slices(toml.as_bytes(), chunk, finder, &mut slices);
                let mut sum = Checksum::default();
                events::read_into(&toml[..head], Form::ValueEvents, &mut head_tokens, &mut sum);
                let read = |tokens: &mut Vec<Token>, from: usize, to: usize, s: &mut Checksum| {
                    events::read_into(&toml[from..to], Form::ValueEvents, tokens, s);
                };
                sum.add(&over_threads(&slices, &mut workers, &read));
                sum.differs(expected, &label).map_or(Ok(()), Err)
            }));
            let mut workers = vec![(); count];
            let mut slices = Vec::new();
            let id = format!("serde_json/jsonl/parallel/{chunk}/{count}");
            let label = id.clone();
            cases.push(Timed::new(id, move || {
                line_slices(jsonl.as_bytes(), jsonl_head, chunk, &mut slices);
                let mut sum = serde_forms::read_jsonl(&jsonl[..jsonl_head]);
                let read = |_: &mut (), from: usize, to: usize, s: &mut Checksum| {
                    serde_forms::read_jsonl_lines(&jsonl[from..to], s);
                };
                sum.add(&over_threads(&slices, &mut workers, &read));
                sum.differs(expected, &label).map_or(Ok(()), Err)
            }));
        }
    }
    let timings = timing::measure(crate::PROGRAM, &mut cases, p, &format!("parallel {n}"))?;
    Ok(json!({
        "protocol": p.to_json(),
        fields::OBJECTS: n,
        fields::BYTES: { fields::TOML: toml.len(), fields::JSONL: jsonl.len() },
        fields::BLOCKS: blocks,
        "slices_in_the_pass": "each parallel pass finds its slices first, on one thread, searching from chunk bytes past each slice's start: toml_parser the next block by memmem (`\\n[[object]]`, its comments with it), JSON Lines the next line end",
        fields::CHUNKS: chunks,
        fields::THREADS: threads,
        fields::TIMINGS: timings,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_slices_end_at_line_ends() {
        let text = b"h\naaaa\nbb\ncccccc\nd\n";
        let mut out = Vec::new();
        line_slices(text, 2, 3, &mut out);
        assert_eq!(out.first().map(|s| s.0), Some(2));
        assert_eq!(out.last().map(|s| s.1), Some(text.len()));
        for w in out.windows(2) {
            assert_eq!(w[0].1, w[1].0);
            assert_eq!(text[w[0].1 - 1], b'\n');
        }
        // A slice wider than any text: one slice, to the end.
        line_slices(text, 2, usize::MAX, &mut out);
        assert_eq!(out, [(2, text.len())]);
    }
}
