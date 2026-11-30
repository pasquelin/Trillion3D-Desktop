//! The tests of the components made of the others: the events of a real use give the intent
//! expected, they draw again without allocating, and their sheet.

use super::test_kit::*;
use super::*;
use std::cell::Cell;

use crate::canvas::Canvas;
use crate::icons::Icon;
use crate::text::Text;

/// A slider of 0 to 100 by ones, whose value at a point `x` is `(x - 7) / 2` at the scale 1.
const PERCENT: SliderSpec = SliderSpec {
    min: 0.0,
    max: 100.0,
    step: 1.0,
};

/// The point of the slider of [`PERCENT`] at `value`.
fn on_rail(value: f64) -> (f32, f32) {
    ((7.0 + 2.0 * value) as f32, 5.0)
}

#[test]
fn a_span_takes_the_nearer_thumb_and_its_thumbs_meet_without_crossing() {
    let look = Look::chart(1.0);
    let rect = Rect::new(0, 0, 200 + look.slider_thumb, look.control);
    let mut slider = Slider::default();
    let play =
        |slider: &mut Slider, event, span| slider.event_span(event, rect, &look, &PERCENT, span);
    let span = Span::new(60.0, 20.0);
    assert_eq!(
        span,
        Span {
            from: 20.0,
            to: 60.0
        },
        "kept in order"
    );
    assert_eq!(
        play(&mut slider, Event::Down(on_rail(70.0), NONE), span),
        SpanIntent::Changed(Span::new(20.0, 70.0)),
        "the end is nearer"
    );
    let span = Span::new(20.0, 70.0);
    assert_eq!(
        play(&mut slider, Event::Move(on_rail(10.0), NONE), span),
        SpanIntent::Changed(Span::new(20.0, 20.0)),
        "stops on the start"
    );
    let span = Span::new(20.0, 20.0);
    assert_eq!(
        play(&mut slider, Event::Up(on_rail(10.0), NONE), span),
        SpanIntent::Committed(span)
    );
    // Met, a press below them takes the start; the arrows then move it.
    assert_eq!(
        play(&mut slider, Event::Down(on_rail(10.0), NONE), span),
        SpanIntent::Changed(Span::new(10.0, 20.0))
    );
    let span = Span::new(10.0, 20.0);
    play(&mut slider, Event::Up(on_rail(10.0), NONE), span);
    assert_eq!(
        play(&mut slider, Event::Key(Key::Right, SHIFT), span),
        SpanIntent::Committed(Span::new(20.0, 20.0)),
        "ten steps, stopped on the end"
    );
    // Met at the top, only the start can part them.
    let top = Span::new(100.0, 100.0);
    assert_eq!(
        play(&mut slider, Event::Down(on_rail(100.0), NONE), top),
        SpanIntent::None
    );
    assert_eq!(
        play(&mut slider, Event::Move(on_rail(50.0), NONE), top),
        SpanIntent::Changed(Span::new(50.0, 100.0))
    );
    slider.disabled = true;
    assert_eq!(
        play(&mut slider, Event::Down(on_rail(30.0), NONE), span),
        SpanIntent::None
    );
}

/// A tree of `count` rows laid flat, in fours: a branch open, a branch open under it, two leaves;
/// it counts the rows read.
struct Forest {
    count: usize,
    reads: Cell<usize>,
}

const LEAVES: [&str; 4] = ["Sol", "Arbre", "Lumière du soleil", "Caméra"];

impl Forest {
    fn new(count: usize) -> Self {
        Self {
            count,
            reads: Cell::new(0),
        }
    }
}

impl Branches for Forest {
    fn count(&self) -> usize {
        self.count
    }

    fn row(&self, index: usize) -> TreeSpec<'_> {
        self.reads.set(self.reads.get() + 1);
        let depth = [0, 1, 2, 2][index % 4];
        TreeSpec {
            depth,
            branch: (depth < 2).then_some(true),
            icon: Some((Icon::Cube, None)),
            name: LEAVES[index % LEAVES.len()],
            suffix: "",
            chosen: index == 4,
            shown: Some(!index.is_multiple_of(5)),
        }
    }
}

/// Ten rows of a tree at the scale 1.
fn tree_rect(look: &Look) -> Rect {
    Rect::new(0, 0, 300, 10 * look.control)
}

/// The middle of the row `row` in view of the tree at `rect`.
fn on_row(look: &Look, rect: Rect, row: i64) -> (f32, f32) {
    (
        150.0,
        (rect.y + row * look.control + look.control / 2) as f32,
    )
}

#[test]
fn a_tree_of_twenty_thousand_rows_reads_only_those_in_view() {
    let (look, text) = (Look::chart(1.0), text(1.0));
    let rect = tree_rect(&look);
    let forest = Forest::new(20_000);
    let mut tree = TreeView::default();
    let mut canvas = canvas(300, 400);
    tree.draw(&mut canvas, (&text, &look), rect, &forest, None);
    assert!(forest.reads.get() <= 11, "{} rows read", forest.reads.get());
    // The end of the tree: the view follows, the last row is under the bottom of the view.
    forest.reads.set(0);
    assert_eq!(
        tree.event(Event::Key(Key::End, NONE), &look, rect, &forest),
        TreeIntent::Row(
            19_999,
            RowIntent::Choose {
                extend: false,
                add: false
            }
        )
    );
    tree.draw(&mut canvas, (&text, &look), rect, &forest, None);
    assert!(forest.reads.get() <= 11, "{} rows read", forest.reads.get());
    assert_eq!(
        tree.event(
            Event::Down(on_row(&look, rect, 9), NONE),
            &look,
            rect,
            &forest
        ),
        TreeIntent::Row(
            19_999,
            RowIntent::Choose {
                extend: false,
                add: false
            }
        )
    );
    let counted =
        allocation_counter::measure(|| tree.draw(&mut canvas, (&text, &look), rect, &forest, None));
    assert_eq!(counted.count_total, 0, "{counted:?}");
}

#[test]
fn a_tree_walks_by_its_arrows_into_a_branch_and_back_to_its_parent() {
    let look = Look::chart(1.0);
    let rect = tree_rect(&look);
    let forest = Forest::new(30);
    let mut tree = TreeView::default();
    let key = |tree: &mut TreeView, key, mods| match tree.event(
        Event::Key(key, mods),
        &look,
        rect,
        &forest,
    ) {
        TreeIntent::Row(index, RowIntent::Choose { extend, .. }) => Some((index, extend)),
        _ => None,
    };
    assert_eq!(key(&mut tree, Key::Down, NONE), Some((0, false)));
    assert_eq!(
        key(&mut tree, Key::Right, NONE),
        Some((1, false)),
        "into the branch"
    );
    assert_eq!(key(&mut tree, Key::Down, SHIFT), Some((2, true)), "extends");
    assert_eq!(
        key(&mut tree, Key::Right, NONE),
        None,
        "a leaf has nothing inside"
    );
    assert_eq!(
        key(&mut tree, Key::Left, NONE),
        Some((1, false)),
        "to the parent"
    );
    assert_eq!(key(&mut tree, Key::Up, NONE), Some((0, false)));
    assert_eq!(
        key(&mut tree, Key::Up, NONE),
        Some((0, false)),
        "the first stays"
    );
    for _ in 0..3 {
        key(&mut tree, Key::Down, NONE);
    }
    assert_eq!(tree.lead(), Some(3));
    assert_eq!(
        key(&mut tree, Key::Left, NONE),
        Some((1, false)),
        "over its sibling, to the parent"
    );
    assert_eq!(key(&mut tree, Key::Home, NONE), Some((0, false)));
    assert_eq!(
        tree.event(Event::Key(Key::Enter, NONE), &look, rect, &forest),
        TreeIntent::Row(0, RowIntent::Open)
    );
    assert_eq!(
        tree.event(Event::Key(Key::Rename, NONE), &look, rect, &forest),
        TreeIntent::Row(0, RowIntent::Rename)
    );
    assert_eq!(
        tree.event(Event::Key(Key::Delete, NONE), &look, rect, &forest),
        TreeIntent::Remove
    );
    assert_eq!(
        tree.event(Event::Key(Key::Letter('a'), COMMAND), &look, rect, &forest),
        TreeIntent::ChooseAll
    );
    assert_eq!(
        tree.event(Event::Key(Key::Letter('d'), COMMAND), &look, rect, &forest),
        TreeIntent::Duplicate
    );
}

#[test]
fn a_tree_folds_by_a_chevron_scrolls_by_the_wheel_and_asks_its_menu() {
    let look = Look::chart(1.0);
    let rect = tree_rect(&look);
    let forest = Forest::new(30);
    let mut tree = TreeView::default();
    let play = |tree: &mut TreeView, event| tree.event(event, &look, rect, &forest);
    let chevron = (
        (look.tab_padding + look.glyph_small / 2) as f32,
        on_row(&look, rect, 0).1,
    );
    let [down, up] = click(chevron);
    play(&mut tree, down);
    assert_eq!(
        play(&mut tree, up),
        TreeIntent::Row(0, RowIntent::Fold(false))
    );
    // Pressed on a row and let go on another: nothing.
    play(&mut tree, Event::Down(chevron, NONE));
    play(&mut tree, Event::Move(on_row(&look, rect, 3), NONE));
    assert_eq!(
        play(&mut tree, Event::Up(on_row(&look, rect, 3), NONE)),
        TreeIntent::None
    );
    // Pressed, taken away and brought back before the release: the click holds.
    play(&mut tree, Event::Down(chevron, NONE));
    play(&mut tree, Event::Move(on_row(&look, rect, 3), NONE));
    play(&mut tree, Event::Move(chevron, NONE));
    assert_eq!(
        play(&mut tree, Event::Up(chevron, NONE)),
        TreeIntent::Row(0, RowIntent::Fold(false))
    );
    // Three rows down by the wheel: the top row is the fourth.
    let wheel = Event::Wheel(on_row(&look, rect, 0), (3 * look.control) as f32);
    assert_eq!(play(&mut tree, wheel), TreeIntent::None);
    assert_eq!(
        play(&mut tree, Event::Down(on_row(&look, rect, 0), NONE)),
        TreeIntent::Row(
            3,
            RowIntent::Choose {
                extend: false,
                add: false
            }
        )
    );
    assert_eq!(
        play(&mut tree, Event::Secondary(on_row(&look, rect, 1), NONE)),
        TreeIntent::Menu(Some(4))
    );
    // A short tree: under its rows, the menu of the tree.
    let short = Forest::new(2);
    let mut tree = TreeView::default();
    assert_eq!(
        tree.event(
            Event::Secondary(on_row(&look, rect, 5), NONE),
            &look,
            rect,
            &short
        ),
        TreeIntent::Menu(None)
    );
}

#[test]
fn an_empty_or_flat_tree_takes_every_event_without_harm() {
    let (look, text) = (Look::chart(1.0), text(1.0));
    let empty = Forest::new(0);
    let mut canvas = canvas(300, 400);
    for rect in [
        tree_rect(&look),
        Rect::new(0, 0, 0, 0),
        Rect::new(5, 5, 3, 2),
    ] {
        let mut tree = TreeView::default();
        for event in [
            Event::Key(Key::Down, NONE),
            Event::Key(Key::End, NONE),
            Event::Key(Key::Left, NONE),
            Event::Down((1.0, 1.0), NONE),
            Event::Up((1.0, 1.0), NONE),
            Event::Wheel((1.0, 1.0), 400.0),
        ] {
            assert_eq!(tree.event(event, &look, rect, &empty), TreeIntent::None);
        }
        tree.draw(&mut canvas, (&text, &look), rect, &empty, None);
        let full = Forest::new(50);
        tree.event(Event::Key(Key::End, NONE), &look, rect, &full);
        tree.draw(&mut canvas, (&text, &look), rect, &full, None);
        // The rows shrink under the row walked to: the keys start again from the end.
        let few = Forest::new(3);
        assert_eq!(
            tree.event(Event::Key(Key::Up, NONE), &look, rect, &few),
            TreeIntent::Row(
                2,
                RowIntent::Choose {
                    extend: false,
                    add: false
                }
            )
        );
    }
}

/// The components drawn: once seen, drawn again with no allocation.
fn draw_composed(canvas: &mut Canvas, text: &Text, look: &Look, state: &mut ComposedState) {
    let unit = look.control;
    let rail = Rect::new(unit / 2, unit / 2, 8 * unit, unit);
    state
        .slider
        .draw_span(canvas, look, rail, &PERCENT, Span::new(25.0, 70.0));
    let readout = rail.right() + look.gap + look.readout_width;
    draw_readout(canvas, text, look, rail, readout, "25 – 70");
    let single = Rect::new(readout + unit, rail.y, 8 * unit, unit);
    state.slider.draw(canvas, look, single, &PERCENT, 40.0);
    let tree = Rect::new(unit / 2, 2 * unit, 9 * unit, 8 * unit);
    state
        .tree
        .draw(canvas, (text, look), tree, &state.forest, None);
}

/// The state of the components drawn.
struct ComposedState {
    slider: Slider,
    tree: TreeView,
    forest: Forest,
}

impl ComposedState {
    fn new() -> Self {
        Self {
            slider: Slider::default(),
            tree: TreeView::default(),
            forest: Forest::new(40),
        }
    }
}

#[test]
fn the_composed_components_draw_again_without_allocating() {
    let (look, text) = (Look::chart(2.0), text(2.0));
    let mut canvas = canvas(1400, 1000);
    let mut state = ComposedState::new();
    draw_composed(&mut canvas, &text, &look, &mut state);
    let counted =
        allocation_counter::measure(|| draw_composed(&mut canvas, &text, &look, &mut state));
    assert_eq!(counted.count_total, 0, "{counted:?}");
}

#[test]
fn the_sheet_of_the_composed_components() {
    let (look, text) = (Look::chart(2.0), text(2.0));
    let mut canvas = canvas(1400, 1000);
    canvas.fill(0, 0, 1400, 1000, crate::theme::PANEL);
    let mut state = ComposedState::new();
    draw_composed(&mut canvas, &text, &look, &mut state);
    keep_sheet(&canvas, "P2_APERCU_COMPOSED_SHEET");
}
