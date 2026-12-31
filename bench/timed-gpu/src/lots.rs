//! The lots of a shape (README.md), played the same way by every measured program of `t3dd_gpu`:
//! the first image of the device on its own (it plans for the parts the one before wanted: none),
//! then the lots of warm-up, then the lots kept, each of R images, every image checked as asked
//! (`not_as_asked`). The first image that did not run as asked refuses its lot, and the shape stops
//! on it. Each program gives only what it sums of an image ([`LotSums`]).

use bench_runner::ParamsReader;
use serde_json::{Value, json};

use crate::{Reading, not_as_asked};

/// A lot refused: the image that did not run as asked, and why. The first image of a device,
/// played before any lot, has no lot (`None`, written `null`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refused {
    /// The lot, `None` for the first image of the device.
    pub lot: Option<u64>,
    /// The image in its lot.
    pub image: u64,
    /// Why.
    pub why: String,
}

impl Refused {
    /// As a path of the result writes it: `null` when no lot was refused.
    pub fn written(refused: Option<&Refused>) -> Value {
        refused.map_or(
            Value::Null,
            |r| json!({ "lot": r.lot, "image": r.image, "why": r.why }),
        )
    }
}

/// What a launch prints of its `paths`, read once every shape was played: the step of the clock,
/// over `changes` changes of it ([`bench_runner::clock_step_or_refusal`]), outside any lot, given
/// to each path as its resolution (`resolution_ns`), the finest one reading of its time is read
/// to, and beside them (`clock_step_ns`).
pub fn with_clock_step(mut paths: Vec<Value>, changes: u64) -> Result<Value, String> {
    let step = bench_runner::clock_step_or_refusal(changes)?;
    for path in &mut paths {
        path["resolution_ns"] = json!(step);
    }
    Ok(json!({ "paths": paths, "clock_step_ns": step }))
}

/// The counts of the lots of a shape.
#[derive(Clone, Copy, Debug)]
pub struct LotCounts {
    /// R, the images of a lot.
    pub images: u64,
    /// The lots of warm-up, played and set aside.
    pub warmup_lots: u64,
    /// The lots kept.
    pub lots: u64,
    /// The blocks every plan must share the bands in: the parts asked.
    pub blocks: u64,
}

impl LotCounts {
    /// The counts `params` gives (`images`, then the lots and the lots of warm-up,
    /// `bench_runner::pair::read_lots`), the blocks the `parts` asked: the one reading of them for
    /// every measured program of `t3dd_gpu`.
    ///
    /// # Errors
    ///
    /// A count absent from `params`, or not a whole number.
    pub fn read(params: &ParamsReader, parts: u32) -> Result<LotCounts, String> {
        let images = params.whole("images")?;
        let (lots, warmup_lots) = bench_runner::pair::read_lots(params)?;
        Ok(LotCounts {
            images,
            warmup_lots,
            lots,
            blocks: u64::from(parts),
        })
    }
}

/// What a program sums of the images of a lot.
pub trait LotSums {
    /// Adds an image of the current lot, run as asked.
    fn add(&mut self, reading: &Reading);
    /// Ends the current lot of `images` images: kept, or set aside (`kept` false, the warm-up).
    fn end_lot(&mut self, images: u64, kept: bool);
}

/// Plays the lots of a shape with `image`, one image of the shape each call, and `sums`: the lot
/// refused, if one was. The inner error of `image` refuses a lot; its outer error stops the
/// launch.
///
/// # Errors
///
/// The outer error of an image.
pub fn play_lots(
    image: &mut dyn FnMut() -> Result<Result<Reading, String>, String>,
    counts: &LotCounts,
    sums: &mut dyn LotSums,
) -> Result<Option<Refused>, String> {
    if let Err(why) = image()? {
        return Ok(Some(Refused {
            lot: None,
            image: 0,
            why: format!("the first image of the device: {why}"),
        }));
    }
    for lot in 0..counts.warmup_lots.saturating_add(counts.lots) {
        for rank in 0..counts.images {
            let as_asked = image()?
                .and_then(|reading| not_as_asked(&reading, counts.blocks).map_or(Ok(reading), Err));
            match as_asked {
                Ok(reading) => sums.add(&reading),
                Err(why) => {
                    return Ok(Some(Refused {
                        lot: Some(lot),
                        image: rank,
                        why,
                    }));
                }
            }
        }
        sums.end_lot(counts.images, lot >= counts.warmup_lots);
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Fixed (test): an image as asked, of one block.
    const GOOD: Reading = Reading {
        plan_ns: 1,
        plans: 1,
        blocks: 1,
        participants: 1,
        parts_ns: 10,
        part_calls: 1,
        submit_ns: 1,
        submits: 1,
    };

    #[derive(Default)]
    struct Kept {
        sum: u64,
        values: Vec<u64>,
        aside: u64,
    }

    impl LotSums for Kept {
        fn add(&mut self, reading: &Reading) {
            self.sum += reading.parts_ns;
        }

        fn end_lot(&mut self, _: u64, kept: bool) {
            if kept {
                self.values.push(self.sum);
            } else {
                self.aside += 1;
            }
            self.sum = 0;
        }
    }

    const COUNTS: LotCounts = LotCounts {
        images: 2,
        warmup_lots: 1,
        lots: 3,
        blocks: 1,
    };

    /// The first image apart, the warm-up set aside, the lots kept summed.
    #[test]
    fn the_lots_are_the_warm_up_then_those_kept() {
        let mut kept = Kept::default();
        let refused = play_lots(&mut || Ok(Ok(GOOD)), &COUNTS, &mut kept);
        assert_eq!(refused, Ok(None));
        assert_eq!(kept.values, vec![20, 20, 20]);
        assert_eq!(kept.aside, 1);
    }

    /// An image not as asked refuses its lot, said with its rank; the first image of the device
    /// has no lot.
    #[test]
    fn an_image_not_as_asked_refuses_its_lot() {
        let mut calls = 0;
        let refused = play_lots(
            &mut || {
                calls += 1;
                Ok(Ok(if calls == 5 {
                    Reading { blocks: 2, ..GOOD }
                } else {
                    GOOD
                }))
            },
            &COUNTS,
            &mut Kept::default(),
        );
        let refused = refused.unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(
            refused.as_ref().map(|r| (r.lot, r.image)),
            Some((Some(1), 1))
        );
        let first = play_lots(
            &mut || Ok(Err("x".to_owned())),
            &COUNTS,
            &mut Kept::default(),
        );
        let first = first.unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(first.as_ref().map(|r| r.lot), Some(None));
        assert!(Refused::written(None).is_null());
        assert_eq!(
            Refused::written(first.as_ref())["why"],
            json!("the first image of the device: x")
        );
    }
}
