//! The measure: every shader by every way in rounds, the orders drawn, and the values of each way
//! against those of the first.

use std::path::PathBuf;
use std::time::Duration;

use bench_runner::{ParamsReader, SplitMix64};
use serde_json::{Map, Value, json};
use t3dd_gpu::PipelineId;
use t3dd_shader_build::MetalRoute;

use crate::card::{Card, GROUP};
use crate::chains::{Place, built};
use crate::fields;

/// Fixed (structure): the shader that fills what the others read, built by the first way for all.
const FILL: &str = "fill";

/// What a way gave.
struct Way {
    route: MetalRoute,
    refused: Map<String, Value>,
    /// The pipeline of each shader timed, none when the way refuses it.
    pipelines: Vec<Option<PipelineId>>,
    /// The samples of each, in nanoseconds per computation.
    times: Vec<Vec<f64>>,
    /// The values each computes.
    values: Vec<Vec<f32>>,
}

/// Fixed (math): the nanoseconds of a second.
const NANOS_PER_SECOND: f64 = 1e9;

/// The largest gap between two series of values: relative above one, as it is under one; `None`
/// when a value is not a number, or when they are not as many.
fn largest_gap(one: &[f32], other: &[f32]) -> Option<f32> {
    if one.len() != other.len() {
        return None;
    }
    one.iter().zip(other).try_fold(0.0_f32, |largest, (a, b)| {
        let gap = (a - b).abs() / a.abs().max(b.abs()).max(1.0);
        gap.is_finite().then_some(largest.max(gap))
    })
}

/// Builds every shader by `route`, and makes the pipelines of those timed.
fn way(card: &Card, place: &Place, route: MetalRoute) -> Result<Way, String> {
    let mut refused = Map::new();
    let mut pipelines = Vec::new();
    for case in fields::TIMED_CASES {
        let made = built(place, case, route)?.and_then(|package| card.pipeline(&package, case));
        pipelines.push(match made {
            Ok(pipeline) => Some(pipeline),
            Err(why) => {
                refused.insert(case.to_owned(), json!(why));
                None
            }
        });
    }
    if let Err(why) = built(place, fields::COMPILED_CASE, route)? {
        refused.insert(fields::COMPILED_CASE.to_owned(), json!(why));
    }
    let cases = pipelines.len();
    Ok(Way {
        route,
        refused,
        pipelines,
        times: vec![Vec::new(); cases],
        values: vec![Vec::new(); cases],
    })
}

/// The launch the settings `reader` ask.
pub fn run(reader: &ParamsReader<'_>) -> Result<Value, String> {
    let elements = reader.whole_u32(fields::ELEMENTS)?;
    let rounds = reader.whole_u32(fields::ROUNDS)?;
    let light_count = reader.whole_u32(fields::LIGHTS)?;
    let dispatches = reader.whole_u32(fields::DISPATCHES)?;
    let samples = reader.count(fields::SAMPLES)?;
    let warmup = reader.count(fields::WARMUP)?;
    let limit: Duration = reader.millis(fields::WAIT_LIMIT_MS)?;
    let place = Place {
        root: PathBuf::from(reader.text(fields::ROOT)?),
        work: PathBuf::from(reader.text(fields::WORK)?),
        deadline: limit,
    };
    std::fs::create_dir_all(&place.work).map_err(|error| error.to_string())?;

    let card = Card::open(elements, limit)?;
    let (source, lights, target) = (card.elements()?, card.elements()?, card.elements()?);
    let first = MetalRoute::ALL[0];
    let fill = card.pipeline(&built(&place, FILL, first)??, FILL)?;
    for filled in [source, lights] {
        card.compute(fill, [elements, 0, filled.rank, 0, 0, 0], elements, 1)?;
    }
    let push = [
        elements,
        source.rank,
        target.rank,
        lights.rank,
        light_count,
        rounds,
    ];

    let mut ways = Vec::new();
    for route in MetalRoute::ALL {
        ways.push(way(&card, &place, route)?);
    }
    // The values first, before any time is read.
    for way in &mut ways {
        for (pipeline, values) in way.pipelines.iter().zip(&mut way.values) {
            if let Some(pipeline) = *pipeline {
                card.compute(pipeline, push, elements, 1)?;
                *values = card.read(target)?;
            }
        }
    }

    let mut turns: Vec<(usize, usize)> = (0..ways.len())
        .flat_map(|way| (0..fields::TIMED_CASES.len()).map(move |case| (way, case)))
        .collect();
    let mut order = SplitMix64::new(reader.whole(fields::SEED)?);
    let mut empty = Vec::new();
    for round in 0..warmup + samples {
        order.shuffle(&mut turns);
        for &(way, case) in &turns {
            let way = &mut ways[way];
            let Some(pipeline) = way.pipelines[case] else {
                continue;
            };
            let time = card.compute(pipeline, push, elements, dispatches)?;
            if round >= warmup {
                way.times[case].push(time.as_secs_f64() * NANOS_PER_SECOND / f64::from(dispatches));
            }
        }
        // One group filled: what a submission costs whatever it computes.
        let time = card.compute(fill, [GROUP, 0, target.rank, 0, 0, 0], GROUP, 1)?;
        if round >= warmup {
            empty.push(time.as_secs_f64() * NANOS_PER_SECOND);
        }
    }

    // The values of a case are compared with those of the first way that computes it.
    let compared = |case: usize| ways.iter().find(|way| way.pipelines[case].is_some());
    let mut written = Vec::new();
    for way in &ways {
        let mut times = Map::new();
        let mut gaps = Map::new();
        for (case, name) in fields::TIMED_CASES.into_iter().enumerate() {
            if way.pipelines[case].is_some()
                && let Some(first) = compared(case)
            {
                times.insert(name.to_owned(), json!(way.times[case]));
                gaps.insert(
                    name.to_owned(),
                    json!(largest_gap(&first.values[case], &way.values[case])),
                );
            }
        }
        written.push(json!({
            fields::WAY: way.route.as_str(),
            fields::BY_DEFAULT: way.route == MetalRoute::default(),
            fields::REFUSED: way.refused,
            fields::TIMES: times,
            fields::GAPS: gaps,
        }));
    }
    Ok(json!({ fields::WAYS: written, fields::EMPTY: empty }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A gap is relative above one and as it is under one; a value that is no number is said.
    /// Faults: a dark value whose last bit differs read as a large gap; a program that computes
    /// no number taken for the same.
    #[test]
    fn a_gap_is_relative_and_never_hides_what_is_no_number() {
        assert_eq!(largest_gap(&[200.0, 0.0], &[100.0, 0.25]), Some(0.5));
        assert_eq!(largest_gap(&[1.0], &[f32::NAN]), None);
        assert_eq!(largest_gap(&[1.0], &[]), None);
    }
}
