//! The batches given to a view: those of the module that shows it, replaced together, and those of
//! the commands, each with its number and its end. Changed off the image, under the lock of the table
//! of the views.

use std::sync::Arc;

use t3dd_base::{NanoDuration, Nanos};

use super::batch::{GridLines, HelperBatch, HelperStyle, copy_batches};
use super::feed::HelperFeed;
use crate::scene::at;

/// The rules every view follows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct HelperRules {
    /// `render.helpers.capacity`.
    pub(crate) capacity: u32,
    /// `render.helpers.line_width_px`.
    pub(crate) line_width_px: f32,
    /// The measures of a grid that says only its cells and its ink (`render.helpers.grid_*`).
    pub(crate) grid: GridLines,
    /// How the shapes are drawn.
    pub(crate) style: HelperStyle,
}

impl HelperRules {
    /// Whether a view has room for `records` records.
    fn hold(&self, records: usize) -> bool {
        records <= at(self.capacity)
    }
}

/// A batch a command showed.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ShownBatch {
    /// Its number, that no other one of the view had.
    pub(crate) id: u64,
    pub(crate) batch: HelperBatch,
    /// How long it stays; until it is cleared when absent.
    pub(crate) lasts: Option<NanoDuration>,
    /// When it leaves, counted from the first point of service that saw it.
    until: Option<Nanos>,
}

/// What a change did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HelperChange {
    /// Nothing: the batches are the same.
    Same,
    /// The next image draws others.
    Content,
    /// The point of service is wanted: the first batch, the last one gone, or batches a head kept from
    /// being handed over.
    Service,
}

/// The batches of a view.
#[derive(Debug, Default)]
pub(crate) struct ViewHelpers {
    given: Vec<HelperBatch>,
    shown: Vec<ShownBatch>,
    last_id: u64,
    feed: Arc<HelperFeed>,
    /// Whether the feed has not the batches of now.
    owed: bool,
}

impl ViewHelpers {
    /// What the passes of the view read; `None` while there is nothing to draw.
    pub(crate) fn feed(&self) -> Option<&Arc<HelperFeed>> {
        (self.records() > 0).then_some(&self.feed)
    }

    /// The records its batches take on the card.
    fn records(&self) -> usize {
        self.batches().map(HelperBatch::records).sum()
    }

    fn batches(&self) -> impl Iterator<Item = &HelperBatch> {
        let shown = self.shown.iter().map(|held| &held.batch);
        self.given.iter().chain(shown)
    }

    /// The batches the commands showed, the oldest first.
    pub(crate) fn shown(&self) -> &[ShownBatch] {
        &self.shown
    }

    /// The batches changed, `had` saying whether there were some: those of now are handed over.
    fn changed(&mut self, had: bool, rules: &HelperRules) -> HelperChange {
        let rules = (rules.capacity, rules.line_width_px, rules.style);
        self.owed = !self.feed.offer(self.batches(), rules);
        if self.owed || had != self.feed().is_some() {
            HelperChange::Service
        } else {
            HelperChange::Content
        }
    }

    /// Makes `batches` those of the module that shows the view, in the place of those before; `None`
    /// when they pass the room of the view, nothing changed. They come before those of the commands:
    /// one of these that has no room left is not drawn until it has. Allocates nothing when they are
    /// the same.
    pub(crate) fn give(
        &mut self,
        batches: &[HelperBatch],
        rules: &HelperRules,
    ) -> Option<HelperChange> {
        // First: the room may have become less than what is there.
        if !rules.hold(batches.iter().map(HelperBatch::records).sum()) {
            return None;
        }
        if self.given == batches {
            return Some(HelperChange::Same);
        }
        let had = self.feed().is_some();
        copy_batches(&mut self.given, batches);
        Some(self.changed(had, rules))
    }

    /// Shows `batch` too, for `lasts`: its number; `None` when there is no room for it.
    pub(crate) fn show(
        &mut self,
        batch: HelperBatch,
        lasts: Option<NanoDuration>,
        rules: &HelperRules,
    ) -> Option<u64> {
        if !rules.hold(self.records() + batch.records()) {
            return None;
        }
        let had = self.feed().is_some();
        self.last_id += 1;
        self.shown.push(ShownBatch {
            id: self.last_id,
            batch,
            lasts,
            until: None,
        });
        let _ = self.changed(had, rules);
        Some(self.last_id)
    }

    /// Takes out the batch `id` of a command, or every one: what they were.
    pub(crate) fn clear(&mut self, id: Option<u64>, rules: &HelperRules) -> Vec<ShownBatch> {
        let had = self.feed().is_some();
        let taken: Vec<ShownBatch> = self
            .shown
            .extract_if(.., |held| id.is_none_or(|id| id == held.id))
            .collect();
        if !taken.is_empty() {
            let _ = self.changed(had, rules);
        }
        taken
    }

    /// A point of service at `now`: the batches whose time is over leave, and what was not handed over
    /// is. What changed, and when to come back, for the next one that leaves at the latest. `again`
    /// hands everything over once more: the rules changed.
    pub(crate) fn serve(
        &mut self,
        now: Nanos,
        rules: &HelperRules,
        again: bool,
    ) -> (HelperChange, Option<Nanos>) {
        let had = self.feed().is_some();
        let before = self.shown.len();
        for held in &mut self.shown {
            if let (None, Some(lasts)) = (held.until, held.lasts) {
                held.until = Some(now.saturating_add(lasts));
            }
        }
        self.shown
            .retain(|held| held.until.is_none_or(|until| until > now));
        let left = self.shown.len() != before;
        let change = if left || (had && (again || self.owed)) {
            self.changed(had, rules)
        } else {
            HelperChange::Same
        };
        let leaves = self.shown.iter().filter_map(|held| held.until).min();
        // A head read the batches before at this instant: to hand over again at once.
        let next = if self.owed && self.records() > 0 {
            Some(now)
        } else {
            leaves
        };
        (change, next)
    }
}

#[cfg(test)]
mod tests {
    use t3dd_base::test_support::allocations_of;

    use super::*;
    use crate::helpers::batch::HelperItem;

    const RULES: HelperRules = HelperRules {
        capacity: 16,
        line_width_px: 1.0,
        grid: GridLines::USUAL,
        style: HelperStyle::USUAL,
    };

    fn batch(items: usize) -> HelperBatch {
        HelperBatch {
            items: vec![HelperItem::default(); items],
            ..HelperBatch::default()
        }
    }

    /// The version the feed is at.
    fn version(helpers: &ViewHelpers) -> u64 {
        let mut seen = 0;
        helpers.feed.newer(0, |_, version| seen = version);
        seen
    }

    /// The same batches given again hand nothing over and allocate nothing; the first one and the last
    /// one gone ask the point of service, which declares the passes. Fault to see failing: the batches
    /// handed over at each image.
    #[test]
    fn the_same_batches_are_not_handed_over_again() {
        let mut helpers = ViewHelpers::default();
        let batches = [batch(2), batch(1)];
        assert!(helpers.feed().is_none());
        assert_eq!(helpers.give(&batches, &RULES), Some(HelperChange::Service));
        assert_eq!(version(&helpers), 1);
        let mut given = None;
        let made = allocations_of!(|| {
            given = helpers.give(&batches, &RULES);
        });
        assert_eq!((given, made), (Some(HelperChange::Same), 0));
        assert_eq!(version(&helpers), 1);
        assert_eq!(
            helpers.give(&batches[..1], &RULES),
            Some(HelperChange::Content)
        );
        assert_eq!(helpers.give(&[], &RULES), Some(HelperChange::Service));
        assert!(helpers.feed().is_none());
    }

    /// A batch of a command lasts from the first point of service that saw it, and only it leaves;
    /// what a module gives does not touch it. Fault to see failing: its time counted from zero.
    #[test]
    fn a_shown_batch_leaves_at_its_time() {
        let mut helpers = ViewHelpers::default();
        let lasts = Some(NanoDuration(100));
        assert_eq!(helpers.show(batch(1), lasts, &RULES), Some(1));
        assert_eq!(helpers.show(batch(1), None, &RULES), Some(2));
        let _ = helpers.give(&[batch(3)], &RULES);
        let (change, next) = helpers.serve(Nanos(1_000), &RULES, false);
        assert_eq!((change, next), (HelperChange::Same, Some(Nanos(1_100))));
        let (change, next) = helpers.serve(Nanos(1_100), &RULES, false);
        assert_eq!((change, next), (HelperChange::Content, None));
        let left: Vec<u64> = helpers.shown().iter().map(|held| held.id).collect();
        assert_eq!(left, [2]);
    }

    /// Batches past the room are refused, and those there stay; those of a module are never refused for
    /// those of the commands; a batch cleared comes back as it was. Fault to see failing: the origin
    /// of a batch left out of the count; the two counted together.
    #[test]
    fn batches_past_the_room_are_refused() {
        let mut helpers = ViewHelpers::default();
        assert_eq!(helpers.give(&[batch(16)], &RULES), None);
        assert_eq!(
            helpers.give(&[batch(12)], &RULES),
            Some(HelperChange::Service)
        );
        assert_eq!(helpers.show(batch(3), None, &RULES), None);
        assert_eq!(helpers.show(batch(2), None, &RULES), Some(1));
        let less = HelperRules {
            capacity: 8,
            ..RULES
        };
        assert_eq!(helpers.give(&[batch(12)], &less), None, "less room now");
        assert!(
            helpers.give(&[batch(15)], &RULES).is_some(),
            "it goes first"
        );
        let mut drawn = 0;
        helpers
            .feed
            .newer(0, |encoded, _| drawn = encoded.draws.len());
        assert_eq!(drawn, 1, "no room left for that of the command");
        let taken = helpers.clear(None, &RULES);
        assert_eq!(taken.len(), 1);
        assert_eq!(taken[0].batch, batch(2));
        assert!(helpers.clear(Some(1), &RULES).is_empty());
    }
}
