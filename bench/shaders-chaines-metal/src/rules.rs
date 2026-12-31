//! The rule that chooses the way from Slang to Metal, written before any measure.

use crate::fields;
use bench_runner::{Gap, median_iqr, noise_gap};
use serde_json::{Map, Value, json};

/// The rule, as the result writes it.
pub const RULE: &str = "A way is admitted when it compiles every shader, the one that reads a \
    texture with them, and when the values it computes are those of the first way within the \
    gap set. Among the admitted ways, each shader gives a way its median over the lowest median \
    of that shader, or 1 when the noise rule does not tell the two apart. The way whose product \
    of those shares is the lowest is chosen; at the same product, the way the engine takes by \
    default, which gives the same bytes from the same sources (EX-4), then the first in the order \
    of the ways.";

/// The median and the interquartile range of the samples `samples`; `None` when there is none.
fn figure(samples: &Value) -> Option<(f64, f64)> {
    let mut sorted: Vec<f64> = samples
        .as_array()?
        .iter()
        .filter_map(Value::as_f64)
        .collect();
    sorted.sort_by(f64::total_cmp);
    (!sorted.is_empty()).then(|| median_iqr(&sorted))
}

/// Fixed (math): the thousandths of a whole.
const PERMILLE: f64 = 1000.0;

/// Why the way `way` is not admitted; none when it is.
fn why_not(way: &Value, most_gap: f64) -> Vec<String> {
    let mut why: Vec<String> = way[fields::REFUSED]
        .as_object()
        .into_iter()
        .flat_map(Map::keys)
        .map(|case| format!("{case} is refused"))
        .collect();
    for case in fields::TIMED_CASES {
        if !way[fields::REFUSED][case].is_null() {
            continue;
        }
        match way[fields::GAPS][case].as_f64() {
            Some(gap) if gap <= most_gap => {}
            Some(gap) => why.push(format!("{case} gives other values: a gap of {gap}")),
            None => why.push(format!("{case} gives values that cannot be compared")),
        }
        if figure(&way[fields::TIMES][case]).is_none() {
            why.push(format!("{case} is not timed"));
        }
    }
    why
}

/// The rule applied to the ways `ways`, the largest gap in thousandths.
pub fn read(ways: &[Value], gap_permille: f64) -> Value {
    let reasons: Vec<Vec<String>> = ways
        .iter()
        .map(|way| why_not(way, gap_permille / PERMILLE))
        .collect();
    let mut shares = vec![Map::new(); ways.len()];
    let mut products = vec![1.0; ways.len()];
    for case in fields::TIMED_CASES {
        let figures: Vec<(usize, (f64, f64))> = ways
            .iter()
            .enumerate()
            .filter(|(rank, _)| reasons[*rank].is_empty())
            .filter_map(|(rank, way)| Some((rank, figure(&way[fields::TIMES][case])?)))
            .collect();
        let Some(&(_, best)) = figures.iter().min_by(|a, b| a.1.0.total_cmp(&b.1.0)) else {
            continue;
        };
        for (rank, own) in figures {
            let share = match noise_gap(best, own, None) {
                Gap::FirstLower => own.0 / best.0,
                _ => 1.0,
            };
            shares[rank].insert(case.to_owned(), json!(share));
            products[rank] *= share;
        }
    }
    // `min_by` keeps the first of two equal keys, and `false` comes before `true`.
    let not_by_default = |rank: usize| ways[rank][fields::BY_DEFAULT] != json!(true);
    let chosen = (0..ways.len())
        .filter(|rank| reasons[*rank].is_empty())
        .min_by(|a, b| {
            products[*a]
                .total_cmp(&products[*b])
                .then_with(|| not_by_default(*a).cmp(&not_by_default(*b)))
        });
    let read: Vec<Value> = ways
        .iter()
        .enumerate()
        .map(|(rank, way)| {
            json!({
                fields::WAY: way[fields::WAY],
                "admitted": reasons[rank].is_empty(),
                "why_not": reasons[rank],
                "shares": shares[rank],
                "product": reasons[rank].is_empty().then_some(products[rank]),
            })
        })
        .collect();
    json!({
        "rule": RULE,
        "ways": read,
        "chosen": chosen.map(|rank| ways[rank][fields::WAY].clone()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A way whose shaders each take the times of `base`, the case `slow` taking `times` as long.
    fn way(name: &str, slow: &str, times: f64) -> Value {
        let samples = |case: &str| {
            let base = if case == slow { 100.0 * times } else { 100.0 };
            json!([base - 1.0, base, base + 1.0])
        };
        let of = |value: &dyn Fn(&str) -> Value| -> Value {
            fields::TIMED_CASES
                .into_iter()
                .map(|case| (case.to_owned(), value(case)))
                .collect::<Map<_, _>>()
                .into()
        };
        json!({
            fields::WAY: name,
            fields::REFUSED: {},
            fields::TIMES: of(&samples),
            fields::GAPS: of(&|_| json!(0.0)),
        })
    }

    /// The fastest way beyond the noise is chosen, and the first when the noise hides the gap.
    /// Faults: the first way always chosen; a gap of the noise that changes the way.
    #[test]
    fn the_fastest_beyond_the_noise_is_chosen() {
        let chosen = |first: f64| {
            read(&[way("one", "alu", first), way("two", "alu", 1.0)], 10.0)["chosen"].clone()
        };
        assert_eq!(chosen(1.5), json!("two"));
        assert_eq!(chosen(1.01), json!("one"));
    }

    /// At the same product, the way of the engine by default is chosen, and a faster one passes
    /// before it. Faults: the first way chosen, whose bytes change from one build to the next; the
    /// way by default kept against a faster one.
    #[test]
    fn at_the_same_speed_the_way_by_default_is_chosen() {
        let chosen = |second: f64| {
            let mut by_default = way("two", "alu", second);
            by_default[fields::BY_DEFAULT] = json!(true);
            read(&[way("one", "alu", 1.0), by_default], 10.0)["chosen"].clone()
        };
        assert_eq!(chosen(1.0), json!("two"));
        assert_eq!(chosen(1.5), json!("one"));
    }

    /// A way that refuses the texture, or whose values are others, is not chosen, however fast.
    /// Faults: a way no material can take chosen; a program that skips its work chosen for it.
    #[test]
    fn a_way_that_refuses_or_computes_otherwise_is_not_admitted() {
        let slow = way("one", "alu", 3.0);
        let mut refuses = way("two", "", 1.0);
        refuses[fields::REFUSED][fields::COMPILED_CASE] = json!("no texture");
        let mut other = way("three", "", 1.0);
        other[fields::GAPS]["memory"] = json!(0.5);
        let mut no_number = way("four", "", 1.0);
        no_number[fields::GAPS]["memory"] = Value::Null;
        let verdict = read(&[slow, refuses, other, no_number], 10.0);
        assert_eq!(verdict["chosen"], json!("one"));
        for rank in 1..4 {
            assert_eq!(verdict["ways"][rank]["admitted"], json!(false));
        }
    }

    /// No way admitted, none chosen. Fault: a way refused given as the choice.
    #[test]
    fn no_way_admitted_chooses_none() {
        let mut only = way("one", "", 1.0);
        only[fields::REFUSED]["alu"] = json!("no");
        assert_eq!(read(&[only], 10.0)["chosen"], Value::Null);
    }
}
