use t3dd_base::test_support::{allocations_of, handle_at, handle_at_generation};

use super::*;

fn pipeline(index: u32) -> PipelineId {
    PipelineId::from_raw(handle_at(index))
}

fn recipe(index: u32) -> RecipeId {
    RecipeId::from_raw(handle_at(index))
}

fn ready(index: u32) -> Option<Candidate> {
    Some(Candidate {
        pipeline: pipeline(index),
        ready: true,
    })
}

fn queue(slots: usize) -> Arc<UnforeseenQueue> {
    UnforeseenQueue::new(NonZeroUsize::new(slots).unwrap_or(NonZeroUsize::MIN))
}

/// Recipe 0: variants 0 (ready) and 1 (pending), its branching variant ready, its neutral
/// matter ready; recipe 1: no fallback ready.
fn table(fallback: UnforeseenFallback, unforeseen: &Arc<UnforeseenQueue>) -> VariantTable {
    let mut builder = VariantTableBuilder::new();
    builder.recipe(recipe(0), ready(10), ready(20));
    builder.recipe(
        recipe(1),
        Some(Candidate {
            pipeline: pipeline(11),
            ready: false,
        }),
        None,
    );
    builder.variant(
        recipe(0),
        AxisValues(0),
        Candidate {
            pipeline: pipeline(1),
            ready: true,
        },
    );
    builder.variant(
        recipe(0),
        AxisValues(1),
        Candidate {
            pipeline: pipeline(2),
            ready: false,
        },
    );
    builder.build(fallback, true, unforeseen)
}

#[test]
fn the_chain_of_fallback_gives_the_best_ready() {
    let unforeseen = queue(8);
    let table = table(UnforeseenFallback::Branching, &unforeseen);
    assert_eq!(table.variants(), 2);
    assert_eq!(
        table.get(recipe(0), AxisValues(0)),
        Some(Resolved {
            pipeline: pipeline(1),
            quality: PipelineQuality::Specialized
        })
    );
    // Declared and pending: the variant with branches, and no unforeseen case.
    assert_eq!(
        table.get(recipe(0), AxisValues(1)),
        Some(Resolved {
            pipeline: pipeline(10),
            quality: PipelineQuality::Branching
        })
    );
    assert_eq!(unforeseen.take(), None);
    // Not declared: the variant with branches, and the case deposited.
    assert_eq!(
        table
            .get(recipe(0), AxisValues(3))
            .map(|resolved| resolved.quality),
        Some(PipelineQuality::Branching)
    );
    assert_eq!(
        unforeseen.take(),
        Some(Unforeseen {
            recipe: recipe(0),
            values: AxisValues(3)
        })
    );
    // Nothing ready: the pass is skipped.
    assert_eq!(table.get(recipe(1), AxisValues(0)), None);
    // A handle of another generation is a recipe gone.
    let stale = RecipeId::from_raw(handle_at_generation(0, 2));
    assert_eq!(table.get(stale, AxisValues(0)), None);
}

#[test]
fn the_fallback_follows_its_setting() {
    let unforeseen = queue(8);
    let neutral = table(UnforeseenFallback::Neutral, &unforeseen);
    assert_eq!(
        neutral
            .get(recipe(0), AxisValues(5))
            .map(|resolved| resolved.quality),
        Some(PipelineQuality::Neutral)
    );
    let skip = table(UnforeseenFallback::Skip, &unforeseen);
    assert_eq!(skip.get(recipe(0), AxisValues(5)), None);
    assert_eq!(
        skip.get(recipe(0), AxisValues(0))
            .map(|resolved| resolved.quality),
        Some(PipelineQuality::Specialized)
    );
}

#[test]
fn a_full_queue_loses_the_deposit_counted() {
    let unforeseen = queue(1);
    let table = table(UnforeseenFallback::Branching, &unforeseen);
    let _ = table.get(recipe(0), AxisValues(7));
    let _ = table.get(recipe(0), AxisValues(6));
    assert_eq!(unforeseen.dropped(), 1);
    assert!(unforeseen.take().is_some());
    assert_eq!(unforeseen.take(), None);
}

/// A table built with the capture off deposits nothing, and still falls back. Fault seen failing:
/// `shader.inventory.capture = false` that kept every unforeseen case flowing into the capture.
#[test]
fn no_deposit_while_the_capture_is_off() {
    let unforeseen = queue(8);
    let mut builder = VariantTableBuilder::new();
    builder.recipe(recipe(0), ready(10), None);
    let table = builder.build(UnforeseenFallback::Branching, false, &unforeseen);
    assert_eq!(
        table
            .get(recipe(0), AxisValues(5))
            .map(|resolved| resolved.quality),
        Some(PipelineQuality::Branching)
    );
    assert_eq!(unforeseen.take(), None);
}

/// `gpu_chosen_list_slot_falls_back_without_waiting`, its part without a card: every slot the
/// best ready pipeline at its own index; a slot with none makes the list not ready.
#[test]
fn a_list_keeps_its_indices_and_falls_back() {
    let unforeseen = queue(8);
    let table = table(UnforeseenFallback::Branching, &unforeseen);
    let slots = [
        (recipe(0), AxisValues(0)),
        (recipe(0), AxisValues(1)),
        (recipe(0), AxisValues(9)),
    ];
    let mut out = [pipeline(99); 3];
    assert_eq!(table.fill_list(&slots, &mut out), ListFill::Ready);
    assert_eq!(out, [pipeline(1), pipeline(10), pipeline(10)]);
    let with_none = [(recipe(0), AxisValues(0)), (recipe(1), AxisValues(0))];
    assert_eq!(
        table.fill_list(&with_none, &mut out),
        ListFill::NotReady { slot: 1 }
    );
    assert_eq!(
        table.fill_list(&slots, &mut out[..2]),
        ListFill::NotReady { slot: 2 }
    );
}

#[test]
fn many_variants_are_all_found() {
    let unforeseen = queue(8);
    let mut builder = VariantTableBuilder::new();
    builder.recipe(recipe(0), None, None);
    builder.recipe(recipe(3), None, None);
    for value in 0..1000_u32 {
        for owner in [0, 3] {
            builder.variant(
                recipe(owner),
                AxisValues(u64::from(value)),
                Candidate {
                    pipeline: pipeline(value * 4 + owner),
                    ready: true,
                },
            );
        }
    }
    let table = builder.build(UnforeseenFallback::Branching, true, &unforeseen);
    assert_eq!(table.variants(), 2000);
    for value in 0..1000_u32 {
        for owner in [0, 3] {
            assert_eq!(
                table
                    .get(recipe(owner), AxisValues(u64::from(value)))
                    .map(|resolved| resolved.pipeline),
                Some(pipeline(value * 4 + owner))
            );
        }
    }
    assert_eq!(unforeseen.take(), None);
}

/// `variant_lookup_allocates_nothing`: a lookup, found, fallen back, unforeseen and deposited,
/// and the filling of a list, allocate nothing. Fault seen failing: a deposit that boxes its case.
#[test]
fn variant_lookup_allocates_nothing() {
    let unforeseen = queue(64);
    let table = table(UnforeseenFallback::Branching, &unforeseen);
    let slots = [(recipe(0), AxisValues(0)), (recipe(0), AxisValues(9))];
    let skipped = [(recipe(0), AxisValues(1)), (recipe(1), AxisValues(0))];
    let mut out = [pipeline(99); 2];
    let counted = allocations_of!(|| {
        for value in 0..32_u64 {
            let _ = table.get(recipe(0), AxisValues(value));
            let _ = table.get(recipe(1), AxisValues(value));
        }
        let _ = table.fill_list(&slots, &mut out);
        let _ = table.fill_list(&skipped, &mut out);
    });
    assert_eq!(counted, 0);
}

/// A list counts its misses as its lookups one by one would: each slot answered by a fallback,
/// and the slot that stops it skipped; the slots after it not looked up. Fault seen failing: the
/// misses of a list lost, or counted for the slots it never reached.
#[test]
fn a_list_counts_its_misses_once() {
    let unforeseen = queue(8);
    let table = table(UnforeseenFallback::Branching, &unforeseen);
    let slots = [
        (recipe(0), AxisValues(0)),
        (recipe(0), AxisValues(1)),
        (recipe(0), AxisValues(9)),
        (recipe(1), AxisValues(0)),
        (recipe(0), AxisValues(1)),
    ];
    let mut out = [pipeline(99); 5];
    assert_eq!(
        table.fill_list(&slots, &mut out),
        ListFill::NotReady { slot: 3 }
    );
    assert_eq!((unforeseen.fallbacks(), unforeseen.skipped()), (2, 1));
    // The same lookups one by one count alike.
    for (recipe, values) in slots.iter().take(4) {
        let _ = table.get(*recipe, *values);
    }
    assert_eq!((unforeseen.fallbacks(), unforeseen.skipped()), (4, 2));
}
